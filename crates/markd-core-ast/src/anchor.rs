//! 锚点：站内/跨文件跳转用的「标题锚」与显式 `<a id=…>` 锚点。
//!
//! 这里的规则刻意贴 GitHub / Typora / VS Code 预览的通行做法，而不是自造语法：
//!
//! - 跳标题用 `[文字](#标题slug)`：slug 就是标题文字小写、空白折成 `-`、去掉标点，
//!   中日韩文字原样保留（`# 第四纪更新世` → `#第四纪更新世`）。同一篇里重名的标题
//!   按 GitHub 的规则依次加 `-1`、`-2`。
//! - 跨文件跳转写相对路径：`[文字](笔记/某篇.md#标题slug)`，和图片、附件的相对
//!   路径同一套解析（`workspace::resolve`）。
//! - 自定义锚点写 HTML：`<a id="名字"></a>`（GitHub、Typora、Obsidian、VS Code
//!   都认；`<span id>`、`<a name>` 也一并识别，照顾别处粘来的文档）。
//!
//! 解析时对形状放宽：`#slug`、`#标题原文`、`#%E6%A0%87%E9%A2%98`、`#自定义id`
//! 都试一遍，所以别的编辑器（Obsidian 写原文、某些工具写百分号编码）生成的链接
//! 也能在本编辑器里跳到位。

use crate::ast::Block;

/// 书签在 Markdown 源码里的 id 前缀：书签同样写成 `<a id="markd-bookmark-N"></a>`，
/// 渲染时由编辑器在左侧留白画出丝带，不计入「锚点」列表。
pub const BOOKMARK_ID_PREFIX: &str = "markd-bookmark-";

/// 是否是编辑器书签生成的显式锚点 id。
pub fn is_bookmark_id(id: &str) -> bool {
    id.starts_with(BOOKMARK_ID_PREFIX)
}

/// 源码里一段书签标签（`<a id="markd-bookmark-N"></a>`）的位置。
/// `char_start..char_end` 是相对被扫描字符串的**字符**下标，方便直接和 galley 的
/// 字符下标对齐（egui 的 TextEdit / LayoutJob 都按字符计）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookmarkTagSpan {
    pub id: String,
    pub char_start: usize,
    pub char_end: usize,
}

/// 扫描字符串里所有书签标签，按出现顺序返回 id 与字符区间。
///
/// 只认编辑器书签（id 以 [`BOOKMARK_ID_PREFIX`] 开头）的 `<a ...></a>`；
/// 普通自定义锚点与正文里的其它 HTML 不参与。
pub fn bookmark_tag_spans(src: &str) -> Vec<BookmarkTagSpan> {
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut char_pos = 0usize;
    while i < src.len() {
        // 先用字节查找跳到下一个可能的 `<a`，避免每个字符都切片判断；
        // 跳过的片段一次性折算字符数，整条扫描仍是严格的 O(n)。
        let Some(rel) = src[i..].find("<a") else {
            break;
        };
        let at = i + rel;
        char_pos += src[i..at].chars().count();
        i = at;
        let mut matched = false;
        if let Some(gt) = src[i..].find('>') {
            let open_end = i + gt + 1;
            let open = &src[i..open_end];
            if let Some(id) = explicit_ids(open).into_iter().find(|id| is_bookmark_id(id))
                && let Some(close) = src[open_end..].find("</a>")
            {
                let end = open_end + close + 4;
                let char_start = char_pos;
                let char_end = char_start + src[i..end].chars().count();
                out.push(BookmarkTagSpan {
                    id,
                    char_start,
                    char_end,
                });
                char_pos = char_end;
                i = end;
                matched = true;
            }
        }
        if !matched {
            let Some(ch) = src[i..].chars().next() else {
                break;
            };
            i += ch.len_utf8();
            char_pos += 1;
        }
    }
    out
}

/// 只统计当前文档里的书签数量（顶部提示卡用），不拼接全文、不构建行文本。
/// 书签标签是行内 HTML，一定完整落在某个块源码内部。
pub fn bookmark_count(blocks: &[Block]) -> usize {
    blocks
        .iter()
        .filter(|b| b.source().contains("<a"))
        .map(|b| bookmark_tag_spans(b.source()).len())
        .sum()
}

/// 文档里一个书签的展示信息：位置与所在行摘要，供弹窗 / 顶部提示使用。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bookmark {
    pub id: String,
    pub number: usize,
    /// 所在块下标。
    pub block: usize,
    /// 行号（从 1 开始，按整篇文档源码计）。
    pub line: usize,
    /// 列号（从 1 开始，按字符计）。
    pub col: usize,
    /// 所在行的纯文本摘要（去掉书签标签与常见块级前缀）。
    pub snippet: String,
}

