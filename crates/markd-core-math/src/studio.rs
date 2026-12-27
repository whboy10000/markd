//! 公式工作室（参考页 `openInline` / `openBlock` / `openChem`）的数据与校验。
//!
//! 这里不依赖 UI：只提供三套模板/快捷符号、TeX 与化学式的语法校验、
//! `\tag{...}` 拆分、化学式归一化，以及插入 Markdown 的字符串构造。

use crate::library::{FormulaStage, FormulaTemplate, common_formulas};

/// 行内公式弹窗底部的 6 个快捷模板（参考页 `INLINE_TPL`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InlineTemplate {
    pub name: &'static str,
    pub tex: &'static str,
}

pub static INLINE_TEMPLATES: [InlineTemplate; 6] = [
    InlineTemplate {
        name: "质能方程",
        tex: "E = mc^2",
    },
    InlineTemplate {
        name: "勾股定理",
        tex: "a^2 + b^2 = c^2",
    },
    InlineTemplate {
        name: "欧拉恒等式",
        tex: "e^{i\\pi} + 1 = 0",
    },
    InlineTemplate {
        name: "黄金比例",
        tex: "\\varphi = \\frac{1 + \\sqrt{5}}{2}",
    },
    InlineTemplate {
        name: "求和记号",
        tex: "\\sum_{i=1}^{n} i = \\frac{n(n+1)}{2}",
    },
    InlineTemplate {
        name: "重要极限",
        tex: "\\lim_{x \\to 0} \\frac{\\sin x}{x} = 1",
    },
];

/// 公式编辑器快捷符号：按钮标签 + 插入文本 + 插入后光标回退字符数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormulaSymbol {
    pub label: &'static str,
    pub insert: &'static str,
    pub back: usize,
    pub title: &'static str,
}

pub static BLOCK_SYMBOLS: [FormulaSymbol; 10] = [
    FormulaSymbol {
        label: "\\frac",
        insert: "\\frac{}{}",
        back: 3,
        title: "插入 \\frac{}{}",
    },
    FormulaSymbol {
        label: "\\sqrt",
        insert: "\\sqrt{}",
        back: 1,
        title: "插入 \\sqrt{}",
    },
    FormulaSymbol {
        label: "xⁿ",
        insert: "^{}",
        back: 1,
        title: "插入 ^{}",
    },
    FormulaSymbol {
        label: "xₙ",
        insert: "_{}",
        back: 1,
        title: "插入 _{}",
    },
    FormulaSymbol {
        label: "\\sum",
        insert: "\\sum_{i=1}^{n} ",
        back: 0,
        title: "插入 \\sum_{i=1}^{n}",
    },
    FormulaSymbol {
        label: "\\int",
        insert: "\\int_{a}^{b} ",
        back: 0,
        title: "插入 \\int_{a}^{b}",
    },
    FormulaSymbol {
        label: "\\lim",
        insert: "\\lim_{x \\to 0} ",
        back: 0,
        title: "插入 \\lim_{x \\to 0}",
    },
    FormulaSymbol {
        label: "±",
        insert: "\\pm ",
        back: 0,
        title: "插入 \\pm",
    },
    FormulaSymbol {
        label: "π",
        insert: "\\pi ",
        back: 0,
        title: "插入 \\pi",
    },
    FormulaSymbol {
        label: "α",
        insert: "\\alpha ",
        back: 0,
        title: "插入 \\alpha",
    },
];

/// TeX 语法检查结果（对齐参考页 `validateTeX`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TexCheck {
    pub ok: bool,
    pub empty: bool,
    pub warn: bool,
    pub msg: String,
}

impl TexCheck {
    fn empty() -> Self {
        Self {
            ok: false,
            empty: true,
            warn: false,
            msg: "等待输入公式".into(),
        }
    }
    fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            empty: false,
            warn: false,
            msg: msg.into(),
        }
    }
    fn ok() -> Self {
        Self {
            ok: true,
            empty: false,
            warn: false,
            msg: "语法检查通过".into(),
        }
    }
    fn warn(msg: impl Into<String>) -> Self {
        Self {
            ok: true,
            empty: false,
            warn: true,
            msg: msg.into(),
        }
    }
}

