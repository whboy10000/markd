//! 块级格式命令：模板插入、前缀转换（标题/列表/引用）、代码块、清除格式。

use super::*;

/// 在活动块后插入一个模板块。
pub fn insert_template(doc: &mut Document, state: &mut EditorState, template: &str) {
    doc.record();
    let idx = state.active;
    doc.insert_block_after(idx, template);
    state.active = idx + 1;
    state.focus_req = Some(state.active);
    state.scroll_req = Some(state.active);
    state.scroll_top = false;
    state.last_cursor = template.chars().count();
}

/// 插入 YAML Front Matter：**不管光标在哪，永远放在文档第一行**。
///
/// Front Matter 只有出现在文件最开头才会被解析成元数据（`ast::parse` 的入口判定）。
/// 以前它和其它模板一样走 `insert_template`，插在活动块后面：光标停在正文中间时
/// 点按钮，出来的是「两行 `---` 夹一行 yaml」的普通文本、甚至被当成两条分隔线，
/// 用户看到的就是「点了按钮没反应」。
///
/// 已经有时只把光标送进那一块，不重复插入：第二段 `---…---` 不再是元数据，
/// 只会污染正文。
pub fn insert_front_matter(doc: &mut Document, state: &mut EditorState) {
    const TEMPLATE: &str = "---\ntitle: 未命名\n---";
    let existing = doc
        .blocks
        .iter()
        .position(|b| matches!(b, Block::FrontMatter { .. }));
    let idx = match existing {
        Some(i) => i,
        None => {
            doc.record();
            doc.insert_block_before(0, TEMPLATE);
            0
        }
    };
    // 光标落到 yaml 末尾（缓冲区是围栏内的正文，不含 `---`），可以直接改标题。
    let cursor = block_buffer(&doc.blocks[idx]).chars().count();
    state.active = idx;
    state.focus_req = Some(idx);
    state.scroll_req = Some(idx);
    // Front Matter 永远在文档最上面：用它对齐视口顶部，省得用户自己往上翻。
    state.scroll_top = true;
    state.last_cursor = cursor;
    state.caret_req = Some((idx, cursor));
    state.sel = None;
    state.last_sel = None;
    state.cross_sel = None;
}

/// 插入一段「立刻以渲染态显示」的块（图片、视频）：新块本身不留在编辑态
/// （否则预览里显示的是 `![](...)` 或围栏源码），而是在它后面补一个空段落
/// 并把光标移过去。
pub fn insert_rendered_block(doc: &mut Document, state: &mut EditorState, markdown: &str) {
    doc.record();
    let idx = state.active;
    let n = crate::ast::parse(markdown).len().max(1);
    doc.insert_block_after(idx, markdown);
    doc.insert_block_after(idx + n, "");
    // 同步已有「完整高度空段落」集合的下标：这次在 idx+1 之后一共插了 n+1 块。
    for _ in 0..=n {
        state.note_block_inserted(idx + 1);
    }
    state.active = idx + n + 1;
    // 新补的空段落就是马上要落字的编辑位：按完整段落高度预留，避免第一次输入时
    // 块高从紧凑空行跳成整行，把下方原有内容整片顶下去。
    state.enter_blanks.insert(state.active);
    state.focus_req = Some(state.active);
    state.scroll_req = Some(state.active);
    state.scroll_top = false;
    state.last_cursor = 0;
    state.sel = None;
    state.last_sel = None;
}

/// 给活动块设置/替换行首前缀（标题、引用、列表等）。
pub fn apply_prefix(doc: &mut Document, state: &mut EditorState, prefix: &str) {
    // 引用按钮是开关：目标块已经是引用时再点一次，去掉 `>` 还原成普通段落。
    if prefix == "> " && unquote_blocks(doc, state) {
        return;
    }
    // 鼠标拖选（可跨块）：把选区覆盖的每一段都转成同一种块级格式，
    // 而不是只改「上一个活动块」——否则选好文字再点列表按钮会看起来没反应。
    if let Some(sel) = state.cross_sel.take() {
        let (s, _, e, _) = cross_sel_range(sel);
        let n = doc.blocks.len();
        if s >= n || e >= n {
            return;
        }
        let ordered = ordered_prefix(prefix);
        let ordered_tail = ordered.as_ref().map(|(_, tail)| tail.clone());
        let mut num = ordered.map(|(n, _)| n);
        let mut first_edited: Option<usize> = None;
        let mut edits: Vec<(usize, String)> = Vec::new();
        for i in s..=e {
            let Some(b) = doc.blocks.get(i) else { continue };
            let cleaned = strip_block_prefix(b.source());
            // 选区里的空行保持原样，避免生成一串空列表项。
            if cleaned.trim().is_empty() {
                continue;
            }
            let p = match (&ordered_tail, &mut num) {
                (Some(tail), Some(k)) => {
                    let out = format!("{k}{tail} ");
                    *k += 1;
                    out
                }
                _ => prefix.to_string(),
            };
            if first_edited.is_none() {
                first_edited = Some(i);
            }
            edits.push((i, prefix_block(b, &p, &cleaned)));
        }
        if edits.is_empty() {
            return;
        }
        doc.record();
        for (i, src) in edits {
            doc.edit_block(i, &src);
        }
        // 转换后把光标放到第一段末尾，后续输入/回车延续该列表。
        let first = first_edited.unwrap_or(s);
        let cursor = doc
            .blocks
            .get(first)
            .map(|b| block_buffer(b).chars().count())
            .unwrap_or(0);
        state.active = first;
        state.focus_req = Some(first);
        state.caret_req = Some((first, cursor));
        state.last_cursor = cursor;
        state.sel = None;
        state.last_sel = None;
        return;
    }

    let idx = state.active;
    let Some(b) = doc.blocks.get(idx) else {
        return;
    };
    let cleaned = strip_block_prefix(b.source());
    let src_out = prefix_block(b, prefix, &cleaned);
    doc.record();
    doc.edit_block(idx, &src_out);
    // 点工具条会让编辑框失焦；改完把焦点和光标还回去，用户可以继续输入。
    let cursor = doc
        .blocks
        .get(idx)
        .map(|b| block_buffer(b).chars().count())
        .unwrap_or(0);
    state.focus_req = Some(idx);
    state.caret_req = Some((idx, cursor));
    state.sel = None;
    state.last_sel = None;
    state.last_cursor = cursor;
}