/// 收集整篇文档里的书签，按出现顺序返回。
pub fn bookmarks(blocks: &[Block]) -> Vec<Bookmark> {
    // 无书签的文档占绝大多数：连全文都不拼，直接返回空表。
    if !blocks.iter().any(|b| b.source().contains("<a")) {
        return Vec::new();
    }
    let total_bytes: usize = blocks.iter().map(|b| b.source().len()).sum();
    let mut src = String::with_capacity(total_bytes + blocks.len());
    let mut block_starts: Vec<usize> = Vec::with_capacity(blocks.len());
    let mut char_count = 0usize;
    for (bi, b) in blocks.iter().enumerate() {
        if bi > 0 {
            src.push('\n');
            char_count += 1;
        }
        let s = b.source();
        block_starts.push(char_count);
        char_count += s.chars().count();
        src.push_str(s);
    }
    let spans = bookmark_tag_spans(&src);
    if spans.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = src.chars().collect();
    let mut line_starts = vec![0usize];
    for (i, &c) in chars.iter().enumerate() {
        if c == '\n' {
            line_starts.push(i + 1);
        }
    }
    let mut out = Vec::new();
    for span in spans {
        let line_idx = line_starts
            .partition_point(|&s| s <= span.char_start)
            .saturating_sub(1);
        let line_start = line_starts.get(line_idx).copied().unwrap_or(0);
        let line_end = line_starts
            .get(line_idx + 1)
            .map(|&s| s.saturating_sub(1))
            .unwrap_or(chars.len());
        let line_text: String = chars[line_start.min(chars.len())..line_end.min(chars.len())]
            .iter()
            .collect();
        let cleaned = strip_bookmark_tags(&line_text);
        let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut snippet = collapsed.trim().to_string();
        // 去掉行首常见的块级标记（标题 `#`、引用 `>`、列表 `- / * / + / 1.`）。
        loop {
            let before = snippet.len();
            snippet = snippet
                .trim_start_matches(|c: char| {
                    c == '#' || c == '>' || c == '-' || c == '*' || c == '+' || c.is_whitespace()
                })
                .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ')')
                .trim_start()
                .to_string();
            if snippet.len() == before {
                break;
            }
        }
        if snippet.is_empty() {
            snippet = "（空行）".to_string();
        }
        if snippet.chars().count() > 46 {
            snippet = snippet.chars().take(45).collect::<String>() + "…";
        }
        let block = block_starts
            .partition_point(|&s| s <= span.char_start)
            .saturating_sub(1);
        let number = span
            .id
            .strip_prefix(BOOKMARK_ID_PREFIX)
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(out.len() + 1);
        out.push(Bookmark {
            id: span.id,
            number,
            block,
            line: line_idx + 1,
            col: span.char_start.saturating_sub(line_start) + 1,
            snippet,
        });
    }
    out
}

fn strip_bookmark_tags(src: &str) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    while i < src.len() {
        if src[i..].starts_with("<a") {
            if let Some(gt) = src[i..].find('>') {
                let open_end = i + gt + 1;
                let open = &src[i..open_end];
                if explicit_ids(open).iter().any(|id| is_bookmark_id(id)) {
                    if let Some(close) = src[open_end..].find("</a>") {
                        i = open_end + close + 4;
                        continue;
                    }
                }
            }
        }
        let Some(ch) = src[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// 一个可跳转的锚点（标题或显式标签）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anchor {
    /// 链接里 `#` 后面写的东西：标题是生成的 slug，显式锚点是 id 原文。
    pub slug: String,
    /// 展示用文字（标题原文）；显式锚点为空串。
    pub title: String,
    /// 所在块下标。
    pub block: usize,
    /// 标题层级 1..=6；显式锚点为 0。
    pub level: u8,
    /// true = 文档里手写的 `<a id=…>`，false = 标题自动生成。
    pub explicit: bool,
}

impl Anchor {
    /// 列表里显示的样子：标题带层级缩进，显式锚点标出 id。
    pub fn label(&self) -> String {
        if self.explicit {
            format!("#{}（自定义锚点）", self.slug)
        } else {
            self.title.clone()
        }
    }
}

/// 标题 → GitHub 风格 slug。
///
/// 规则与 GitHub / Typora 一致：转小写、空白折成一个 `-`、去掉标点，
/// 保留字母、数字、`-`、`_` 与中日韩文字。全被过滤掉时返回空串，由
/// [`collect`] 兜底成 `section-N`。
pub fn slugify(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_dash = false;
    for ch in text.trim().chars() {
        if ch.is_whitespace() {
            // 连续空白只折一个 `-`，且不落在首尾。
            if !out.is_empty() {
                pending_dash = true;
            }
            continue;
        }
        let keep = ch.is_alphanumeric() || ch == '-' || ch == '_' || is_cjk(ch);
        if !keep {
            continue;
        }
        if pending_dash && !out.ends_with('-') {
            out.push('-');
        }
        pending_dash = false;
        for low in ch.to_lowercase() {
            out.push(low);
        }
    }
    out.trim_matches('-').to_string()
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30ff     // 平假名 / 片假名
        | 0x3400..=0x4dbf   // 扩展 A
        | 0x4e00..=0x9fff   // 基本区
        | 0xf900..=0xfaff   // 兼容表意
        | 0xac00..=0xd7af   // 谚文
    )
}

