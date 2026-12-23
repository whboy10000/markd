//! YAML Front Matter（文档元数据）结构化模型。
//!
//! 与参考页 `markdown-toolbar.html` 中的 `YFM` 逻辑逐条对齐：
//! - 核心字段强类型：`title / date / author / description / tags / categories /
//!   aliases / status / layout / permalink`；
//! - 其它键值对进 `custom`，保存时不丢失；
//! - `parse_yaml` 容忍行内列表、缩进 `-` 列表、`draft` / `published` 两种写法；
//! - `to_yaml` 固定字段顺序，按参考页的规则决定裸写还是加引号。

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct YfmCustom {
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct YfmState {
    pub title: String,
    pub date: String,
    pub author: String,
    pub description: String,
    pub tags: Vec<String>,
    pub categories: Vec<String>,
    pub aliases: Vec<String>,
    /// `published` / `draft`
    pub status: String,
    pub layout: String,
    pub permalink: String,
    pub custom: Vec<YfmCustom>,
}

impl Default for YfmState {
    fn default() -> Self {
        Self {
            title: String::new(),
            date: String::new(),
            author: String::new(),
            description: String::new(),
            tags: Vec::new(),
            categories: Vec::new(),
            aliases: Vec::new(),
            status: "published".to_string(),
            layout: String::new(),
            permalink: String::new(),
            custom: Vec::new(),
        }
    }
}

impl YfmState {
    /// 归一化：去空白、状态收敛到 published/draft、空自定义项丢弃。
    pub fn normalize(mut self) -> Self {
        let clean_vec = |v: Vec<String>| -> Vec<String> {
            v.into_iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        };
        self.title = self.title.trim_end_matches(['\r', '\n']).to_string();
        self.date = self.date.trim().to_string();
        self.author = self.author.trim().to_string();
        self.description = self.description.trim_end_matches(['\r', '\n']).to_string();
        self.layout = self.layout.trim().to_string();
        self.permalink = self.permalink.trim().to_string();
        self.tags = clean_vec(self.tags);
        self.categories = clean_vec(self.categories);
        self.aliases = clean_vec(self.aliases);
        if self.status != "draft" {
            self.status = "published".to_string();
        }
        self.custom = self
            .custom
            .into_iter()
            .filter(|p| !p.key.trim().is_empty() || !p.value.trim().is_empty())
            .collect();
        self
    }

    /// 默认状态：标题取文档标题，日期由调用方传入（当前本地时间）。
    pub fn default_for(doc_title: &str, now: &str) -> Self {
        let title = doc_title.trim();
        YfmState {
            title: if title.is_empty() {
                "未命名文档".to_string()
            } else {
                title.to_string()
            },
            date: now.to_string(),
            tags: vec!["Markdown".to_string(), "编辑器".to_string()],
            status: "published".to_string(),
            ..Default::default()
        }
    }

    pub fn is_draft(&self) -> bool {
        self.status == "draft"
    }

    /// 卡片上的标题：空标题回落到「未命名文档」。
    pub fn display_title(&self) -> &str {
        if self.title.trim().is_empty() {
            "未命名文档"
        } else {
            self.title.trim()
        }
    }
}

/// 反引号/引号包裹的标量去壳：双引号还原 `\n` `\"` `\\`，单引号还原 `''`。
pub fn unquote(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 {
        let bytes = t.as_bytes();
        let first = bytes[0];
        let last = *bytes.last().unwrap_or(&0);
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            let inner = &t[1..t.len() - 1];
            if first == b'"' {
                let mut out = String::with_capacity(inner.len());
                let mut chars = inner.chars().peekable();
                while let Some(c) = chars.next() {
                    if c == '\\' {
                        match chars.peek().copied() {
                            Some('n') => {
                                out.push('\n');
                                chars.next();
                            }
                            Some('"') => {
                                out.push('"');
                                chars.next();
                            }
                            Some('\\') => {
                                out.push('\\');
                                chars.next();
                            }
                            _ => out.push(c),
                        }
                    } else {
                        out.push(c);
                    }
                }
                return out;
            }
            return inner.replace("''", "'");
        }
    }
    t.to_string()
}

