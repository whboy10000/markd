//! 编辑态块的源码重建：把编辑缓冲还原成 Markdown 源码。

use super::*;

/// 活动块的「编辑形态」：标题只编辑文字、代码块只编辑代码（不含围栏），
/// 像 Typora 那样直接在渲染结果上改，而不是切到 Markdown 源码。
#[derive(Clone)]
pub(super) enum EditKind {
    Source,
    Heading(u8),
    /// YAML Front Matter：只编辑 `---` 之间的 yaml 正文（不含围栏），
    /// 与代码块同构——正文可回车换行，写回时补回围栏。
    FrontMatter,
    /// 代码块：`quote` 表示它写在引用内部（源码每行带 `>` 前缀），
    /// 写回时要逐行补回前缀，编辑时左侧照渲染态显示引用竖线。
    Code {
        lang: String,
        quote: usize,
    },
    /// 图表块（mermaid 等）：编辑时隐藏 ``` 围栏，只编辑图形描述代码。
    Diagram(String),
    /// 代码组：编辑当前标签的代码（不含外层 ````code-group 与内层围栏），
    /// 切回渲染态时按标签列表重建整份源码。
    CodeGroup {
        items: Vec<crate::ast::CodeGroupItem>,
        tab: usize,
        quote: usize,
    },
    /// 连续列表（含任务列表）：整个列表作为一个块，编辑时隐藏每行行首标记
    /// （- / 1. / [ ]）与缩进，只编辑各项正文；复选框/圆点/编号照渲染态显示。
    List {
        items: Vec<crate::ast::ListItem>,
    },
    /// 引用块：编辑时隐藏 `>` 标记，只编辑正文，左侧引用竖线照常显示。
    Quote {
        level: usize,
    },
    /// 内容提示（`> [!NOTE]` 等）：编辑时不露出标记行与每行 `>` 前缀，
    /// 只编辑提示框里的正文，卡片造型/配色照渲染态显示。
    Callout {
        kind: crate::ast::CalloutKind,
        level: usize,
    },
}

impl EditKind {
    /// 围栏/壳本身就是块语义的编辑形态：代码块（含引用内）、图表块、代码组、
    /// YAML Front Matter、内容提示（`> [!KIND]`）。它们的 ` ``` ` / `---` /
    /// `> [!KIND]` 一旦丢掉，正文就掉成普通段落，所以：
    /// 1) 行首退格不把这类块并回上一块（见 `view` 的「行首退格」分支）；
    /// 2) 正文删空仍写回空围栏，不写空源码（见 `view` 的「普通输入写回」分支）。
    /// 退出办法：空块连按两次回车、块头「删除」按钮，或拖选后删除。
    pub(super) fn is_fenced(&self) -> bool {
        matches!(
            self,
            EditKind::Code { .. }
                | EditKind::Diagram(_)
                | EditKind::CodeGroup { .. }
                | EditKind::FrontMatter
                | EditKind::Callout { .. }
        )
    }

    pub(super) fn of(b: &Block) -> Self {
        match b {
            Block::Heading { level, .. } => EditKind::Heading(*level),
            Block::FrontMatter { .. } => EditKind::FrontMatter,
            Block::Code { lang, quote, .. } => EditKind::Code {
                lang: lang.clone(),
                quote: *quote,
            },
            Block::Diagram { kind, .. } => EditKind::Diagram(
                match kind {
                    crate::ast::DiagramKind::MindMap => "mindmap",
                    crate::ast::DiagramKind::GitGraph => "gitgraph",
                    crate::ast::DiagramKind::Architecture => "architecture",
                    _ => "mermaid",
                }
                .to_string(),
            ),
            Block::Quote { level, .. } => EditKind::Quote { level: *level },
            Block::Div { tag, source, .. } => {
                if let Some(kind) = crate::ast::callout_kind(tag) {
                    EditKind::Callout {
                        kind,
                        level: callout_level(source.as_str()),
                    }
                } else {
                    EditKind::Source
                }
            }
            Block::List { items, .. } => EditKind::List {
                items: items.clone(),
            },
            _ => EditKind::Source,
        }
    }