/// 拆分 `\tag{...}` / `\tag*{...}`：返回（去掉 tag 的干净 TeX，tag 文本）。
pub fn split_tag(tex: &str) -> (String, Option<String>) {
    let chars: Vec<char> = tex.chars().collect();
    let mut clean = String::new();
    let mut tag: Option<String> = None;
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\'
            && chars.get(i + 1) == Some(&'t')
            && chars.get(i + 2) == Some(&'a')
            && chars.get(i + 3) == Some(&'g')
        {
            let mut k = i + 4;
            if chars.get(k) == Some(&'*') {
                k += 1;
            }
            if chars.get(k) == Some(&'{') {
                let start = k + 1;
                let mut depth = 0usize;
                let mut end = None;
                while k < chars.len() {
                    if chars[k] == '{' {
                        depth += 1;
                    } else if chars[k] == '}' {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(k);
                            break;
                        }
                    }
                    k += 1;
                }
                if let Some(end_idx) = end {
                    let content: String = chars[start..end_idx].iter().collect();
                    tag = Some(content.trim().to_string());
                    i = end_idx + 1;
                    continue;
                }
            }
        }
        clean.push(chars[i]);
        i += 1;
    }
    (clean, tag)
}

/// 对齐参考页 `validateTeX`：花括号、`\begin/\end` 环境配对与 `\left/\right` 数量警告。
pub fn validate_tex(raw: &str) -> TexCheck {
    let tex = raw;
    if tex.trim().is_empty() {
        return TexCheck::empty();
    }
    // 去掉转义花括号 \{ \} 后再配对。
    let chars: Vec<char> = tex.chars().collect();
    let mut no_esc = String::with_capacity(tex.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() && (chars[i + 1] == '{' || chars[i + 1] == '}') {
            i += 2;
            continue;
        }
        no_esc.push(chars[i]);
        i += 1;
    }
    let mut depth: i32 = 0;
    for ch in no_esc.chars() {
        if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth < 0 {
                return TexCheck::err("出现多余的右花括号 }");
            }
        }
    }
    if depth > 0 {
        return TexCheck::err(format!("还有 {depth} 个 {{ 未闭合"));
    }

    // \begin{env} / \end{env} 按出现顺序入栈出栈。
    let mut stack: Vec<String> = Vec::new();
    let bytes = tex.as_bytes();
    let mut pos = 0;
    while pos < bytes.len() {
        if bytes[pos] == b'\\' {
            let rest = &tex[pos..];
            let (kind, after): (&str, &str) = if let Some(r) = rest.strip_prefix("\\begin") {
                ("begin", r)
            } else if let Some(r) = rest.strip_prefix("\\end") {
                ("end", r)
            } else {
                pos += 1;
                continue;
            };
            if let Some(after_brace) = after.strip_prefix('{') {
                if let Some(close) = after_brace.find('}') {
                    let env = &after_brace[..close];
                    if !env.is_empty() && !env.contains('{') {
                        if kind == "begin" {
                            stack.push(env.to_string());
                        } else {
                            let top = stack.pop();
                            if top.as_deref() != Some(env) {
                                return TexCheck::err(format!(
                                    "环境不匹配：\\begin{{{}}} 与 \\end{{{}}}",
                                    top.as_deref().unwrap_or("?"),
                                    env
                                ));
                            }
                        }
                        pos += 1 + kind.len() + 1 + close + 1;
                        continue;
                    }
                }
            }
            pos += 1;
            continue;
        }
        // 跳到下一个字符边界。
        pos += 1;
    }
    if let Some(top) = stack.last() {
        return TexCheck::err(format!("缺少 \\end{{{top}}}"));
    }

    let lc = count_command(tex, "left");
    let rc = count_command(tex, "right");
    if lc != rc {
        return TexCheck::warn(format!("\\left 与 \\right 数量不相等（{lc} / {rc}）"));
    }
    TexCheck::ok()
}

/// 统计 `\\name` 后不紧跟字母的出现次数（避开 `\\leftarrow`、`\\rightarrow`）。
fn count_command(tex: &str, name: &str) -> usize {
    let needle = format!("\\{name}");
    let mut count = 0;
    let mut from = 0;
    while let Some(idx) = tex[from..].find(&needle) {
        let end = from + idx + needle.len();
        let next_is_alpha = tex[end..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic());
        if !next_is_alpha {
            count += 1;
        }
        from = end;
    }
    count
}

/// 化学式校验结果（对齐参考页 `validateChem`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChemCheck {
    pub ok: bool,
    pub empty: bool,
    pub warn: bool,
    pub msg: String,
}