/// 自定义锚点 id 的规范化：去掉首尾空白与 `#`，空白折成 `-`，
/// 只留字母数字、`-`、`_` 与中日韩文字——这些字符在各种渲染器里都不用转义。
pub fn normalize_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.trim().trim_start_matches('#').chars() {
        if ch.is_whitespace() {
            if !out.is_empty() && !out.ends_with('-') {
                out.push('-');
            }
            continue;
        }
        if ch.is_alphanumeric() || ch == '-' || ch == '_' || is_cjk(ch) {
            out.push(ch);
        }
    }
    out.trim_matches('-').to_string()
}

/// 给标题分配锚点 id：同一篇里重名依次加 `-1`、`-2`（GitHub 规则）。
///
/// 文档里的 `#锚点` 链接、导出 HTML 的 `<hN id>`、导出页里的目录三处必须用
/// 同一个分配顺序，否则导出的锚点链接会点到第一篇同名标题上。
#[derive(Default)]
pub struct Slugger {
    seen: std::collections::HashMap<String, usize>,
    empty: usize,
}

impl Slugger {
    pub fn new() -> Self {
        Self::default()
    }

    /// 下一个标题的 id。标题里没有可用的字母数字时退回 `section-1`、`section-2`。
    pub fn next(&mut self, title: &str) -> String {
        let mut slug = slugify(title);
        if slug.is_empty() {
            self.empty += 1;
            slug = format!("section-{}", self.empty);
        }
        let n = self.seen.entry(slug.clone()).or_insert(0);
        if *n > 0 {
            slug = format!("{slug}-{n}");
        }
        *n += 1;
        slug
    }
}

/// 整篇文档的锚点（按块顺序）：标题自动 slug + 手写 `<a id>` 的显式锚点。
///
/// 同名标题按 GitHub 规则加 `-1`、`-2` 后缀，链接才能各自落到对应的那一段。
pub fn collect(blocks: &[Block]) -> Vec<Anchor> {
    let mut out: Vec<Anchor> = Vec::new();
    let mut slugger = Slugger::new();
    for (i, b) in blocks.iter().enumerate() {
        for id in explicit_ids(b.source()) {
            if is_bookmark_id(&id) {
                continue;
            }
            out.push(Anchor {
                slug: id,
                title: String::new(),
                block: i,
                level: 0,
                explicit: true,
            });
        }
        let Some((level, title)) = b.heading() else {
            continue;
        };
        // 重名：第二次开始加 -1、-2，与 GitHub（以及导出 HTML 的 id）一致。
        out.push(Anchor {
            slug: slugger.next(&title),
            title,
            block: i,
            level,
            explicit: false,
        });
    }
    out
}

/// 把链接里的 fragment 解析成块下标（`#` 之前的部分由调用方处理）。
///
/// 依次尝试：原始值、百分号解码后的值，各自再试「显式 id 精确匹配」与
/// 「标题 slug 匹配」，最后把 fragment 当标题原文 slug 化再试一次。
pub fn resolve(blocks: &[Block], frag: &str) -> Option<usize> {
    let raw = frag.trim().trim_start_matches('#');
    if raw.is_empty() {
        return None;
    }
    let anchors = collect(blocks);
    let mut candidates: Vec<String> = vec![raw.to_string()];
    let decoded = crate::percent_decode(raw);
    if decoded != raw {
        candidates.push(decoded);
    }
    if let Some(last) = candidates.last().cloned() {
        let slugged = slugify(&last);
        if !slugged.is_empty() && slugged != last {
            candidates.push(slugged);
        }
    }
    for c in &candidates {
        let c = c.trim();
        if let Some(a) = anchors.iter().find(|a| a.slug == c) {
            return Some(a.block);
        }
        // 标题原文（Obsidian 这类工具直接写 `#标题`）也认。
        let s = slugify(c);
        if !s.is_empty()
            && let Some(a) = anchors.iter().find(|a| !a.explicit && a.slug == s)
        {
            return Some(a.block);
        }
    }
    None
}

