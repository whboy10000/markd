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
    if is_list_prefix && let Some(level) = quote_level_of(b) {
        return format!("{} {}{}", ">".repeat(level), prefix, cleaned);
    }
    if prefix.starts_with('>') {
        let level = prefix.chars().take_while(|c| *c == '>').count().max(1);
        if let Block::CodeGroup { items, quote, .. } = b {
            return crate::ast::code_group_source_quoted(items, (*quote).max(level));
        }
        if let Block::ListItem { item, .. } = b {
            if item.quote > 0 {
                // 混选里已经是引用列表项：保持原样，不能把列表标记剥掉。
                return b.source().to_string();
            }
        }
        if matches!(
            b,
            Block::Code { .. } | Block::Diagram { .. } | Block::ListItem { .. }
        ) {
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
        Block::ListItem { item, .. } if item.quote > 0 => Some(item.quote),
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
        | Block::ListItem { .. }
        | Block::Footnote { .. } => strip_block_prefix(b.source()),
        // 代码块擦成段落时保留代码文字，但不再带围栏
        Block::Code { code, .. } => code.trim_end().to_string(),
        _ => return false,
    };
    let plain = strip_inline_markers(&raw);
    doc.record();
    doc.edit_block(idx, plain.trim());
    true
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