/// 给一块加上行首前缀。代码块 / 图表块用引用按钮时，围栏和正文每一行都要
/// 补 `>`：只给第一行加前缀会被解析成「空代码块 + 正文段落」，代码被拆散。
fn prefix_block(b: &Block, prefix: &str, cleaned: &str) -> String {
    // 列表前缀作用在引用内的块（引用行 / 引用里的列表项）时保留原有的引用层级：
    // `> 文字` → `> - 文字`，列表项之间互相切换也仍在引用里。
    let is_list_prefix = prefix.starts_with("- ") || ordered_prefix(prefix).is_some();
    if let Block::List { .. } = b {
        if prefix.starts_with('>') {
            // 给整个列表加引用：每一行都要补 `>`，否则只有首项进引用。
            let level = prefix.chars().take_while(|c| *c == '>').count().max(1);
            let p = ">".repeat(level);
            return b
                .source()
                .split('\n')
                .map(|line| format!("{p} {line}"))
                .collect::<Vec<_>>()
                .join("\n");
        }
        if is_list_prefix {
            // 已经是列表：换列表类型 / 样式时逐项重建标记，保留每一项的引用层级、
            // 缩进与正文；有序列表按起始序号逐项递增，不做「只换第一行」。
            if let Block::List { items, .. } = b {
                let ordered = ordered_prefix(prefix);
                let mut num = ordered.as_ref().map(|(n, _)| *n);
                let tail = ordered.as_ref().map(|(_, t)| t.clone());
                return items
                    .iter()
                    .map(|item| {
                        let meta = match (&tail, &mut num) {
                            (Some(tail), Some(n)) => {
                                let marker = format!("{n}{tail}");
                                *n += 1;
                                marker
                            }
                            _ => prefix.trim_end().to_string(),
                        };
                        let old_prefix = format!(
                            "{}{}{} ",
                            if item.quote > 0 {
                                format!("{} ", ">".repeat(item.quote))
                            } else {
                                String::new()
                            },
                            " ".repeat(item.indent),
                            item.marker
                        );
                        let body = item
                            .line
                            .strip_prefix(&old_prefix)
                            .map(str::to_string)
                            .unwrap_or_else(|| strip_block_prefix(&item.line));
                        let mut line = " ".repeat(item.indent);
                        line.push_str(&meta);
                        line.push(' ');
                        line.push_str(&body);
                        if item.quote > 0 {
                            format!("{} {}", ">".repeat(item.quote), line)
                        } else {
                            line
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
            }
        }
        if prefix.trim().is_empty() {
            // 列表样式选「无」：每一项剥掉块级标记，还原成独立段落。
            if let Block::List { items, .. } = b {
                return items
                    .iter()
                    .map(|item| {
                        let old_prefix = format!(
                            "{}{}{} ",
                            if item.quote > 0 {
                                format!("{} ", ">".repeat(item.quote))
                            } else {
                                String::new()
                            },
                            " ".repeat(item.indent),
                            item.marker
                        );
                        item.line
                            .strip_prefix(&old_prefix)
                            .map(str::to_string)
                            .unwrap_or_else(|| strip_block_prefix(&item.line))
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n");
            }
        }
    }
    if is_list_prefix && let Some(level) = quote_level_of(b) {
        return format!("{} {}{}", ">".repeat(level), prefix, cleaned);
    }
    if prefix.starts_with('>') {
        let level = prefix.chars().take_while(|c| *c == '>').count().max(1);
        if let Block::CodeGroup { items, quote, .. } = b {
            return crate::ast::code_group_source_quoted(items, (*quote).max(level));
        }
        if matches!(b, Block::Code { .. } | Block::Diagram { .. }) {
            let p = ">".repeat(level);
            return b
                .source()
                .split('\n')
                .map(|line| {
                    if line.is_empty() {
                        p.clone()
                    } else {
                        format!("{p} {line}")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
    }
    format!("{prefix}{cleaned}")
}

/// 插入代码块。活动块是引用时，围栏连同 `>` 前缀一起插到引用内部，
/// 代码块继续显示引用竖线，而不是把引用拆成两段。
pub fn insert_code_block(doc: &mut Document, state: &mut EditorState) {
    let level = doc
        .blocks
        .get(state.active)
        .and_then(quote_level_of)
        .unwrap_or(0);
    if level == 0 {
        insert_template(doc, state, "```\n\n```");
        // 代码块的可编辑缓冲只有正文（不含围栏），光标应落在正文开头，
        // 而不是模板源码的长度（否则光标会被钳到缓冲外）。
        state.last_cursor = 0;
        state.caret_req = Some((state.active, 0));
        state.sel = None;
        state.last_sel = None;
        return;
    }
    let p = ">".repeat(level);
    let tpl = format!("{p} ```\n{p} \n{p} ```");
    doc.record();
    let idx = state.active;
    doc.insert_block_after(idx, &tpl);
    state.active = idx + 1;
    state.focus_req = Some(state.active);
    state.caret_req = Some((state.active, 0));
    state.scroll_req = Some(state.active);
    state.scroll_top = false;
    state.last_cursor = 0;
    state.sel = None;
    state.last_sel = None;
}

/// 插入代码组：同一个代码区用 Tab 切换多种语言，默认给出 Java / Python。
pub fn insert_code_group(doc: &mut Document, state: &mut EditorState) {
    let items = vec![
        crate::ast::CodeGroupItem {
            lang: "java".to_string(),
            code: String::new(),
        },
        crate::ast::CodeGroupItem {
            lang: "python".to_string(),
            code: String::new(),
        },
    ];
    // 光标在引用里时，代码组连同每一行的 `>` 前缀一起插到引用内部。
    let level = doc
        .blocks
        .get(state.active)
        .and_then(quote_level_of)
        .unwrap_or(0);
    let src = crate::ast::code_group_source_quoted(&items, level);
    insert_template(doc, state, &src);
    // 编辑缓冲是「当前标签的代码」（不含围栏），光标应落在空代码开头。
    state.code_group_tab.insert(state.active, 0);
    state.last_cursor = 0;
    state.caret_req = Some((state.active, 0));
    state.sel = None;
    state.last_sel = None;
}

/// 引用按钮的「再点一次取消」：目标块（跨块选区覆盖的块，或当前活动块）
/// 全部是引用时，去掉行首所有 `>` 还原成普通段落，返回 true。
pub(super) fn unquote_blocks(doc: &mut Document, state: &mut EditorState) -> bool {
    let targets: Vec<usize> = match state.cross_sel {
        Some(sel) => {
            let (s, _, e, _) = cross_sel_range(sel);
            (s..=e).collect()
        }
        None => vec![state.active],
    };
    // 选区里的空行（块间空档）不参与判断，也不改。
    let targets: Vec<usize> = targets
        .into_iter()
        .filter(|&i| {
            doc.blocks
                .get(i)
                .is_some_and(|b| !b.source().trim().is_empty())
        })
        .collect();
    if targets.is_empty()
        || !targets.iter().all(|&i| {
            doc.blocks
                .get(i)
                .is_some_and(|b| quote_level_of(b).is_some())
        })
    {
        return false;
    }
    doc.record();
    for &i in &targets {
        let level = doc.blocks.get(i).and_then(quote_level_of).unwrap_or(1);
        let src = strip_quote_lines(doc.blocks[i].source(), level);
        doc.edit_block(i, &src);
    }
    let first = targets[0];
    state.cross_sel = None;
    state.active = first;
    let cursor = doc
        .blocks
        .get(first)
        .map(|b| block_buffer(b).chars().count())
        .unwrap_or(0);
    state.focus_req = Some(first);
    state.caret_req = Some((first, cursor));
    state.last_cursor = cursor;
    state.sel = None;
    state.last_sel = None;
    true
}

/// 去掉每一行开头的 `>` 前缀与紧随的一个空格（正文自身的缩进要保留）。
pub(super) fn strip_quote_lines(src: &str, level: usize) -> String {
    src.split('\n')
        .map(|line| {
            let mut s = line;
            for _ in 0..level.max(1) {
                s = s.strip_prefix('>').unwrap_or(s);
            }
            s.strip_prefix(' ').unwrap_or(s).to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 块是否带引用竖线：引用段落，或写在引用里的代码块（`> ```…`）。
pub(super) fn quote_level_of(b: &Block) -> Option<usize> {
    match b {
        Block::Quote { level, .. } => Some(*level),
        Block::Code { quote, .. } | Block::CodeGroup { quote, .. } if *quote > 0 => Some(*quote),
        Block::List { items, .. } if items.first().is_some_and(|i| i.quote > 0) => {
            Some(items[0].quote)
        }
        _ => None,
    }
}

/// 去掉块级标记：#、>、-、*、+、有序列表（1. / 1)）、[ ] 任务标记、前导空格。
///
/// 关键：有序列表必须是「数字 + `.`/`)` + 空格」才算标记。正文里的章节号
/// （如「1.2 核心架构」的 1.2）点号后面是数字而非空格，必须原样保留，
/// 否则加标题会把编号剥掉。
pub(super) fn strip_block_prefix(src: &str) -> String {
    let mut s = src;
    // 循环剥离叠加的标记（如 "# > - 1. "）
    loop {
        let before = s;
        s = s.trim_start_matches(' ');
        // 标题 / 引用标记，可连续叠加
        while let Some(rest) = s.strip_prefix('#').or_else(|| s.strip_prefix('>')) {
            s = rest.trim_start_matches(' ');
        }
        // 无序列表标记：- / * / + 后跟空格；或带样式 ID 的 `-:square `。
        if let Some(rest) = s
            .strip_prefix("- ")
            .or_else(|| s.strip_prefix("* "))
            .or_else(|| s.strip_prefix("+ "))
        {
            s = rest;
        } else if matches!(s.as_bytes().first(), Some(b'-' | b'*' | b'+'))
            && s.as_bytes().get(1) == Some(&b':')
        {
            if let Some(len) = crate::ast::list_style_suffix_len(&s[1..]) {
                let end = 1 + len;
                if end == s.len() {
                    s = "";
                } else if s.as_bytes().get(end) == Some(&b' ') {
                    s = &s[end + 1..];
                }
            }
        }
        // 有序列表标记：数字 + '.' 或 ')' + 可选 `:style` + 空格
        let bytes = s.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i > 0 && i < bytes.len() && (bytes[i] == b'.' || bytes[i] == b')') {
            let mut end = i + 1;
            let mut ok = true;
            if bytes.get(end) == Some(&b':') {
                if let Some(len) = crate::ast::list_style_suffix_len(&s[end..]) {
                    end += len;
                } else {
                    ok = false;
                }
            }
            if ok && (end == bytes.len() || bytes[end] == b' ') {
                s = if end == bytes.len() {
                    ""
                } else {
                    &s[end + 1..]
                };
            }
        }
        // 任务列表标记：`[ ] ` / `[x] `，或带样式 ID 的 `[ ]:star `。
        if matches!(s.as_bytes().first(), Some(b'['))
            && s.len() >= 3
            && s.as_bytes()[2] == b']'
            && matches!(s.as_bytes()[1], b' ' | b'x' | b'X')
        {
            let after = &s[3..];
            if after.is_empty() {
                s = "";
            } else if after.as_bytes()[0] == b' ' {
                s = &after[1..];
            } else if after.as_bytes()[0] == b':' {
                if let Some(len) = crate::ast::list_style_suffix_len(after) {
                    let end = 3 + len;
                    if end == s.len() {
                        s = "";
                    } else if s.as_bytes().get(end) == Some(&b' ') {
                        s = &s[end + 1..];
                    }
                }
            }
        }
        if s == before {
            break;
        }
    }
    s.to_string()
}

/// 去掉 `<u>` / `<u style="text-decoration-color:…">` 开标签，`<ul>` 之类不动。
fn strip_u_open_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    while let Some(p) = s[i..].find("<u") {
        let abs = i + p;
        out.push_str(&s[i..abs]);
        let rest = &s[abs..];
        let ok_next = matches!(rest.as_bytes().get(2), Some(b' ' | b'\t' | b'>'));
        if ok_next
            && let Some(gt) = rest.find('>')
            && gt <= 96
        {
            let tag = &rest[..=gt];
            if crate::ast::underline_open_tag(tag).is_some() {
                i = abs + gt + 1;
                continue;
            }
        }
        out.push('<');
        i = abs + 1;
    }
    out.push_str(&s[i..]);
    out
}

/// 去掉行内强调标记：反引号全部去掉，成对的星号/下划线/波浪号去掉。
/// 单个 * 和 _ 保留，免得把 snake_case、2*3 这种正常文字也擦掉。
pub(super) fn strip_inline_markers(s: &str) -> String {
    let s = strip_u_open_tags(&s.replace("</u>", ""))
        .replace("<u>", "")
        .replace("<strong>", "")
        .replace("</strong>", "")
        .replace("<em>", "")
        .replace("</em>", "");
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{60}' => {}
            '*' | '_' | '~' if chars.peek() == Some(&c) => {
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

/// 擦除格式（WPS 橡皮擦那种用法）：把光标所在块变回普通段落，
/// 同时去掉行内强调标记。表格 / 公式 / 图表 / 分隔线 / 空白这些结构块不动，
/// 返回 false 由调用方提示。
pub fn clear_format(doc: &mut Document, state: &mut EditorState) -> bool {
    let idx = state.active;
    let Some(b) = doc.blocks.get(idx) else {
        return false;
    };
    let raw = match b {
        Block::Heading { .. }
        | Block::Paragraph { .. }
        | Block::Quote { .. }
        | Block::Footnote { .. } => strip_block_prefix(b.source()),
        Block::List { items, .. } => items
            .iter()
            .map(|item| crate::ast::inline_cell_source(&item.content))
            .collect::<Vec<_>>()
            .join("\n"),
        // 代码块擦成段落时保留代码文字，但不再带围栏
        Block::Code { code, .. } => code.trim_end().to_string(),
        _ => return false,
    };
    let plain = strip_inline_markers(&raw);
    doc.record();
    doc.edit_block(idx, plain.trim());
    true
}

/// 格式浮条「清除格式」作用于当前选区后的结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearSelectionOutcome {
    /// 已把选区内的受支持格式清除。
    Cleared,
    /// 选区里没有任何可清除的受支持格式，文档保持原样。
    Nothing,
    /// 选区碰到了暂不支持清除的格式，文档必须保持原样。
    Unsupported,
}

/// 选区「清除格式」：把选区内的加粗、斜体、下划线、删除线、高亮、字体颜色、
/// 行内代码、行内公式，以及所触及块的标题 / 列表 / 引用块级格式一并清成普通文字
/// 与普通段落。
///
/// 选区只要碰到任何其他格式（上标/下标、链接、脚注、图片、批注或自定义 span、
/// 代码块/表格/内容提示等未列出的块），整次操作原子失效：不修改文档，返回
/// [`ClearSelectionOutcome::Unsupported`]，由界面给「暂不支持」轻提示。
pub fn clear_format_selection(
    doc: &mut Document,
    state: &mut EditorState,
) -> ClearSelectionOutcome {
    let targets = match collect_clear_targets(doc, state) {
        Ok(t) => t,
        Err(()) => return ClearSelectionOutcome::Unsupported,
    };
    if targets.is_empty() {
        return ClearSelectionOutcome::Nothing;
    }
    // 先全部预检并算出新源码，确认没有任何「暂不支持」后再统一写回，
    // 保证报不支持时整篇一个字都不动。
    let mut edits: Vec<(usize, String)> = Vec::new();
    for (idx, lo, hi) in targets {
        let Some(block) = doc.blocks.get(idx) else {
            continue;
        };
        match clear_block_selection(block, lo, hi) {
            Ok(Some(new_src)) if new_src != block.source() => edits.push((idx, new_src)),
            Ok(_) => {}
            Err(()) => return ClearSelectionOutcome::Unsupported,
        }
    }
    if edits.is_empty() {
        return ClearSelectionOutcome::Nothing;
    }
    edits.sort_by_key(|(idx, _)| *idx);
    let first_idx = edits[0].0;
    doc.record();
    // 倒序写回：后面的块改成多块（列表项拆成普通段落）时，不会让前面的下标失效。
    for (idx, src) in edits.iter().rev() {
        doc.edit_block(*idx, src);
    }
    state.cross_sel = None;
    state.sel = None;
    state.last_sel = None;
    state.press_hit = None;
    let active = first_idx.min(doc.blocks.len().saturating_sub(1));
    state.active = active;
    let cursor = doc
        .blocks
        .get(active)
        .map(|b| block_buffer(b).chars().count())
        .unwrap_or(0);
    state.focus_req = Some(active);
    state.last_cursor = cursor;
    state.caret_req = Some((active, cursor));
    state.scroll_req = Some(active);
    ClearSelectionOutcome::Cleared
}

/// 收集本次清除格式要改写的块与 plain 字符区间。
/// 返回 `Err(())` 表示当前选区落在明确不支持的块结构里（表格/代码块等）。
fn collect_clear_targets(
    doc: &Document,
    state: &EditorState,
) -> Result<Vec<(usize, usize, usize)>, ()> {
    if let Some((ab, ac, hb, hc)) = state.cross_sel {
        let (sb, sc, eb, ec) = if ab < hb || (ab == hb && ac <= hc) {
            (ab, ac, hb, hc)
        } else {
            (hb, hc, ab, ac)
        };
        if sb == eb && sc == ec {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for i in sb..=eb {
            let Some(block) = doc.blocks.get(i) else {
                break;
            };
            let len = block.plain().chars().count();
            let (lo, hi) = if sb == eb {
                (sc.min(len), ec.min(len))
            } else if i == sb {
                (sc.min(len), len)
            } else if i == eb {
                (0, ec.min(len))
            } else {
                (0, len)
            };
            if lo < hi {
                out.push((i, lo, hi));
            }
        }
        return Ok(out);
    }
    let (idx, a, z) = match state.sel {
        Some((a, z)) => (state.active, a, z),
        None => match state.last_sel.filter(|(b, _, _)| *b == state.active) {
            Some((b, a, z)) => (b, a, z),
            None => return Ok(Vec::new()),
        },
    };
    let (a, z) = (a.min(z), a.max(z));
    if a >= z {
        return Ok(Vec::new());
    }
    let Some(block) = doc.blocks.get(idx) else {
        return Ok(Vec::new());
    };
    let (lo, hi) = match block {
        Block::Paragraph { .. } | Block::Heading { .. } | Block::Quote { .. } => {
            let buf = block_buffer(block);
            map_buffer_chars_to_plain(&buf, a, z)
        }
        Block::List { items, .. } => map_list_buffer_chars_to_plain(items, a, z),
        Block::Blank { .. } => return Ok(Vec::new()),
        _ => return Err(()),
    };
    if lo < hi {
        Ok(vec![(idx, lo, hi)])
    } else {
        Ok(Vec::new())
    }
}

/// 把编辑缓冲（源码或剥掉标题/列表前缀后的行内源码）上的字符区间换算成
/// 该块所见文本（plain）上的字符区间。
fn map_buffer_chars_to_plain(text: &str, a: usize, z: usize) -> (usize, usize) {
    let (_plain, offsets) = crate::ast::plain_inline_offsets(text);
    if offsets.is_empty() {
        return (0, 0);
    }
    let char_starts: Vec<usize> = text.char_indices().map(|(b, _)| b).collect();
    let mut lo = None;
    let mut hi = 0usize;
    for (k, &off) in offsets.iter().enumerate() {
        let ci = match char_starts.binary_search(&off) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        if ci >= a && ci < z {
            if lo.is_none() {
                lo = Some(k);
            }
            hi = k + 1;
        }
    }
    match lo {
        Some(l) if l < hi => (l, hi),
        _ => (0, 0),
    }
}

/// 列表的编辑缓冲是各条目的 `inline_cell_source` 用 `\n` 拼起来的，而块 plain
/// 是各条目 plain 用 `\n` 拼接；按条目分别换算再拼回整块 plain 坐标。
fn map_list_buffer_chars_to_plain(
    items: &[crate::ast::ListItem],
    a: usize,
    z: usize,
) -> (usize, usize) {
    let mut buf_pos = 0usize;
    let mut plain_pos = 0usize;
    let mut lo: Option<usize> = None;
    let mut hi = 0usize;
    for (k, item) in items.iter().enumerate() {
        if k > 0 {
            buf_pos += 1;
            plain_pos += 1;
        }
        let buf = crate::ast::inline_cell_source(&item.content);
        let blen = buf.chars().count();
        let plen = crate::ast::inline_plain(&item.content).chars().count();
        if a < buf_pos + blen && z > buf_pos {
            let la = a.saturating_sub(buf_pos).min(blen);
            let lz = z.saturating_sub(buf_pos).min(blen);
            if la < lz {
                let (l, h) = map_buffer_chars_to_plain(&buf, la, lz);
                if l < h {
                    let pl = plain_pos + l;
                    let ph = plain_pos + h;
                    lo = Some(lo.map_or(pl, |x| x.min(pl)));
                    hi = hi.max(ph);
                }
            }
        }
        buf_pos += blen;
        plain_pos += plen;
    }
    match lo {
        Some(l) if l < hi => (l, hi),
        _ => (0, 0),
    }
}

fn clear_heading_body(src: &str) -> String {
    let t = src.trim_start();
    let mut n = 0usize;
    for ch in t.chars() {
        if ch == '#' {
            n += 1;
        } else {
            break;
        }
    }
    let rest = &t[n..];
    rest.strip_prefix(' ').unwrap_or(rest).to_string()
}

fn clear_quote_body(src: &str) -> String {
    src.trim_end()
        .trim_start_matches('>')
        .trim_start_matches(' ')
        .to_string()
}

fn clear_list_item_body(item: &crate::ast::ListItem) -> String {
    let mut line = item.line.as_str();
    for _ in 0..item.quote {
        line = line.strip_prefix('>').unwrap_or(line);
    }
    if item.quote > 0 {
        line = line.strip_prefix(' ').unwrap_or(line);
    }
    if line.len() >= item.indent {
        line = &line[item.indent..];
    }
    line = line.strip_prefix(item.marker.as_str()).unwrap_or(line);
    line.trim_start_matches(' ').to_string()
}

fn clear_block_selection(block: &Block, lo: usize, hi: usize) -> Result<Option<String>, ()> {
    match block {
        Block::Paragraph { source, .. } => {
            let body = source.as_str().to_string();
            let cleared = crate::ast::clear_inline_format_range(&body, lo, hi)?;
            Ok((cleared != body).then_some(cleared))
        }
        Block::Heading { source, .. } => {
            let body = clear_heading_body(source.as_str());
            let cleared = crate::ast::clear_inline_format_range(&body, lo, hi)?;
            Ok(Some(cleared))
        }
        Block::Quote { source, .. } => {
            let body = clear_quote_body(source.as_str());
            let cleared = crate::ast::clear_inline_format_range(&body, lo, hi)?;
            Ok(Some(cleared))
        }
        Block::List { items, .. } => {
            let mut runs: Vec<(bool, Vec<String>)> = Vec::new();
            let mut plain_pos = 0usize;
            let mut any_touched = false;
            for item in items {
                let plen = crate::ast::inline_plain(&item.content).chars().count();
                let ip0 = plain_pos;
                let ip1 = plain_pos + plen;
                plain_pos = ip1 + 1;
                let overlaps = lo < ip1 && ip0 < hi;
                if overlaps {
                    let l = lo.saturating_sub(ip0).min(plen);
                    let h = (hi - ip0).min(plen);
                    let body = clear_list_item_body(item);
                    let cleared = crate::ast::clear_inline_format_range(&body, l, h)?;
                    any_touched = true;
                    match runs.last_mut() {
                        Some((true, lines)) => lines.push(cleared),
                        _ => runs.push((true, vec![cleared])),
                    }
                } else {
                    match runs.last_mut() {
                        Some((false, lines)) => lines.push(item.line.clone()),
                        _ => runs.push((false, vec![item.line.clone()])),
                    }
                }
            }
            if !any_touched {
                return Ok(None);
            }
            // 普通段落与仍在列表里的条目必须用空行隔开，否则后半段会被 Markdown
            // 重新吸回列表；连续被清除的条目合成一段普通段落（行间保留软换行）。
            let mut parts = Vec::new();
            for (_, lines) in runs {
                parts.push(lines.join("\n"));
            }
            Ok(Some(parts.join("\n\n")))
        }
        Block::Blank { .. } => Ok(None),
        _ => Err(()),
    }
}

/// 把当前块还原成普通段落：apply_prefix 的空前缀就是「去掉所有块级标记」。
pub fn make_paragraph(doc: &mut Document, state: &mut EditorState) {
    apply_prefix(doc, state, "");
}

/// 当前可复制的选区文本：跨块选区优先，其次表格单元格选区，再次活动块里的文本选区。
pub fn copy_selection(doc: &Document, state: &EditorState) -> Option<String> {
    if let Some(text) = cross_sel_text(doc, state.cross_sel) {
        return Some(text);
    }
    if let Some(text) = table_sel_text(doc, state) {
        return Some(text);
    }
    selection_text(doc, state).map(|(_, _, _, text)| text)
}

/// 复制选区为 Markdown：跨块选区按块源码 / 行内源码拼出可重新解析的源码文本，
/// 表格单元格按 `| a | b |` 行，单块选区取可编辑文本（本身就带着行内标记）。
///
/// 剪贴板的「文本备选」用的就是它：粘贴走文本格式，只有源码才能把格式带回去
/// （`copy_rich` 的 HTML 备选只管外部富文本目标）。
pub fn copy_selection_markdown(doc: &Document, state: &EditorState) -> Option<String> {
    if let Some(sel) = state.cross_sel {
        let md = crate::export::cross_sel_markdown(&doc.blocks, sel);
        if !md.is_empty() {
            return Some(md);
        }
    }
    if let Some(text) = table_sel_markdown(doc, state) {
        return Some(text);
    }
    selection_text(doc, state).map(|(_, _, _, text)| text)
}

/// 剪切当前选区：跨块选区走原有逻辑，单块选区删掉选中字符后写回。
/// 表格单元格选区不剪切（删格子里的文字容易误伤结构），只返回复制文本。
pub fn cut_selection(doc: &mut Document, state: &mut EditorState) -> Option<String> {
    if state.cross_sel.is_some() {
        return cut_cross_sel(doc, state);
    }
    if state.table_sel.is_some() {
        return table_sel_text(doc, state);
    }
    let (idx, a, z, text) = selection_text(doc, state)?;
    let b = doc.blocks.get(idx)?;
    let chars: Vec<char> = block_buffer(b).chars().collect();
    let mut out: String = chars[..a].iter().collect();
    out.extend(&chars[z..]);
    let src = rebuild_source(b, &out);
    doc.record();
    doc.edit_block(idx, &src);
    state.active = idx;
    state.focus_req = Some(idx);
    state.last_cursor = a;
    state.caret_req = Some((idx, a));
    state.sel = None;
    state.last_sel = None;
    Some(text)
}

/// 把剪贴板文本粘贴到当前选区/光标处。返回是否发生了修改。
pub fn paste_text(doc: &mut Document, state: &mut EditorState, text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    // 直接调用 API 粘贴同样做 AI LaTeX 定界符转换（与编辑区事件链路保持一致）。
    let normalized: std::borrow::Cow<'_, str> = if crate::render::has_latex_delimiters(text) {
        std::borrow::Cow::Owned(crate::render::normalize_math_paste(text))
    } else {
        std::borrow::Cow::Borrowed(text)
    };
    let text: &str = normalized.as_ref();
    if state.cross_sel.is_some() {
        return apply_cross_sel_edit(doc, state, Some(text));
    }
    // 选中了表格单元格时不粘贴：活动块是整张表，粘贴会把整张表替换成文字。
    // 要改格子内容，先点一下那个格子。
    if state.table_sel.is_some() {
        return false;
    }
    let idx = state.active;
    let Some(b) = doc.blocks.get(idx) else {
        return false;
    };
    let chars: Vec<char> = block_buffer(b).chars().collect();
    let len = chars.len();
    let (a, z) = selection_text(doc, state)
        .map(|(_, a, z, _)| (a.min(len), z.min(len)))
        .unwrap_or_else(|| {
            let p = state.last_cursor.min(len);
            (p, p)
        });
    let mut out: String = chars[..a].iter().collect();
    out.push_str(text);
    out.extend(&chars[z..]);
    let src = rebuild_source(b, &out);
    doc.record();
    doc.edit_block(idx, &src);
    state.active = idx;
    state.focus_req = Some(idx);
    state.last_cursor = a + text.chars().count();
    state.caret_req = Some((idx, state.last_cursor));
    state.sel = None;
    state.last_sel = None;
    true
}

/// 接受当前显示中的幽灵补全：把补全文本写入活动块，只记一步撤销。
///
/// 仅当补全仍绑定在当前活动块 / 光标位置时生效；文档块数因多行补全而变化时，
/// 把活动块与光标移动到最后一个补全行，保证接下来继续输入落在正确位置。
pub fn accept_ghost_completion(doc: &mut Document, state: &mut EditorState) -> bool {
    let table_ghost = state.table_ghost_completion.take();
    let block_ghost = state.ghost_completion.take();
    if let Some(ghost) = table_ghost {
        if ghost.text.is_empty()
            || ghost.doc_rev != doc.rev
            || ghost.block != state.active
            || !matches!(doc.blocks.get(ghost.block), Some(Block::Table { .. }))
            || state.table_text_sel.is_some_and(|(b, r, c, a, z)| {
                (b, r, c) == (ghost.block, ghost.row, ghost.col) && a != z
            })
        {
            return false;
        }
        let Some((draft_idx, grid, aligns)) = state.table_draft.as_mut() else {
            return false;
        };
        if *draft_idx != ghost.block {
            return false;
        }
        let Some(cell) = grid
            .get_mut(ghost.row)
            .and_then(|row| row.get_mut(ghost.col))
        else {
            return false;
        };
        let chars: Vec<char> = cell.chars().collect();
        let p = ghost.cursor.min(chars.len());
        if p != chars.len() || state.table_cell != Some((ghost.block, ghost.row, ghost.col, p)) {
            return false;
        }
        let added: String = ghost
            .text
            .chars()
            .map(|ch| if ch == '\n' || ch == '\r' { ' ' } else { ch })
            .collect();
        let mut out: String = chars[..p].iter().collect();
        out.push_str(&added);
        out.extend(&chars[p..]);
        *cell = out;
        let next_cursor = p + added.chars().count();
        state.table_draft_dirty = true;
        state.table_cell = Some((ghost.block, ghost.row, ghost.col, next_cursor));
        state.table_text_sel = Some((ghost.block, ghost.row, ghost.col, next_cursor, next_cursor));
        state.table_focus = Some((ghost.row, ghost.col));
        state.table_focus_range = Some((next_cursor, next_cursor));
        state.table_focus_select_all = false;
        state.table_focus_caret = Some(next_cursor);
        state.table_caret_end = true;
        // 立即把草稿写回文档源码：与主编辑区接受补全一样同步提交，下一次 tick
        // 看到的基线就是新文档，不会因为下一帧才写回而误判成「文档又变化」。
        let new_src: Option<String> = doc.blocks.get(ghost.block).and_then(|b| match b {
            Block::Table { caption, .. } => {
                let weights = crate::ast::table_width_weights(b.source());
                Some(table_source_with_widths(
                    grid,
                    aligns,
                    caption,
                    weights.as_deref(),
                ))
            }
            _ => None,
        });
        if let Some(src) = new_src {
            doc.record();
            doc.edit_block(ghost.block, &src);
            state.table_draft_dirty = false;
        }
        return true;
    }
    let Some(ghost) = block_ghost else {
        return false;
    };
    if ghost.text.is_empty()
        || ghost.doc_rev != doc.rev
        || ghost.block != state.active
        || ghost.cursor != state.last_cursor
    {
        return false;
    }
    let idx = state.active;
    let Some(b) = doc.blocks.get(idx) else {
        return false;
    };
    let chars: Vec<char> = active_block_buffer(b, state, idx).chars().collect();
    let len = chars.len();
    let p = state.last_cursor.min(len);
    let mut out: String = chars[..p].iter().collect();
    out.push_str(&ghost.text);
    out.extend(&chars[p..]);
    let src = active_block_rebuild(b, state, idx, &out);
    let old_blocks = doc.blocks.len();
    doc.record();
    doc.edit_block(idx, &src);
    state.active = idx;
    state.focus_req = Some(idx);
    state.last_cursor = p + ghost.text.chars().count();
    state.caret_req = Some((idx, state.last_cursor));
    state.sel = None;
    state.last_sel = None;
    if doc.blocks.len() != old_blocks {
        let added = doc.blocks.len().saturating_sub(old_blocks);
        let lines = ghost.text.matches('\n').count();
        let advance = added.min(lines.max(1));
        state.active = (idx + advance).min(doc.blocks.len().saturating_sub(1));
        // 末尾块的编辑缓冲已经剥掉标题 / 列表等 Markdown 标记，光标应落在
        // 缓冲区末尾（而不是原始续写最后一行的源码长度，那会把光标顶到正文外）。
        state.last_cursor = doc
            .blocks
            .get(state.active)
            .map(|b| active_block_buffer(b, state, state.active).chars().count())
            .unwrap_or(0);
        state.focus_req = Some(state.active);
        state.caret_req = Some((state.active, state.last_cursor));
        state.scroll_req = Some(state.active);
        state.scroll_top = false;
    }
    true
}

/// 在上方 / 下方插入一个空段落，并把光标移过去。
pub fn insert_paragraph(doc: &mut Document, state: &mut EditorState, above: bool) {
    let idx = state.active;
    doc.record();
    let at = if above {
        doc.insert_block_before(idx, "");
        idx
    } else {
        doc.insert_block_after(idx, "");
        idx + 1
    };
    state.note_block_inserted(at);
    // 右键「在上方/下方插入段落」得到的空段落是给用户直接落字用的：
    // 必须从插入那一帧起就按完整段落高度 + 段落外边距排版，和落字后的
    // Paragraph 完全同高。否则先按普通分隔空行的紧凑 9px 占位，光标/行高亮
    // 贴着上下文字，一打字块高从 9px 跳到整行，下方标题/正文整片被顶下去。
    state.enter_blanks.insert(at);
    state.active = at;
    state.focus_req = Some(at);
    state.scroll_req = Some(at);
    state.scroll_top = false;
    state.last_cursor = 0;
    state.caret_req = Some((at, 0));
    state.sel = None;
    state.last_sel = None;
    state.cross_sel = None;
}

/// 切换列表块（连续多项同块）里第 `item_idx` 个任务项的勾选状态。
/// 直接改源码对应行里的 `[ ]` / `[x]`，缩进、样式后缀与正文原样保留。
pub fn toggle_list_item_task(doc: &mut Document, idx: usize, item_idx: usize) {
    let Some(b) = doc.blocks.get(idx) else {
        return;
    };
    let s = b.source().to_string();
    let lines: Vec<&str> = s.split('\n').collect();
    let Some(line) = lines.get(item_idx) else {
        return;
    };
    let is_done = line.contains("[x]") || line.contains("[X]");
    let new_line = if is_done {
        line.replace("[x]", "[ ]").replace("[X]", "[ ]")
    } else {
        line.replacen("[ ]", "[x]", 1)
    };
    if new_line == *line {
        return;
    }
    let mut new_lines = lines;
    new_lines[item_idx] = &new_line;
    let new = new_lines.join("\n");
    doc.record();
    doc.edit_block(idx, &new);
}

pub fn toggle_task(doc: &mut Document, idx: usize) {
    let Some(b) = doc.blocks.get(idx) else {
        return;
    };
    let s = b.source().to_string();
    let new = if s.contains("[ ]") {
        s.replacen("[ ]", "[x]", 1)
    } else {
        s.replacen("[x]", "[ ]", 1).replacen("[X]", "[ ]", 1)
    };
    if new != s {
        doc.record();
        doc.edit_block(idx, &new);
    }
}