    /// 把编辑文本还原成 Markdown 源码。
    pub(super) fn rebuild(&self, text: &str) -> String {
        match self {
            EditKind::Source => text.to_string(),
            EditKind::Heading(level) => {
                format!(
                    "{} {}",
                    "#".repeat((*level).max(1) as usize),
                    text.trim_end()
                )
            }
            // Front Matter 与代码块同构：缓冲只有 yaml 正文，补回 `---` 围栏。
            // 同 Code 的口径——闭合围栏前总补一个换行：缓冲末尾的 \n 表示
            // 「末尾有一个空行」，解析器把正文行 join 成 yaml（不带末尾换行），
            // 不多补一个就会把回车产生的空行吃掉。
            EditKind::FrontMatter => {
                let mut s = String::with_capacity(text.len() + 8);
                s.push_str("---\n");
                s.push_str(text);
                s.push('\n');
                s.push_str("---");
                s
            }
            // 图表块与代码块同构：都补回 ```lang 围栏，往返一致。
            EditKind::Diagram(lang) => {
                let mut s = String::with_capacity(text.len() + lang.len() + 8);
                s.push_str("```");
                s.push_str(lang);
                s.push('\n');
                s.push_str(text);
                // 闭合围栏前总是补一个换行。解析器把 body 行用 \n 拼成 code
                //（不带末尾换行），所以缓冲末尾的 \n 表示「末尾有一个空行」，
                // 必须多补一个 \n 才能往返：缓冲 "abc\n" → 源码 "```lang\nabc\n\n```"
                // → 解析回 code "abc\n"。若只在不以 \n 结尾时补，回车产生的末尾
                // 空行会在写回后丢失。
                s.push('\n');
                s.push_str("```");
                s
            }
            EditKind::CodeGroup { items, tab, quote } => {
                // 只把当前标签的代码替换进标签列表，其余语言的代码原样保留。
                let mut items = items.clone();
                if let Some(it) = items.get_mut(*tab) {
                    it.code = text.to_string();
                }
                crate::ast::code_group_source_quoted(&items, *quote)
            }
            EditKind::Code { lang, quote } => {
                let mut s = String::with_capacity(text.len() + lang.len() + 16);
                if *quote == 0 {
                    s.push_str("```");
                    s.push_str(lang);
                    s.push('\n');
                    s.push_str(text);
                    s.push('\n');
                    s.push_str("```");
                    return s;
                }
                // 引用内的代码块：围栏和每一行正文都要带引用前缀，
                // 否则写回后代码块会「跑出」引用（解析器按行首 `>` 判断归属）。
                let p = ">".repeat(*quote);
                s.push_str(&p);
                s.push_str(" ```");
                s.push_str(lang);
                s.push('\n');
                for line in text.split('\n') {
                    s.push_str(&p);
                    if !line.is_empty() {
                        s.push(' ');
                        s.push_str(line);
                    }
                    s.push('\n');
                }
                s.push_str(&p);
                s.push_str(" ```");
                s
            }
            EditKind::List { items } => {
                if text.is_empty() {
                    return String::new();
                }
                let quote = items.first().map(|i| i.quote).unwrap_or(0);
                list_source_from_lines(text, items, quote)
            }
            EditKind::Quote { level } => {
                // 引用层级用连续 `>` 表示，解析器只认行首连续 `>`。
                // 正文本身以空格开头时（例如在引用开头删掉一个表情后留下
                // 前导空格）不再额外补空格，避免出现 `>  文字` 的双空格。
                let body = text.trim_end();
                let prefix = ">".repeat((*level).max(1));
                if body.is_empty() || body.starts_with(' ') {
                    format!("{prefix}{body}")
                } else {
                    format!("{prefix} {body}")
                }
            }
            EditKind::Callout { kind, level } => {
                // 编辑缓冲只含提示框正文；写回时补回 `> [!KIND]` 标记行，
                // 并给每一行正文补回同层级的 `>` 前缀（空行也保留 `> `，
                // 回车新增的空行才不会掉出提示框）。
                let prefix = ">".repeat((*level).max(1));
                let mut s = format!("{prefix} {}", kind.marker());
                for line in text.split('\n') {
                    s.push('\n');
                    s.push_str(&prefix);
                    s.push(' ');
                    s.push_str(line);
                }
                s
            }
        }
    }
}