/// 拆分 `[a, "b,c"]` 形式（已去掉外层方括号）的行内列表。
pub fn split_list(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for ch in s.chars() {
        if let Some(q) = quote {
            cur.push(ch);
            if ch == q {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
            cur.push(ch);
        } else if ch == ',' {
            out.push(cur.clone());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out.into_iter()
        .map(|x| unquote(&x))
        .filter(|x| !x.is_empty())
        .collect()
}

fn is_true_word(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "true" | "yes" | "on" | "1"
    )
}

fn is_false_word(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "false" | "no" | "off" | "0"
    )
}

/// 解析 Front Matter YAML 正文（不含 `---` 围栏也行，围栏行会被忽略）。
pub fn parse_yaml(txt: &str) -> YfmState {
    let mut st = YfmState::default();
    let mut list_key: Option<&'static str> = None;
    for raw in txt.lines() {
        let line = raw.trim_end();
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed == "---" {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('-') {
            if list_key.is_some() && (rest.starts_with(' ') || rest.starts_with('\t')) {
                let val = unquote(rest.trim_start());
                if !val.is_empty() {
                    match list_key {
                        Some("tags") => st.tags.push(val),
                        Some("categories") => st.categories.push(val),
                        Some("aliases") => st.aliases.push(val),
                        _ => {}
                    }
                }
                continue;
            }
        }
        list_key = None;
        // 键: 值（键首字符不能是空白/#/:）
        let Some(colon) = line.find(':') else {
            continue;
        };
        let key = line[..colon].trim();
        if key.is_empty()
            || key.starts_with('#')
            || key.starts_with(':')
            || line[..colon].starts_with(char::is_whitespace)
        {
            continue;
        }
        let rest = line[colon + 1..].trim();
        match key {
            "tags" | "categories" | "aliases" => {
                let values: Vec<String> = if rest.is_empty() {
                    list_key = Some(match key {
                        "tags" => "tags",
                        "categories" => "categories",
                        _ => "aliases",
                    });
                    Vec::new()
                } else if rest.starts_with('[') && rest.ends_with(']') {
                    split_list(&rest[1..rest.len() - 1])
                } else {
                    let v = unquote(rest);
                    if v.is_empty() { Vec::new() } else { vec![v] }
                };
                match key {
                    "tags" => st.tags = values,
                    "categories" => st.categories = values,
                    _ => st.aliases = values,
                }
            }
            "title" => st.title = unquote(rest),
            "date" => st.date = unquote(rest),
            "author" => st.author = unquote(rest),
            "description" | "excerpt" => st.description = unquote(rest),
            "layout" => st.layout = unquote(rest),
            "permalink" => st.permalink = unquote(rest),
            "draft" => {
                st.status = if is_true_word(&unquote(rest)) {
                    "draft".to_string()
                } else {
                    "published".to_string()
                }
            }
            "published" => {
                st.status = if is_false_word(&unquote(rest)) {
                    "draft".to_string()
                } else {
                    "published".to_string()
                }
            }
            _ => st.custom.push(YfmCustom {
                key: key.to_string(),
                value: if rest.is_empty() {
                    String::new()
                } else {
                    unquote(rest)
                },
            }),
        }
    }
    st.normalize()
}

pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn looks_bool(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "true" | "false" | "yes" | "no" | "on" | "off" | "null" | "~"
    )
}

fn looks_num(s: &str) -> bool {
    let t = s.trim();
    let t = t.strip_prefix('-').unwrap_or(t);
    if t.is_empty() {
        return false;
    }
    let mut parts = t.split('.');
    let int = parts.next().unwrap_or("");
    let frac = parts.next();
    if parts.next().is_some() {
        return false;
    }
    !int.is_empty()
        && int.chars().all(|c| c.is_ascii_digit())
        && frac.is_none_or(|f| !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()))
}