/// 从一段块源码里抽出显式锚点的 id：`<a id="x">`、`<a name='x'>`、`<span id=x>`…
///
/// 只认 `a` / `span` / `div` / `p` 这几种标签上的 `id` / `name` 属性，避免把
/// 正文里 `data-id=` 之类的属性误当锚点。属性值支持单引号、双引号与无引号三种写法。
pub fn explicit_ids(src: &str) -> Vec<String> {
    const TAGS: [&str; 4] = ["a", "span", "div", "p"];
    let bytes = src.as_bytes();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        // 取这一行的标签，`>` 收尾（标签里不会跨行）。
        let Some(end) = src[i..].find('>').map(|k| i + k) else {
            break;
        };
        let tag = &src[i + 1..end];
        let mut rest = tag.trim_start_matches('/').trim_start();
        let name_len = rest
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(rest.len());
        let name = rest[..name_len].to_ascii_lowercase();
        rest = &rest[name_len..];
        if TAGS.contains(&name.as_str()) {
            for attr in ["id", "name"] {
                if let Some(v) = attr_value(rest, attr)
                    && !v.is_empty()
                {
                    out.push(v);
                }
            }
        }
        i = end + 1;
    }
    out
}

/// 在标签的属性串里找一个属性的值（单引号 / 双引号 / 无引号都认）。
fn attr_value(attrs: &str, want: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let mut from = 0usize;
    while let Some(k) = lower[from..].find(want) {
        let at = from + k;
        from = at + want.len();
        // 属性名左边必须是空白，右边必须是 `=`（否则 `data-id` 也会命中）。
        let before_ok = at == 0 || lower.as_bytes()[at - 1].is_ascii_whitespace();
        let after = lower[from..].trim_start();
        if !before_ok || !after.starts_with('=') {
            continue;
        }
        let after = after[1..].trim_start();
        let (quote, body) = match after.chars().next() {
            Some(q @ ('"' | '\'')) => (Some(q), &after[1..]),
            _ => (None, after),
        };
        let val = match quote {
            Some(q) => body.split(q).next().unwrap_or(""),
            None => body
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or(""),
        };
        return Some(val.trim().to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast;

    #[test]
    fn slug_matches_github_style() {
        assert_eq!(slugify("第四纪更新世"), "第四纪更新世");
        assert_eq!(slugify("Hello World"), "hello-world");
        assert_eq!(slugify("  前后空白  "), "前后空白");
        assert_eq!(slugify("1. 概述"), "1-概述");
        assert_eq!(slugify("A/B 测试（一）"), "ab-测试一");
        assert_eq!(slugify("snake_case_name"), "snake_case_name");
        assert_eq!(slugify("***"), "");
    }

    #[test]
    fn collects_heading_and_explicit_anchors() {
        let blocks = ast::parse("# 第一章\n\n正文 <a id=\"here\"></a>\n\n## 第一章\n\n## 第一章");
        let anchors = collect(&blocks);
        let slugs: Vec<&str> = anchors.iter().map(|a| a.slug.as_str()).collect();
        // 重名标题按 GitHub 规则加后缀；显式锚点排在同一块的开头。
        assert_eq!(slugs, vec!["第一章", "here", "第一章-1", "第一章-2"]);
        assert_eq!(anchors[1].block, 2);
        assert!(anchors[1].explicit);
    }

    #[test]
    fn accepts_several_explicit_spellings() {
        let ids = explicit_ids("<a name='old'></a><SPAN id=x>t</SPAN><a data-id=\"no\">");
        assert_eq!(ids, vec!["old".to_string(), "x".to_string()]);
    }

    #[test]
    fn resolves_raw_slug_encoded_and_explicit() {
        let blocks = ast::parse("# 第四纪更新世\n\n正文 <a id=\"pin\"></a>");
        assert_eq!(resolve(&blocks, "#第四纪更新世"), Some(0));
        assert_eq!(resolve(&blocks, "第四纪更新世"), Some(0));
        assert_eq!(
            resolve(
                &blocks,
                "#%E7%AC%AC%E5%9B%9B%E7%BA%AA%E6%9B%B4%E6%96%B0%E4%B8%96"
            ),
            Some(0)
        );
        assert_eq!(resolve(&blocks, "#pin"), Some(2));
        assert_eq!(resolve(&blocks, "#missing"), None);
    }

    #[test]
    fn normalizes_custom_ids() {
        assert_eq!(normalize_id("  #我的 锚点 "), "我的-锚点");
        assert_eq!(normalize_id("a/b?"), "ab");
        assert_eq!(normalize_id(""), "");
    }
}