impl ChemCheck {
    fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            empty: false,
            warn: false,
            msg: msg.into(),
        }
    }
    fn ok(msg: impl Into<String>) -> Self {
        Self {
            ok: true,
            empty: false,
            warn: false,
            msg: msg.into(),
        }
    }
    fn warn(msg: impl Into<String>) -> Self {
        Self {
            ok: true,
            empty: false,
            warn: true,
            msg: msg.into(),
        }
    }
}

/// 若整个字符串正好是 `\ce{...}` 则剥掉外壳，否则原样返回。
pub fn unwrap_ce(input: &str) -> String {
    let s = input.trim();
    if !s.starts_with("\\ce{") {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let mut depth = 0i32;
    let mut end = None;
    for (k, ch) in chars.iter().enumerate().skip(3) {
        if *ch == '{' {
            depth += 1;
        } else if *ch == '}' {
            depth -= 1;
            if depth == 0 {
                end = Some(k);
                break;
            }
        }
    }
    if let Some(end) = end {
        if end == chars.len() - 1 {
            return chars[4..end].iter().collect::<String>().trim().to_string();
        }
    }
    s.to_string()
}

/// 化学式归一化：统一箭头 / 上升下降 / 点号 / 焓变符号，并压缩空白。
pub fn normalize_chem(raw: &str) -> String {
    let mut s = unwrap_ce(&raw.replace("\r\n", "\n").replace('\r', "\n"));
    for (from, to) in [
        ("\\rightleftharpoons", "<=>"),
        ("\\leftrightarrow", "<=>"),
        ("\\longrightarrow", "->"),
        ("\\rightarrow", "->"),
        ("\\to", "->"),
        ("\\leftarrow", "<-"),
        ("\\uparrow", "↑"),
        ("\\downarrow", "↓"),
        ("\\cdot", "·"),
        ("\\Delta", "Δ"),
        ("\\quad", " "),
    ] {
        s = replace_command(&s, from, to);
    }
    for (from, to) in [
        ("→", "->"),
        ("⟶", "->"),
        ("⇌", "<=>"),
        ("⇄", "<=>"),
        ("←", "<-"),
    ] {
        s = s.replace(from, to);
    }
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for ch in s.trim().chars() {
        if ch == ' ' || ch == '\t' {
            if !prev_space {
                out.push(' ');
            }
            prev_space = true;
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

/// 把 `\\cmd` 命令（后面不能紧跟字母）替换成指定文本。
fn replace_command(s: &str, cmd: &str, to: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(idx) = rest.find(cmd) {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + cmd.len()..];
        let next_is_alpha = after
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic());
        if next_is_alpha {
            out.push_str(cmd);
            rest = after;
        } else {
            out.push_str(to);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// 对齐参考页 `validateChem`：花括号 / 方括号 / 圆括号 / 反应箭头与生成物检查。
pub fn validate_chem(raw: &str) -> ChemCheck {
    let orig = raw.trim();
    if orig.is_empty() {
        return ChemCheck {
            ok: false,
            empty: true,
            warn: false,
            msg: "等待输入反应式".into(),
        };
    }
    if orig.starts_with("\\ce{") && !orig.ends_with('}') {
        return ChemCheck::err("\\ce{...} 缺少右花括号");
    }
    let s = normalize_chem(orig);
    let mut br = 0i32;
    for ch in s.chars() {
        if ch == '[' {
            br += 1;
        } else if ch == ']' {
            br -= 1;
            if br < 0 {
                return ChemCheck::err("出现多余的右方括号 ]");
            }
        }
    }
    if br > 0 {
        return ChemCheck::err(format!("还有 {br} 个条件括号 [ 未闭合"));
    }
    let mut par = 0i32;
    for ch in s.chars() {
        if ch == '(' {
            par += 1;
        } else if ch == ')' {
            par -= 1;
            if par < 0 {
                return ChemCheck::err("出现多余的右括号 )");
            }
        }
    }
    if par > 0 {
        return ChemCheck::err(format!("还有 {par} 个 ( 未闭合"));
    }
    let trimmed = s.trim_end();
    if trimmed.ends_with('+') || trimmed.ends_with('·') {
        return ChemCheck::err("表达式以运算符结尾，缺少生成物");
    }
    let mut parts: Vec<&str> = Vec::new();
    let mut rest = s.as_str();
    loop {
        let next = ["<=>", "->", "<-"]
            .iter()
            .filter_map(|a| rest.find(a).map(|i| (i, *a)))
            .min_by_key(|(i, _)| *i);
        match next {
            Some((i, a)) => {
                parts.push(&rest[..i]);
                rest = &rest[i + a.len()..];
            }
            None => {
                parts.push(rest);
                break;
            }
        }
    }
    if parts.len() == 1 {
        return ChemCheck::warn("未检测到反应箭头，将按化学式渲染");
    }
    if parts.last().is_none_or(|p| p.trim().is_empty()) {
        return ChemCheck::err("反应箭头后缺少生成物");
    }
    ChemCheck::ok("反应式检查通过")
}

/// 化学式源码 → `\ce{...}`（已带定界符的先剥壳再包一层）。
pub fn chem_source_ce(raw: &str) -> String {
    let inner = normalize_chem(raw);
    if inner.is_empty() {
        String::new()
    } else {
        format!("\\ce{{{inner}}}")
    }
}

/// 化学式源码 → 可直接插入文档的 Markdown 块：`$$\n\ce{...}\n$$`。
pub fn chem_markdown_block(raw: &str, tag: Option<&str>) -> String {
    let inner = normalize_chem(raw);
    if inner.is_empty() {
        return String::new();
    }
    let tag = tag.map(str::trim).filter(|t| !t.is_empty());
    let tex = match tag {
        Some(t) if !inner.contains("\\tag") => format!("\\ce{{{inner}}} \\tag{{{t}}}"),
        _ => format!("\\ce{{{inner}}}"),
    };
    format!("$$\n{tex}\n$$")
}

/// 代码块公式源码 → Markdown 块；编号开启且源码没有 `\tag{}` 时自动补 `\tag{tag}`。
pub fn formula_markdown_block(raw: &str, tag: Option<&str>) -> String {
    let tex = raw.trim();
    if tex.is_empty() {
        return String::new();
    }
    let has_tag = tex.contains("\\tag");
    let tag = tag.map(str::trim).filter(|t| !t.is_empty());
    let tex = match tag {
        Some(t) if !has_tag => format!("{tex} \\tag{{{t}}}"),
        _ => tex.to_string(),
    };
    format!("$$\n{tex}\n$$")
}

/// 某学段里按主题筛选后的模板列表；主题为 `None` 表示「全部」。
pub fn templates_in_topic(
    stage: FormulaStage,
    topic: Option<&str>,
) -> Vec<&'static FormulaTemplate> {
    common_formulas(stage)
        .iter()
        .filter(|t| topic.is_none_or(|tp| t.topic == tp))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_templates_match_reference_page() {
        let names: Vec<_> = INLINE_TEMPLATES.iter().map(|t| t.name).collect();
        assert_eq!(
            names,
            [
                "质能方程",
                "勾股定理",
                "欧拉恒等式",
                "黄金比例",
                "求和记号",
                "重要极限"
            ]
        );
        assert!(INLINE_TEMPLATES.iter().all(|t| !t.tex.trim().is_empty()));
    }

    #[test]
    fn symbols_match_reference_page() {
        assert_eq!(BLOCK_SYMBOLS.len(), 10);
        assert_eq!(BLOCK_SYMBOLS[0].label, "\\frac");
        assert_eq!(BLOCK_SYMBOLS[0].insert, "\\frac{}{}");
        assert_eq!(BLOCK_SYMBOLS[0].back, 3);
        assert_eq!(BLOCK_SYMBOLS[1].back, 1);
        assert_eq!(BLOCK_SYMBOLS[2].back, 1);
        assert_eq!(BLOCK_SYMBOLS[3].back, 1);
    }

    #[test]
    fn validate_tex_reports_missing_and_extra_braces() {
        assert!(validate_tex("   ").empty);
        assert!(validate_tex("E = mc^2").ok);
        let e = validate_tex("\\frac{a}{b");
        assert!(!e.ok);
        assert_eq!(e.msg, "还有 1 个 { 未闭合");
        let e = validate_tex("a } b");
        assert!(!e.ok);
        assert_eq!(e.msg, "出现多余的右花括号 }");
        // 转义花括号 \{\} 不参与配对。
        assert!(validate_tex("\\{ a \\}").ok);
    }

    #[test]
    fn validate_tex_reports_environment_mismatch() {
        let e = validate_tex("\\begin{aligned} x \\end{matrix}");
        assert!(!e.ok);
        assert_eq!(e.msg, "环境不匹配：\\begin{aligned} 与 \\end{matrix}");
        let e = validate_tex("\\begin{cases} x");
        assert!(!e.ok);
        assert_eq!(e.msg, "缺少 \\end{cases}");
    }

    #[test]
    fn validate_tex_warns_on_unbalanced_left_right() {
        let w = validate_tex("\\left( x");
        assert!(w.ok && w.warn);
        assert_eq!(w.msg, "\\left 与 \\right 数量不相等（1 / 0）");
        // \leftarrow / \rightarrow 不能被当成 \left / \right。
        assert!(validate_tex("a \\leftarrow b \\rightarrow c").ok);
        assert!(!validate_tex("a \\leftarrow b \\rightarrow c").warn);
    }

    #[test]
    fn split_tag_extracts_tag_and_cleans_source() {
        let (clean, tag) = split_tag("E = mc^2 \\tag{1}");
        assert_eq!(clean.trim(), "E = mc^2");
        assert_eq!(tag.as_deref(), Some("1"));
        let (clean, tag) = split_tag("x \\tag*{2.1}");
        assert_eq!(clean.trim(), "x");
        assert_eq!(tag.as_deref(), Some("2.1"));
        let (_, tag) = split_tag("x + y");
        assert!(tag.is_none());
    }

    #[test]
    fn validate_chem_checks_brackets_and_arrows() {
        assert!(validate_chem("").empty);
        assert_eq!(validate_chem("\\ce{2H2 + O2").msg, "\\ce{...} 缺少右花括号");
        assert!(validate_chem("2H2 + O2 ->[点燃] 2H2O").ok);
        assert_eq!(
            validate_chem("2H2 + O2 ->[点燃 2H2O").msg,
            "还有 1 个条件括号 [ 未闭合"
        );
        assert_eq!(validate_chem("2H2O] -> O2").msg, "出现多余的右方括号 ]");
        assert_eq!(validate_chem("(2H2 + O2").msg, "还有 1 个 ( 未闭合");
        assert_eq!(validate_chem("H2 + ").msg, "表达式以运算符结尾，缺少生成物");
        assert_eq!(validate_chem("H2 + O2 ->").msg, "反应箭头后缺少生成物");
        let w = validate_chem("H2O");
        assert!(w.ok && w.warn);
        assert_eq!(w.msg, "未检测到反应箭头，将按化学式渲染");
    }

    #[test]
    fn normalize_chem_handles_latex_arrows_and_ce_wrapper() {
        assert_eq!(normalize_chem("\\ce{A -> B}"), "A -> B");
        assert_eq!(normalize_chem("A \\rightarrow B"), "A -> B");
        assert_eq!(normalize_chem("A \\rightleftharpoons B"), "A <=> B");
        assert_eq!(normalize_chem("A→B   +   C"), "A->B + C");
        assert_eq!(unwrap_ce("\\ce{A -> B}"), "A -> B");
        assert_eq!(unwrap_ce("\\ce{A -> B} + C"), "\\ce{A -> B} + C");
    }

    #[test]
    fn markdown_blocks_append_tag_when_numbered() {
        assert_eq!(formula_markdown_block("E = mc^2", None), "$$\nE = mc^2\n$$");
        assert_eq!(
            formula_markdown_block("E = mc^2", Some("1")),
            "$$\nE = mc^2 \\tag{1}\n$$"
        );
        assert_eq!(
            formula_markdown_block("E = mc^2 \\tag{7}", Some("1")),
            "$$\nE = mc^2 \\tag{7}\n$$"
        );
        assert_eq!(
            chem_markdown_block("\\ce{2H2 + O2 -> 2H2O}", Some("1")),
            "$$\n\\ce{2H2 + O2 -> 2H2O} \\tag{1}\n$$"
        );
        assert_eq!(
            formula_markdown_block("E = mc^2", Some("2.1")),
            "$$\nE = mc^2 \\tag{2.1}\n$$"
        );
        assert_eq!(
            chem_markdown_block("\\ce{2H2 + O2 -> 2H2O}", Some("3-a")),
            "$$\n\\ce{2H2 + O2 -> 2H2O} \\tag{3-a}\n$$"
        );
    }
}