/// `YYYY-MM-DD` 或带时间与时区后缀的日期；与参考页 `yfmLooksDate` 同口径。
pub fn looks_date(s: &str) -> bool {
    let t = s.trim();
    let b = t.as_bytes();
    if b.len() < 10 {
        return false;
    }
    if !(b[0..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit))
    {
        return false;
    }
    if b.len() == 10 {
        return true;
    }
    let rest = &t[10..];
    let rest = rest.strip_prefix(' ').or_else(|| rest.strip_prefix('T'));
    let Some(rest) = rest else {
        return false;
    };
    // HH:mm[:ss][.fff][Z|±HH:mm|±HHmm]
    let bytes = rest.as_bytes();
    if bytes.len() < 5
        || !bytes[0..2].iter().all(u8::is_ascii_digit)
        || bytes[2] != b':'
        || !bytes[3..5].iter().all(u8::is_ascii_digit)
    {
        return false;
    }
    let mut pos = 5;
    if bytes.get(pos) == Some(&b':') {
        if bytes.len() < pos + 3 || !bytes[pos + 1..pos + 3].iter().all(u8::is_ascii_digit) {
            return false;
        }
        pos += 3;
    }
    if bytes.get(pos) == Some(&b'.') {
        let start = pos + 1;
        let mut end = start;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        if end == start {
            return false;
        }
        pos = end;
    }
    if pos == bytes.len() {
        return true;
    }
    let tail = &rest[pos..];
    if tail == "Z" {
        return true;
    }
    // ±HH:mm / ±HHmm
    let Some(sign) = tail.chars().next() else {
        return false;
    };
    if sign != '+' && sign != '-' {
        return false;
    }
    let digits: String = tail.chars().skip(1).filter(|c| *c != ':').collect();
    digits.len() == 4 && digits.chars().all(|c| c.is_ascii_digit())
}

fn plain_scalar(s: &str) -> Option<String> {
    if s.is_empty() || s != s.trim() {
        return None;
    }
    if looks_bool(s) || looks_num(s) || looks_date(s) {
        return None;
    }
    if let Some(c) = s.chars().next()
        && matches!(
            c,
            '-' | '?'
                | ':'
                | ','
                | '['
                | ']'
                | '{'
                | '}'
                | '#'
                | '&'
                | '*'
                | '!'
                | '|'
                | '>'
                | '\''
                | '"'
                | '%'
                | '@'
                | '`'
        )
    {
        return None;
    }
    if s.contains([':', ',', '#', '\n', '\r']) {
        return None;
    }
    Some(s.to_string())
}

pub fn scalar(s: &str) -> String {
    plain_scalar(s).unwrap_or_else(|| quote(s))
}

fn yaml_key(k: &str) -> String {
    let t = k.trim();
    if !t.is_empty()
        && t.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '_' | '.' | '-')
                || ('\u{4e00}'..='\u{9fa5}').contains(&c)
        })
    {
        t.to_string()
    } else {
        quote(t)
    }
}

/// 自定义属性值：识别布尔/数字/列表，其余按字符串输出。
pub fn custom_value(v: &str) -> String {
    let t = v.trim();
    if t.is_empty() {
        return "\"\"".to_string();
    }
    if t.starts_with('[') && t.ends_with(']') && t.len() >= 2 {
        let items: Vec<String> = split_list(&t[1..t.len() - 1])
            .iter()
            .map(|x| scalar(x))
            .collect();
        return format!("[{}]", items.join(", "));
    }
    if looks_bool(t) {
        let l = t.to_ascii_lowercase();
        return match l.as_str() {
            "on" | "yes" => "true".to_string(),
            "off" | "no" => "false".to_string(),
            _ => l,
        };
    }
    if looks_num(t) {
        return t.to_string();
    }
    scalar(t)
}

