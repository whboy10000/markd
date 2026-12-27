//! 工具条格式激活态：根据当前活动块与光标/选区，算出「开始」「高级」页上应
//! 高亮的格式按钮。
//!
//! 只读当前活动块的可编辑文本，不扫描整篇文档。行内格式直接按编辑缓冲区里的
//! Markdown 标记（`**`、`<u>`、`<span style="color:…">`、反引号……）定位，
//! 字符下标与 `EditorState::last_cursor` / `sel` 使用同一套口径。

use crate::ast::Block;
use crate::document::Document;
use crate::editor::{self, EditorState};

/// 当前光标/选区命中的工具条格式。字段与开始页按钮一一对应；
/// 高级页的行内代码/代码块/代码组也共用这份结果。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ToolbarFormatState {
    pub paragraph: bool,
    pub heading: Option<u8>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub highlight: bool,
    /// `highlight` 来自 Markdown `==…==` 而非自定义背景色 span。
    pub highlight_default: bool,
    pub color: bool,
    pub list: bool,
    pub quote: bool,
    pub inline_code: bool,
    pub code_block: bool,
    pub code_group: bool,
}

impl ToolbarFormatState {
    pub(super) fn is_heading(&self, level: u8) -> bool {
        self.heading == Some(level)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InlineFmt {
    Bold,
    Italic,
    Underline,
    Strike,
    Highlight,
    Color,
    Code,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpenKind {
    Fmt(InlineFmt),
    /// `<span>` 但不涉及字体颜色：占住配对位置，避免把外层带颜色的 span
    /// 提前在里层 `</span>` 处收掉。
    SpanPlain,
}

#[derive(Clone, Copy, Debug)]
struct OpenFmt {
    kind: OpenKind,
    full_start: usize,
    content_start: usize,
    /// 是否来自 `==…==` 这类 Markdown 标记（而非 HTML span）。
    via_marker: bool,
}

#[derive(Clone, Copy, Debug)]
struct FmtRange {
    kind: InlineFmt,
    /// 含起止标记的整段区间（选区完全落在里面才算命中）。
    full_start: usize,
    full_end: usize,
    /// 正文内容区间（光标 / 选区必须与这里有实质交集）。
    content_start: usize,
    content_end: usize,
    via_marker: bool,
}

impl FmtRange {
    fn hit(&self, caret: usize, selection: Option<(usize, usize)>) -> bool {
        match selection {
            Some((a, b)) if b > a => {
                a >= self.full_start
                    && b <= self.full_end
                    && a < self.content_end
                    && b > self.content_start
            }
            _ => caret >= self.content_start && caret <= self.content_end,
        }
    }
}

/// 计算当前活动块的格式激活态。首页 / 无文档 / 源码模式下由调用方决定是否
/// 使用本结果（源码模式不接入光标，调用方传默认值即可）。
pub(super) fn current_format(doc: &Document, state: &EditorState) -> ToolbarFormatState {
    let Some(block) = doc.blocks.get(state.active) else {
        return ToolbarFormatState::default();
    };
    let mut out = ToolbarFormatState::default();
    match block {
        Block::Heading { level, .. } => out.heading = Some((*level).clamp(1, 6)),
        Block::Paragraph { .. } | Block::Div { .. } | Block::Blank { .. } => out.paragraph = true,
        Block::Quote { .. } => out.quote = true,
        Block::List { items, .. } => {
            out.list = true;
            if items.first().is_some_and(|i| i.quote > 0) {
                out.quote = true;
            }
        }
        Block::Code { quote, .. } => {
            out.code_block = true;
            if *quote > 0 {
                out.quote = true;
            }
        }
        Block::CodeGroup { quote, .. } => {
            out.code_group = true;
            if *quote > 0 {
                out.quote = true;
            }
        }
        _ => {}
    }

    // 段落与 div 的编辑缓冲就是块源码，直接借用避免每帧多克隆一份；
    // 标题/列表的缓冲已剥掉块前缀或行内标记，引用缓冲去掉了行首 `>`，
    // 都走 `block_buffer` 保持与光标同一口径。
    match block {
        Block::Paragraph { .. } | Block::Div { .. } => {
            apply_inline(&mut out, block.source(), state.last_cursor, state.sel);
        }
        Block::Heading { .. } | Block::List { .. } | Block::Quote { .. } => {
            let buf = editor::block_buffer(block);
            apply_inline(&mut out, &buf, state.last_cursor, state.sel);
        }
        _ => {}
    }
    out
}

fn apply_inline(
    out: &mut ToolbarFormatState,
    text: &str,
    caret: usize,
    selection: Option<(usize, usize)>,
) {
    if text.is_empty() {
        return;
    }
    for r in collect_inline_ranges(text) {
        if !r.hit(caret, selection) {
            continue;
        }
        match r.kind {
            InlineFmt::Bold => out.bold = true,
            InlineFmt::Italic => out.italic = true,
            InlineFmt::Underline => out.underline = true,
            InlineFmt::Strike => out.strike = true,
            InlineFmt::Highlight => {
                out.highlight = true;
                if r.via_marker {
                    out.highlight_default = true;
                }
            }
            InlineFmt::Color => out.color = true,
            InlineFmt::Code => out.inline_code = true,
        }
    }
}

/// 扫描活动块编辑缓冲里成对的行内标记，返回各格式的字符区间。
/// 标记未闭合时按普通文字处理（与解析器行为一致）。
fn collect_inline_ranges(text: &str) -> Vec<FmtRange> {
    let cs: Vec<char> = text.chars().collect();
    let mut ranges = Vec::new();
    let mut stack: Vec<OpenFmt> = Vec::new();
    // 当前行内代码的开定界符长度（单反引号 / 双反引号…），闭合必须同长度。
    let mut code_ticks = 0usize;
    let mut i = 0usize;
    while i < cs.len() {
        let ch = cs[i];

        // 行内代码内部不再识别强调/标签标记，只等同长度的反引号闭合。
        if matches!(
            stack.last().map(|o| o.kind),
            Some(OpenKind::Fmt(InlineFmt::Code))
        ) {
            if ch == '`' {
                let n = cs[i..].iter().take_while(|&&c| c == '`').count();
                if n == code_ticks {
                    pop_matching(
                        &mut stack,
                        |o| o.kind == OpenKind::Fmt(InlineFmt::Code),
                        i,
                        i + n,
                        &mut ranges,
                    );
                }
                i += n;
                continue;
            }
            i += 1;
            continue;
        }

        if ch == '\\' {
            i = (i + 2).min(cs.len());
            continue;
        }
        if ch == '`' {
            let n = cs[i..].iter().take_while(|&&c| c == '`').count();
            code_ticks = n;
            stack.push(OpenFmt {
                kind: OpenKind::Fmt(InlineFmt::Code),
                full_start: i,
                content_start: i + n,
                via_marker: true,
            });
            i += n;
            continue;
        }
        if ch == '*' || ch == '_' {
            if cs.get(i + 1) == Some(&ch) {
                toggle_marker(&mut stack, &mut ranges, InlineFmt::Bold, i, i + 2);
                i += 2;
            } else {
                toggle_marker(&mut stack, &mut ranges, InlineFmt::Italic, i, i + 1);
                i += 1;
            }
            continue;
        }
        if ch == '~' && cs.get(i + 1) == Some(&'~') {
            toggle_marker(&mut stack, &mut ranges, InlineFmt::Strike, i, i + 2);
            i += 2;
            continue;
        }
        if ch == '=' && cs.get(i + 1) == Some(&'=') {
            toggle_marker(&mut stack, &mut ranges, InlineFmt::Highlight, i, i + 2);
            i += 2;
            continue;
        }
        if ch == '<' {
            if let Some(rel) = cs[i..].iter().position(|&c| c == '>') {
                let end = i + rel;
                let tag: String = cs[i..=end].iter().collect();
                let low = tag.to_ascii_lowercase();
                if let Some((is_close, name)) = html_tag_name(&low) {
                    match (is_close, name.as_str()) {
                        (false, "u") => push_tag(&mut stack, InlineFmt::Underline, i, end + 1),
                        (false, "em") => push_tag(&mut stack, InlineFmt::Italic, i, end + 1),
                        (false, "strong") => push_tag(&mut stack, InlineFmt::Bold, i, end + 1),
                        (false, "span") => {
                            let kind = if tag_has_color(&low) {
                                OpenKind::Fmt(InlineFmt::Color)
                            } else if tag_has_background(&low) {
                                OpenKind::Fmt(InlineFmt::Highlight)
                            } else {
                                OpenKind::SpanPlain
                            };
                            stack.push(OpenFmt {
                                kind,
                                full_start: i,
                                content_start: end + 1,
                                via_marker: false,
                            });
                        }
                        (true, "u") => close_tag(
                            &mut stack,
                            &mut ranges,
                            |k| k == OpenKind::Fmt(InlineFmt::Underline),
                            i,
                            end + 1,
                        ),
                        (true, "em") => close_tag(
                            &mut stack,
                            &mut ranges,
                            |k| k == OpenKind::Fmt(InlineFmt::Italic),
                            i,
                            end + 1,
                        ),
                        (true, "strong") => close_tag(
                            &mut stack,
                            &mut ranges,
                            |k| k == OpenKind::Fmt(InlineFmt::Bold),
                            i,
                            end + 1,
                        ),
                        (true, "span") => close_tag(
                            &mut stack,
                            &mut ranges,
                            |k| {
                                matches!(
                                    k,
                                    OpenKind::Fmt(InlineFmt::Color)
                                        | OpenKind::Fmt(InlineFmt::Highlight)
                                        | OpenKind::SpanPlain
                                )
                            },
                            i,
                            end + 1,
                        ),
                        _ => {}
                    }
                }
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    ranges
}

fn push_tag(stack: &mut Vec<OpenFmt>, kind: InlineFmt, start: usize, content_start: usize) {
    stack.push(OpenFmt {
        kind: OpenKind::Fmt(kind),
        full_start: start,
        content_start,
        via_marker: false,
    });
}

fn toggle_marker(
    stack: &mut Vec<OpenFmt>,
    ranges: &mut Vec<FmtRange>,
    kind: InlineFmt,
    start: usize,
    after: usize,
) {
    let target = OpenKind::Fmt(kind);
    if stack.iter().any(|o| o.kind == target) {
        pop_matching(stack, |o| o.kind == target, start, after, ranges);
    } else {
        stack.push(OpenFmt {
            kind: target,
            full_start: start,
            content_start: after,
            via_marker: true,
        });
    }
}

fn close_tag<F>(
    stack: &mut Vec<OpenFmt>,
    ranges: &mut Vec<FmtRange>,
    pred: F,
    start: usize,
    full_end: usize,
) where
    F: Fn(OpenKind) -> bool,
{
    pop_matching(stack, |o| pred(o.kind), start, full_end, ranges);
}

fn pop_matching<F>(
    stack: &mut Vec<OpenFmt>,
    pred: F,
    closing_start: usize,
    full_end: usize,
    ranges: &mut Vec<FmtRange>,
) where
    F: Fn(&OpenFmt) -> bool,
{
    let Some(pos) = stack.iter().rposition(&pred) else {
        return;
    };
    let open = stack[pos];
    // 匹配项及其内层未闭合标记一并丢弃，避免栈残留影响后续配对。
    stack.truncate(pos);
    if let OpenKind::Fmt(kind) = open.kind {
        if closing_start > open.content_start {
            ranges.push(FmtRange {
                kind,
                full_start: open.full_start,
                full_end,
                content_start: open.content_start,
                content_end: closing_start,
                via_marker: open.via_marker,
            });
        }
    }
}

/// 取标签名（小写）以及是否是闭合标签。`low` 已是 ASCII 小写且以 `<` 开头。
fn html_tag_name(low: &str) -> Option<(bool, String)> {
    let rest = low.strip_prefix('<')?;
    let (is_close, rest) = match rest.strip_prefix('/') {
        Some(r) => (true, r),
        None => (false, rest),
    };
    let rest = rest.trim_start();
    let n = rest
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(rest.len());
    if n == 0 {
        return None;
    }
    Some((is_close, rest[..n].to_string()))
}

fn span_style_has(low: &str, props: &[&str]) -> bool {
    let Some(pos) = low.find("style") else {
        return false;
    };
    let rest = low[pos + "style".len()..].trim_start();
    let Some(rest) = rest.strip_prefix('=') else {
        return false;
    };
    let rest = rest.trim_start();
    let (style, _) = match rest.chars().next() {
        Some(q @ ('"' | '\'')) => {
            let body = &rest[1..];
            match body.find(q) {
                Some(end) => (&body[..end], false),
                None => (body, false),
            }
        }
        Some(_) => (rest, false),
        None => return false,
    };
    style.split(';').any(|decl| {
        decl.split(':')
            .next()
            .map(|name| {
                let name = name.trim();
                props.iter().any(|p| name.eq_ignore_ascii_case(p))
            })
            .unwrap_or(false)
    })
}

/// `<span style="color:red; font-size:18px">` 这类开始标签里是否声明了前景色。
/// `background-color` 不算字体颜色。
fn tag_has_color(low: &str) -> bool {
    span_style_has(low, &["color"])
}

/// `<span style="background:#fde68a">` / `background-color` 声明了高亮底色。
fn tag_has_background(low: &str) -> bool {
    span_style_has(low, &["background", "background-color"])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_for(src: &str, caret: usize) -> ToolbarFormatState {
        let doc = Document::new(src, None);
        let mut st = EditorState::default();
        st.active = 0;
        st.last_cursor = caret;
        current_format(&doc, &st)
    }

    #[test]
    fn quote_with_bold_reports_both_formats_at_caret() {
        let src = "> 这里有 **加粗** 和 *斜体*";
        let buf = "这里有 **加粗** 和 *斜体*";
        let bold_at = buf.chars().position(|c| c == '加').unwrap();
        let st = state_for(src, bold_at);
        assert!(st.quote, "引用块应高亮「引用」");
        assert!(st.bold, "光标在 **加粗** 内应高亮「加粗」");
        assert!(!st.italic);
        assert!(!st.paragraph, "引用块不该同时高亮「正文段落」");

        let italic_at = buf.chars().position(|c| c == '斜').unwrap();
        let st = state_for(src, italic_at);
        assert!(st.quote);
        assert!(st.italic);
        assert!(!st.bold);

        let plain_at = buf.chars().position(|c| c == ' ').unwrap();
        let st = state_for(src, plain_at);
        assert!(st.quote);
        assert!(!st.bold && !st.italic);
    }

    #[test]
    fn selection_inside_format_or_whole_bold_line_activates() {
        let doc = Document::new("**加粗文字**", None);
        let mut st = EditorState::default();
        st.active = 0;

        st.last_cursor = 2;
        st.sel = Some((2, 6));
        assert!(current_format(&doc, &st).bold);

        // 整行全选（连隐藏的 ** 也一起选中）仍属于纯加粗内容。
        st.last_cursor = 0;
        st.sel = Some((0, "**加粗文字**".chars().count()));
        assert!(current_format(&doc, &st).bold);

        // 选区跨到加粗之外：混合格式不把加粗标为当前格式。
        let doc = Document::new("前缀 **加粗** 后缀", None);
        let mut st = EditorState::default();
        st.active = 0;
        st.last_cursor = 0;
        st.sel = Some((0, "前缀 **加粗**".chars().count()));
        let got = current_format(&doc, &st);
        assert!(!got.bold, "包含普通文字的混合选区不应高亮加粗");
    }

    #[test]
    fn background_span_reports_highlight_without_default_marker() {
        let src = "<span style=\"background:#fde68a\">高亮字</span>";
        let at = src.chars().position(|c| c == '亮').unwrap();
        let st = state_for(src, at);
        assert!(st.highlight, "背景色 span 应高亮工具条「高亮」按钮");
        assert!(!st.highlight_default, "自定义背景色不应标成默认高亮");

        let st = state_for("==高亮==", 3);
        assert!(st.highlight);
        assert!(st.highlight_default, "==…== 应标成默认高亮");
    }

    #[test]
    fn inline_tags_and_markers_are_recognized() {
        let cases = [
            ("==高亮==", "高", "highlight"),
            ("~~删除~~", "删", "strike"),
            ("<u>下划线</u>", "下", "underline"),
            ("<span style=\"color:#f00\">红字</span>", "红", "color"),
            ("<u>**加粗下划线**</u>", "加", "bold"),
        ];
        for (src, needle, flag) in cases {
            let at = src
                .chars()
                .position(|c| c == needle.chars().next().unwrap())
                .unwrap();
            let got = state_for(src, at);
            let hit = match flag {
                "highlight" => got.highlight,
                "strike" => got.strike,
                "underline" => got.underline,
                "color" => got.color,
                "bold" => got.bold,
                _ => false,
            };
            assert!(hit, "{src} 中光标落在 {needle:?} 应命中 {flag}");
        }
        let span = "<span style=\"color:#f00\">红字</span>";
        let at = span.chars().position(|c| c == '字').unwrap();
        let got = state_for(span, at);
        assert!(got.color, "Span 内嵌套位置仍应有颜色");
        let plain_span = "<span style=\"background-color:red\">红字</span>";
        let at = plain_span.chars().position(|c| c == '红').unwrap();
        let got = state_for(plain_span, at);
        assert!(!got.color, "background-color 不算字体颜色");
    }

    #[test]
    fn inline_code_skips_inner_markers_and_marks_code() {
        let src = "`**不是加粗**`";
        let got = state_for(src, 3);
        assert!(got.inline_code, "光标在反引号内容内应高亮行内代码");
        assert!(!got.bold, "行内代码里的 ** 不应被当成加粗");

        let got = state_for("普通 `代码` 文字", 0);
        assert!(!got.inline_code);
    }

    #[test]
    fn inline_code_double_backticks_keep_toolbar_state() {
        // 内容自带反引号时写入端会用双反引号包裹；中间的单个反引号是代码正文，
        // 不能把行内代码状态提前关掉。
        let src = "``这是把`行内代码`关联``尾";
        let at = src.chars().position(|c| c == '行').unwrap();
        assert!(
            state_for(src, at).inline_code,
            "双反引号内的正文应命中行内代码"
        );
        let at = src.chars().position(|c| c == '尾').unwrap();
        assert!(!state_for(src, at).inline_code, "闭合后的普通文字不应命中");

        // 首尾带反引号时会补空格，解析仍应认成一段代码。
        let src = "`` `a` ``";
        let at = src.chars().position(|c| c == 'a').unwrap();
        assert!(state_for(src, at).inline_code);
    }

    #[test]
    fn block_level_formats_follow_active_block() {
        let got = state_for("# 一级标题", 0);
        assert!(got.is_heading(1));
        assert!(!got.paragraph);

        let got = state_for("普通段落", 0);
        assert!(got.paragraph);
        assert!(!got.quote && !got.list);

        let got = state_for("- 列表项", 1);
        assert!(got.list);

        let got = state_for("```rust\nfn main() {}\n```", 0);
        assert!(got.code_block);
    }
}