/// 列表项在源码里的行首（引用前缀 + 缩进 + 标记 + 空格）。
pub(super) fn list_item_prefix(item: &crate::ast::ListItem) -> String {
    let mut s = " ".repeat(item.indent);
    s.push_str(&item.marker);
    s.push(' ');
    if item.quote > 0 {
        format!("{} {}", ">".repeat(item.quote), s)
    } else {
        s
    }
}

/// 用编辑缓冲的逐行正文 + 每项元数据（缩进/标记/引用层级）重建列表源码。
/// 缓冲行数可能因中间插入而多于 `items`：多出的行沿用最后一项的标记；
/// 少于 `items`（例如删掉中间一行）就只输出当前存在的行。
pub(super) fn list_source_from_lines(
    text: &str,
    items: &[crate::ast::ListItem],
    quote: usize,
) -> String {
    text.split('\n')
        .enumerate()
        .map(|(i, line)| {
            let item = items.get(i).or_else(|| items.last());
            let prefix = match item {
                Some(item) => list_item_prefix(item),
                None => {
                    if quote > 0 {
                        format!("{} - ", ">".repeat(quote))
                    } else {
                        "- ".to_string()
                    }
                }
            };
            format!("{prefix}{line}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 编辑缓冲里光标（字符下标）落在第几行（0 起）。
pub(super) fn list_line_at(text: &str, char_pos: usize) -> usize {
    text.chars().take(char_pos).filter(|c| *c == '\n').count()
}

/// 编辑缓冲第 `line` 行的字符区间（含行首、不含换行符）。
pub(super) fn list_line_char_range(text: &str, line: usize) -> (usize, usize) {
    let mut cur = 0usize;
    for (i, part) in text.split('\n').enumerate() {
        let start = cur;
        let len = part.chars().count();
        if i == line {
            return (start, start + len);
        }
        cur = start + len + 1;
    }
    let total = text.chars().count();
    (total, total)
}

/// 把当前块并回上一块：内容接在上一块末尾，光标停在拼接处。
pub(super) fn merge_into_previous_block(doc: &mut Document, state: &mut EditorState, cur: &str) {
    let active = state.active;
    if active == 0 {
        return;
    }
    // 围栏块（代码块/图表/代码组）由调用方用 `EditKind::is_fenced` 拦下，
    // 不会走到这里；代码组尤其危险：并块会把整组围栏当正文塞进上一段，
    // 其它标签的代码也跟着变成普通文字。
    let prev_block = doc.blocks.get(active - 1);
    // 光标落点要按「上一块的可编辑文本」长度算，不是源码长度：
    // 代码块的源码含 ```lang 与闭合围栏，比代码正文长。用源码长度会把
    // 光标放到超出正文的位置，egui 钳制后就跑到代码中间行。
    let prev_buf_len = prev_block
        .map(|b| block_buffer(b).chars().count())
        .unwrap_or(0);
    let mut prev = prev_block
        .map(|b| b.source().to_string())
        .unwrap_or_default();
    prev.push_str(cur);
    doc.record();
    doc.edit_block(active - 1, &prev);
    doc.remove_block(active);
    state.note_block_removed(active);
    state.active = active - 1;
    state.focus_req = Some(state.active);
    state.last_cursor = prev_buf_len + cur.chars().count();
    state.sel = None;
}

/// 引用块的编辑缓冲：去掉行首连续 `>` 与紧随的空格，保留行内 Markdown 标记，
/// 这样编辑时看不到源码标记、写回时又不会丢掉加粗/链接等格式。
pub(super) fn quote_editable_text(src: &str) -> String {
    src.trim_end()
        .trim_start_matches('>')
        .trim_start_matches(' ')
        .to_string()
}

/// 内容提示块在源码里的引用层级（首行行首连续 `>` 的个数）。
fn callout_level(src: &str) -> usize {
    src.lines()
        .next()
        .map(|l| l.chars().take_while(|c| *c == '>').count())
        .unwrap_or(1)
        .max(1)
}

/// 内容提示的编辑缓冲：只保留 `> [!KIND]` 之后的正文行，逐行去掉 `>` 前缀。
/// 不 trim 末尾空行——末尾的 `\n` 代表用户刚回车出来的新行。
pub(super) fn callout_editable_text(src: &str) -> String {
    let mut lines = src.lines();
    let Some(first) = lines.next() else {
        return String::new();
    };
    let level = first.chars().take_while(|c| *c == '>').count().max(1);
    let strip_prefix = |line: &str| -> String {
        let mut s = line;
        for _ in 0..level {
            s = s.strip_prefix('>').unwrap_or(s);
        }
        s.strip_prefix(' ').unwrap_or(s).to_string()
    };
    let mut out: Vec<String> = Vec::new();
    // 标记行：`> [!NOTE]` 后面若同时写了正文（旧写法），把它作为正文首行。
    let first_body = strip_prefix(first);
    let trimmed = first_body.trim_start();
    if let Some(end) = trimmed
        .strip_prefix("[!")
        .and_then(|r| r.find(']'))
        .map(|i| i + 3)
    {
        let rest = trimmed[end..].trim();
        if !rest.is_empty() {
            out.push(rest.to_string());
        }
    } else if !trimmed.is_empty() {
        out.push(trimmed.to_string());
    }
    out.extend(lines.map(strip_prefix));
    out.join("\n")
}

/// 提示框编辑缓冲首行是否自带 `**标题**`（与渲染态 split_callout_content 同口径）。
pub(super) fn callout_has_custom_title(text: &str) -> bool {
    let first = text.split('\n').next().unwrap_or("");
    let t = first.trim();
    t.starts_with("**") && t[2..].contains("**")
}

/// 块的可编辑文本：引用只隐藏 `>`、标题/列表等只保留文字，其余块就是 Markdown 源码。
///
/// 标题和列表走 `inline_cell_source` 而不是 `plain()`：后者把 `Inline::Break` 摊成
/// 空格，换行按钮插进标题/列表的 `<br>` 会在下一帧编辑缓冲里悄悄变成空格，
/// 再点一次按钮就丢在错误的位置。保留标签与段落的「编辑态露出标签」口径一致。
pub(super) fn block_editable_text(b: &Block) -> String {
    match b {
        Block::Heading { content, .. } => crate::ast::inline_cell_source(content),
        Block::List { items, .. } => items
            .iter()
            .map(|item| crate::ast::inline_cell_source(&item.content))
            .collect::<Vec<_>>()
            .join("\n"),
        // 与代码块只编辑代码正文一致：Front Matter 只编辑 `---` 之间的 yaml，
        // 围栏不进缓冲，回车才能像代码块一样在正文里换行。
        Block::FrontMatter { yaml, .. } => yaml.clone(),
        _ => match EditKind::of(b) {
            EditKind::Source => b.source().to_string(),
            EditKind::Quote { .. } => quote_editable_text(b.source()),
            EditKind::Callout { .. } => callout_editable_text(b.source()),
            _ => b.plain(),
        },
    }
}

/// 块的「可编辑文本」：标题只含文字、代码块只含代码，其余块就是 Markdown 源码。
/// 查找/替换都基于这份文本，替换后再用 rebuild_source 还原成源码写回。
pub fn block_buffer(b: &Block) -> String {
    block_editable_text(b)
}

/// 把改过的可编辑文本还原成块的 Markdown 源码（标题补 #、代码块补围栏）。
pub fn rebuild_source(b: &Block, text: &str) -> String {
    EditKind::of(b).rebuild(text)
}

/// 活动块当前真正编辑的缓冲区文本。代码组取当前标签的代码；
/// 其余块与 `block_buffer` 一致（但引用/内容提示等仍按源码裁剪）。
pub fn active_block_buffer(b: &Block, state: &EditorState, idx: usize) -> String {
    match b {
        Block::CodeGroup { items, .. } => {
            let tab = state.group_tab(idx).min(items.len().saturating_sub(1));
            items.get(tab).map(|i| i.code.clone()).unwrap_or_default()
        }
        _ => block_editable_text(b),
    }
}

/// 按活动块当前编辑形态（含代码组当前标签）把编辑文本写回块源码。
pub fn active_block_rebuild(b: &Block, state: &EditorState, idx: usize, text: &str) -> String {
    match b {
        Block::CodeGroup { items, quote, .. } => EditKind::CodeGroup {
            items: items.clone(),
            tab: state.group_tab(idx).min(items.len().saturating_sub(1)),
            quote: *quote,
        }
        .rebuild(text),
        _ => EditKind::of(b).rebuild(text),
    }
}