impl YfmState {
    /// 规范化输出（固定字段顺序，与参考页 `yfmToYAML` 一致）。
    pub fn to_yaml(&self) -> String {
        let st = self.clone().normalize();
        let mut out = vec!["---".to_string()];
        if !st.title.is_empty() {
            out.push(format!("title: {}", quote(&st.title)));
        }
        if !st.date.is_empty() {
            out.push(format!(
                "date: {}",
                if looks_date(&st.date) {
                    st.date.trim().to_string()
                } else {
                    quote(&st.date)
                }
            ));
        }
        if !st.author.is_empty() {
            out.push(format!("author: {}", quote(&st.author)));
        }
        out.push(format!(
            "draft: {}",
            if st.status == "draft" {
                "true"
            } else {
                "false"
            }
        ));
        if !st.tags.is_empty() {
            out.push("tags:".to_string());
            for t in &st.tags {
                out.push(format!("  - {}", scalar(t)));
            }
        }
        if !st.categories.is_empty() {
            out.push(format!(
                "categories: [{}]",
                st.categories
                    .iter()
                    .map(|x| scalar(x))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if !st.description.is_empty() {
            out.push(format!("description: {}", quote(&st.description)));
        }
        if !st.layout.is_empty() {
            out.push(format!("layout: {}", scalar(&st.layout)));
        }
        if !st.permalink.is_empty() {
            out.push(format!("permalink: {}", scalar(&st.permalink)));
        }
        if !st.aliases.is_empty() {
            out.push("aliases:".to_string());
            for a in &st.aliases {
                out.push(format!("  - {}", scalar(a)));
            }
        }
        for p in &st.custom {
            let k = p.key.trim();
            if k.is_empty() {
                continue;
            }
            out.push(format!("{}: {}", yaml_key(k), custom_value(&p.value)));
        }
        out.push("---".to_string());
        out.join("\n")
    }

    /// 完整块源码（含首尾 `---`）。
    pub fn to_source(&self) -> String {
        self.to_yaml()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_serialize_roundtrip() {
        let src = "---\ntitle: \"Rust 编辑器\"\ndate: 2026-12-23 10:11:12\nauthor: \"张三\"\ndraft: false\ntags:\n  - Markdown\n  - 编辑器\ncategories: [技术, \"Rust, Egui\"]\ndescription: \"一段摘要\"\nlayout: post\npermalink: /markd/\naliases:\n  - mk\nlang: zh-CN\ntoc: true\nweight: 12\n---";
        let st = parse_yaml(src);
        assert_eq!(st.title, "Rust 编辑器");
        assert_eq!(st.tags, vec!["Markdown", "编辑器"]);
        assert_eq!(st.categories, vec!["技术", "Rust, Egui"]);
        assert_eq!(st.status, "published");
        assert_eq!(st.custom.len(), 3);
        assert_eq!(st.custom[0].key, "lang");
        let yaml = st.to_yaml();
        assert!(yaml.contains("title: \"Rust 编辑器\""));
        assert!(yaml.contains("draft: false"));
        assert!(yaml.contains("categories: [技术, \"Rust, Egui\"]"));
        assert!(yaml.contains("toc: true"));
        let again = parse_yaml(&yaml);
        assert_eq!(again, st);
    }

    #[test]
    fn draft_and_empty_values() {
        let st = parse_yaml("draft: yes\ntitle: 标题\ntags: [a, b]\ncustom:\n");
        assert_eq!(st.status, "draft");
        assert_eq!(st.tags, vec!["a", "b"]);
        assert_eq!(st.custom[0].key, "custom");
        let out = st.to_yaml();
        assert!(out.contains("draft: true"));
        assert!(out.contains("custom: \"\""));
    }
}
