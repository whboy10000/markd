//! 行内样式包裹、链接插入与硬换行。

use super::*;

/// 换行按钮在非段落块里写进文档的硬换行标记（解析见 `ast::BREAK_TAGS`）。
/// 标题 / 引用 / 列表的块级前缀只在首行，裸换行会把续行甩出块外；表格单元格是
/// 单行语法，同样放不下裸换行——这些块只能写标签。
pub(super) const LINE_BREAK_TAG: &str = "<br>";

/// 普通段落里的裸换行就是 Markdown 硬换行：编辑态立刻断成两行，光标落在下一行
/// 行首可直接接着写；AST 仍把它解析成 `Inline::Break`，导出 HTML 是 `<br/>`。
const LINE_BREAK_NEWLINE: &str = "\n";

/// 用标记包裹内容（加粗 / 斜体 / 删除线 / 行内代码 / 链接共用）：
/// - 有选区（含工具条点击时记住的选区）→ 包裹选中的文字；
/// - 无选区且 `whole_block` → 整个块（光标所在行）加标记；
/// - 无选区且 !`whole_block` → 在光标处插入一对空标记（链接的用法）。
/// 选区或整块已经带着同样标记时再点一次 = 取消（WPS 式开关）。
/// 始终基于「可编辑文本」操作（标题不含 #、代码块不含围栏），再还原成源码写回，
/// 这样标记的字节偏移和屏幕上的字符位置才能对得上。
pub fn wrap(
    doc: &mut Document,
    state: &mut EditorState,
    open: &str,
    close: &str,
    whole_block: bool,
) {
    wrap_impl(doc, state, open, close, whole_block, None);
}

/// 恢复「自动」字体颜色：剥掉选区/整块外层的颜色 span，只留正文。
/// 复用换色实现（空开闭标签 + `color:` 替换模式），不会碰其它 span。
pub fn clear_color(doc: &mut Document, state: &mut EditorState) {
    wrap_impl(doc, state, "", "", true, Some("color:"));
}

/// 高亮背景色专用：换色时剥掉外层已有的 background span 再包新色，
/// 避免 `<span background><span background>…` 层层嵌套。写法与字体颜色一致，
/// 都是标准 `<span style="…">`，导出与渲染态共用同一套行内 Span 解析。
pub fn wrap_background(
    doc: &mut Document,
    state: &mut EditorState,
    open: &str,
    close: &str,
    whole_block: bool,
) {
    wrap_impl(doc, state, open, close, whole_block, Some("background:"));
}

/// 清除高亮背景：只剥掉带 `background:` 的 span，不影响字体颜色。
pub fn clear_background(doc: &mut Document, state: &mut EditorState) {
    wrap_impl(doc, state, "", "", true, Some("background:"));
}

/// 字体颜色专用：换色时剥掉外层已有的任意颜色 span 再包上新色，避免
/// `<span 紫><span 黄>文字</span></span>` 层层嵌套（嵌套后内层闭合标签
/// 又因选区映射被跳过、退格删不掉）。同色时仍按「取消」处理。
pub fn wrap_color(
    doc: &mut Document,
    state: &mut EditorState,
    open: &str,
    close: &str,
    whole_block: bool,
) {
    wrap_impl(doc, state, open, close, whole_block, Some("color:"));
}

/// 下划线专用：按设置里选定的颜色写出
/// `<u style="text-decoration-color:#rrggbb">…</u>`。同色/普通 `<u>` 再点一次
/// 取消；换色时替换外层已有的下划线标签，不在里面再套一层。
pub fn wrap_underline(doc: &mut Document, state: &mut EditorState, color: &str, whole_block: bool) {
    let open = crate::ast::underline_open_html(Some(color));
    wrap_impl(doc, state, &open, "</u>", whole_block, Some("<u"));
}

/// 批注专用：给同一段文字换标签/改内容时剥掉外层已有的批注 span 再包新的，
/// 避免 `<span data-note=旧><span data-note=新>…</span></span>` 层层嵌套。
/// 完全相同的标签 + 内容再点一次 = 取消批注。
pub fn wrap_annotation(
    doc: &mut Document,
    state: &mut EditorState,
    open: &str,
    close: &str,
    whole_block: bool,
) {
    wrap_impl(doc, state, open, close, whole_block, Some("data-note="));
}

/// `replace_marker` 为 `Some` 时进入「替换同类 span」模式：只认开标签里带这个
/// 属性片段的 span（颜色用 `color:`、批注用 `data-note=`），其它 span 不碰。
fn wrap_impl(
    doc: &mut Document,
    state: &mut EditorState,
    open: &str,
    close: &str,
    whole_block: bool,
    replace_marker: Option<&str>,
) {
    // 鼠标拖选的跨块选区优先：只包裹选中的文字，绝不动光标所在的活动块
    // （两者往往不是同一行）。
    if state.cross_sel.is_some() {
        wrap_cross_sel(doc, state, open, close);
        return;
    }
    let idx = state.active;
    let Some(b) = doc.blocks.get(idx) else {
        return;
    };
    // 表格单元格：活动表格草稿支持行内富文本，直接包裹格内选区（或整格），
    // 由下一帧表格编辑器把草稿写回源码。
    if matches!(b, Block::Table { .. }) {
        table_cell_wrap(state, open, close, whole_block, replace_marker);
        return;
    }
    // 代码块 / 公式 / 代码组没有行内标记语义（缓冲区下标与正文也不一致），
    // 直接忽略：光标停在代码块时点行内代码按钮，绝不能改坏围栏或把代码包进反引号。
    if !supports_inline_markup(b) {
        return;
    }
    let text = block_buffer(b);
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    if len == 0 && whole_block {
        return; // 空行没有可加粗的内容
    }

    let sel_opt = state.sel.or_else(|| {
        state
            .last_sel
            .filter(|(b, _, _)| *b == idx)
            .map(|(_, a, z)| (a, z))
    });
    let (a, z) = sel_opt.unwrap_or_else(|| {
        if whole_block {
            (0, len)
        } else {
            let p = state.last_cursor.min(len);
            (p, p)
        }
    });
    let a = a.min(len);
    let z = z.min(len);
    // 行内代码：选中文字自带反引号时自动升级为双反引号（首尾是反引号再加空格），
    // 否则单反引号会把内容截断、看起来像跟相邻代码块连在一起。
    let base_open = open;
    let base_close = close;
    let (open_owned, close_owned) = if open == "`" && close == "`" {
        let seg: String = chars[a..z].iter().collect();
        inline_code_markers(&seg)
    } else {
        (open.to_string(), close.to_string())
    };
    let open = open_owned.as_str();
    let close = close_owned.as_str();
    let open_c = open.chars().count();
    let close_c = close.chars().count();
    let open_chars: Vec<char> = open.chars().collect();
    let close_chars: Vec<char> = close.chars().collect();
    // 上标 / 下标：用户选中的通常只是可见文字，不含外层 `<sup>` / `<sub>` 标签。
    // 先把选区扩到完整标签范围，下面的 `already` 才能识别成取消而不是再套一层。
    let (a, z) = if matches!(open, "<sup>" | "<sub>")
        && a >= open_c
        && z + close_c <= len
        && chars[a - open_c..a].iter().collect::<String>() == open
        && chars[z..z + close_c].iter().collect::<String>() == close
    {
        (a - open_c, z + close_c)
    } else {
        (a, z)
    };
    // 点按钮前光标的缓冲区位置：整块加标记时它要跟着平移，视觉上才不动。
    let caret_before = state.last_cursor.min(len);

    // 选区里的标记判定（缓冲区坐标，标题/列表的可编辑文本已剥离行内标记）。
    let already = z >= a + open_c + close_c
        && chars[a..z].starts_with(&open_chars)
        && chars[a..z].ends_with(&close_chars);
    // 整块的判定不能只看缓冲区前后缀：标题 / 列表项的可编辑文本来自
    // inline_cell_source，** 已被剥掉，看前后缀永远判不出「已经加粗」。
    // 统一口径：把「去掉外层标记的文本」再包一层重建源码，若与当前源码相同
    // 就说明整块已带该标记，再点一次是取消。
    let whole_plain = strip_outer_pair(&text, base_open, base_close);
    let code_whole_inner =
        (base_open == "`" && base_close == "`" && sel_opt.is_none() && a == 0 && z == len)
            .then(|| inline_code_whole_inner(&text))
            .flatten();
    let whole_already = sel_opt.is_none()
        && a == 0
        && z == len
        && (code_whole_inner.is_some()
            || rebuild_source(b, &format!("{base_open}{whole_plain}{base_close}")) == b.source());

    let mut removing = (sel_opt.is_some() && already) || (sel_opt.is_none() && whole_already);

    // 恢复「自动」颜色时 open/close 都为空（不包新标签），但剥旧颜色 span 仍要
    // 认得 `</span>` 收尾；否则只会切掉开标签、留下孤立的闭合标签。
    let strip_close = if close.is_empty() && replace_marker.is_some() {
        "</span>"
    } else {
        close
    };

    // 换色/换批注专用：用户在实际编辑态里往往只拖选了「可见文字」，选区并不
    // 包含外层的 `<span …>` 标签。若直接按选区包裹，就会在旧 span 里再套一层
    // 新 span（用户报告的嵌套 bug）。所以先把选区扩展到最外层完整包住它的
    // 同类 span 正文，再统一替换。
    let open_prefix = if open.is_empty() {
        "<span".to_string()
    } else {
        tag_prefix(open)
    };
    let color_expand = if replace_marker.is_some() && sel_opt.is_some() {
        enclosing_color_span_range(&chars, a, z, strip_close, replace_marker, &open_prefix)
    } else {
        None
    };
    let (ea, ez) = color_expand.unwrap_or((a, z));

    // 不管取消还是替换，都先把外层所有嵌套的同类 span 剥干净。
    // 返回 (剥掉标签后的正文, 共剥掉的字符数, 最外层是否就是新标签)。
    // 同标签/同色 → 取消（只留正文）；不同 → 用新标签重包；都不会再嵌套。
    let color_replace = if replace_marker.is_some() && (sel_opt.is_some() || (a == 0 && z == len)) {
        let seg: String = chars[ea..ez].iter().collect();
        strip_outer_color_span(&seg, strip_close, open, replace_marker)
    } else {
        None
    };
    // 只选了可见文字时 `already` 判不出外层是否同标签；用剥标签时记下的
    // 「最外层是否就是新标签」补齐，保证相同内容再点一次仍是取消。
    if let Some((_, _, true)) = color_replace {
        removing = true;
    }

    let out = if let Some((inner, _removed, _same)) = &color_replace {
        if removing {
            // 同色取消：剥掉所有嵌套颜色 span，只留正文。
            if sel_opt.is_some() {
                let mut t: String = chars[..ea].iter().collect();
                t.push_str(inner);
                t.extend(&chars[ez..]);
                t
            } else {
                inner.clone()
            }
        } else if sel_opt.is_some() {
            // 异色换色：新标签 + 旧正文，替换掉所有旧颜色 span。
            let mut t: String = chars[..ea].iter().collect();
            t.push_str(open);
            t.push_str(inner);
            t.push_str(close);
            t.extend(&chars[ez..]);
            t
        } else {
            format!("{open}{inner}{close}")
        }
    } else if removing && sel_opt.is_none() {
        // 整块取消：标题/列表的缓冲区本来就是纯文本，段落/引用则剥掉外层标记；
        // 内层其它标记（链接、行内代码）都留在 whole_plain 里不丢。
        code_whole_inner.unwrap_or(whole_plain)
    } else if removing {
        let mut t: String = chars[..a].iter().collect();
        t.extend(&chars[a + open_c..z - close_c]);
        t.extend(&chars[z..]);
        t
    } else {
        let mut t: String = chars[..a].iter().collect();
        t.push_str(open);
        t.extend(&chars[a..z]);
        t.push_str(close);
        t.extend(&chars[z..]);
        t
    };
    // 标题等块的可编辑文本不含块级标记：还原成源码时由 rebuild_source 补回，
    // 否则加粗标题会把 # 一起丢掉。
    let src_out = rebuild_source(b, &out);
    // 重建后的源码和原来一样就别记录撤销、更别发 caret_req：无意义的焦点请求
    // 会让 egui 把视口滚回活动块（用户看到的就是「再点一次画面跳一下」）。
    if src_out == b.source() {
        return;
    }
    doc.record();
    doc.edit_block(idx, &src_out);
    // 选区已经用掉：清掉记录，并要求把光标收敛成单点（见 caret_req），
    // 不然文本框里存的旧选区会让刚加粗/斜体过的文字一直保持选中。
    state.sel = None;
    state.last_sel = None;
    // 有选区时把光标收到选区起点；整块（无选区）时保持光标的视觉位置——
    // 标记插在开头会让缓冲区下标整体平移 open_c，不补偿就会看到光标跳。
    // 换色时旧标签被新标签替换，光标同样落在选区/整块起点的标记之后。
    // 换色把选区扩展到了外层 span 时，光标也按扩展后的起点算，
    // 不然会落在刚剥掉/重包的标签中间。
    let caret_base = if color_replace.is_some() { ea } else { a };
    let caret = if sel_opt.is_some() {
        if removing {
            caret_base
        } else {
            caret_base + open_c
        }
    } else if removing {
        caret_before.saturating_sub(open_c)
    } else {
        caret_before + open_c
    };
    state.last_cursor = caret.min(out.chars().count());
    state.caret_req = Some((idx, state.last_cursor));
    // 颜色 / 高亮等 `<span>` 包裹后光标被程序放到开标签边界：先压住边界露出，
    // 否则下一帧立刻跳成部分源码模式，整段文字位移；用户主动点击/按键后再恢复。
    if open.starts_with("<span")
        || (open.is_empty() && replace_marker.is_some_and(|m| m == "color:" || m == "background:"))
    {
        state.suppress_span_reveal = true;
    }
}

/// 在当前光标所在的行首插入一个书签标记。书签在 Markdown 里写成
/// `<a id="markd-bookmark-N"></a>`，解析后是空的行内锚点（不占文字宽度），
/// 左侧留白的丝带由视图层按源码里的标记位置绘制。
///
/// 只处理文字块（段落 / 标题 / 引用 / 列表项 / 脚注）：代码、图表、表格等块
/// 没有可映射的「光标所在行」编辑缓冲。返回 true 表示文档已改动。
pub fn insert_bookmark(doc: &mut Document, state: &mut EditorState) -> Option<String> {
    let next_id = next_bookmark_number(doc);
    let id = format!("{}{}", crate::anchor::BOOKMARK_ID_PREFIX, next_id);
    let tag = format!("<a id=\"{id}\"></a>");
    let tag_len = tag.chars().count();

    // 空文档（还没有任何块）：新建一个只含书签标记的段落，光标落在标记后，
    // 用户接着打字就是这一行的正文。
    if doc.blocks.is_empty() {
        doc.record();
        doc.insert_block_after(usize::MAX, &tag);
        state.active = 0;
        state.sel = None;
        state.last_sel = None;
        state.last_cursor = tag_len;
        state.caret_req = Some((0, tag_len));
        state.focus_req = Some(0);
        return Some(id);
    }

    // active 偶尔会停在旧文档留下的越界下标（切标签/删块之后）：退回最后一个块，
    // 不要因为取不到块就静默无反应。
    let target = state.active.min(doc.blocks.len() - 1);
    let Some(b) = doc.blocks.get(target) else {
        return None;
    };
    // 代码块 / 代码组 / 公式 / 图表 / 表格 / 图片等非文字块没有可映射的行内光标：
    // 把书签单独放到它后面一段，仍然立即可见，绝不让按钮点了毫无动静。
    if !is_bookmark_text_block(b) {
        let at = (target + 1).min(doc.blocks.len());
        doc.record();
        doc.insert_block_after(target, &tag);
        state.active = at;
        state.sel = None;
        state.last_sel = None;
        state.last_cursor = tag_len;
        state.caret_req = Some((at, tag_len));
        state.focus_req = Some(at);
        return Some(id);
    }

    let text = block_buffer(b);
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut pos = state.last_cursor.min(len);
    // 光标若落在既有书签标签内部（隐藏槽位里按左右键可能发生），把新书签
    // 放到该标签之后，避免把 `<a ...>` 拆成两半。
    for span in crate::anchor::bookmark_tag_spans(&text) {
        if pos > span.char_start && pos < span.char_end {
            pos = span.char_end;
        }
    }
    let mut out = String::with_capacity(text.len() + tag.len());
    out.extend(&chars[..pos]);
    out.push_str(&tag);
    out.extend(&chars[pos..]);
    let src_out = rebuild_source(b, &out);
    if src_out == b.source() {
        return None;
    }
    doc.record();
    doc.edit_block(target, &src_out);
    state.active = target;
    state.sel = None;
    state.last_sel = None;
    // 标记插在光标处（所在的字前），光标后移一个槽位，视觉上仍停在原来的字前面。
    let caret = (pos + tag_len).min(out.chars().count());
    state.last_cursor = caret;
    state.caret_req = Some((target, caret));
    Some(id)
}

/// 书签要贴在某一行文字上：段落 / 标题 / 引用 / 列表 / 脚注 / 空行，以及正文可编辑的提示框。
fn is_bookmark_text_block(b: &Block) -> bool {
    match b {
        Block::Paragraph { .. }
        | Block::Heading { .. }
        | Block::Quote { .. }
        | Block::List { .. }
        | Block::Footnote { .. }
        | Block::Blank { .. } => true,
        Block::Div { tag, .. } => crate::ast::callout_kind(tag).is_some(),
        _ => false,
    }
}

/// 从文档里移除指定书签标签，返回它原来所在的块下标。
pub fn remove_bookmark(doc: &mut Document, id: &str) -> Option<usize> {
    for (bi, b) in doc.blocks.iter().enumerate() {
        let src = b.source().to_string();
        let spans = crate::anchor::bookmark_tag_spans(&src);
        let Some(span) = spans.iter().find(|s| s.id == id) else {
            continue;
        };
        let chars: Vec<char> = src.chars().collect();
        let mut out = String::with_capacity(src.len());
        out.extend(&chars[..span.char_start.min(chars.len())]);
        out.extend(&chars[span.char_end.min(chars.len())..]);
        doc.record();
        doc.edit_block(bi, &out);
        return Some(bi);
    }
    None
}

/// 当前光标在整篇文档里的位置：`(行, 列, 所在行摘要)`，从 1 开始。
pub fn cursor_bookmark_location(doc: &Document, state: &EditorState) -> (usize, usize, String) {
    let mut lines_before = 0usize;
    for (i, b) in doc.blocks.iter().enumerate() {
        if i == state.active {
            break;
        }
        lines_before += b.source().chars().filter(|&c| c == '\n').count() + 1;
    }
    let text = doc
        .blocks
        .get(state.active)
        .map(|b| match b {
            Block::Paragraph { .. }
            | Block::Heading { .. }
            | Block::Quote { .. }
            | Block::List { .. }
            | Block::Footnote { .. }
            | Block::Blank { .. } => block_buffer(b),
            _ => b.source().to_string(),
        })
        .unwrap_or_default();
    let chars: Vec<char> = text.chars().collect();
    let pos = state.last_cursor.min(chars.len());
    let line_start = chars[..pos]
        .iter()
        .rposition(|&c| c == '\n')
        .map(|i| i + 1)
        .unwrap_or(0);
    let line_idx = chars[..pos].iter().filter(|&&c| c == '\n').count();
    let line_end = chars[pos..]
        .iter()
        .position(|&c| c == '\n')
        .map(|i| pos + i)
        .unwrap_or(chars.len());
    let line_str: String = chars[line_start..line_end].iter().collect();
    let mut snippet = String::new();
    let spans = crate::anchor::bookmark_tag_spans(&line_str);
    let mut at = 0usize;
    let lchars: Vec<char> = line_str.chars().collect();
    for span in spans {
        let (s, e) = (
            span.char_start.min(lchars.len()),
            span.char_end.min(lchars.len()),
        );
        snippet.extend(&lchars[at.min(s)..s]);
        at = at.max(e);
    }
    snippet.extend(&lchars[at.min(lchars.len())..]);
    let snippet = snippet.split_whitespace().collect::<Vec<_>>().join(" ");
    let snippet = snippet
        .trim_start_matches(['#', '>', '-', '*', '+', ' '])
        .trim()
        .to_string();
    let snippet = if snippet.is_empty() {
        "（空行）".to_string()
    } else if snippet.chars().count() > 46 {
        snippet.chars().take(45).collect::<String>() + "…"
    } else {
        snippet
    };
    (
        lines_before + line_idx + 1,
        pos.saturating_sub(line_start) + 1,
        snippet,
    )
}

fn next_bookmark_number(doc: &Document) -> usize {
    let mut max = 0usize;
    for b in &doc.blocks {
        for id in crate::anchor::explicit_ids(b.source()) {
            if let Some(n) = id
                .strip_prefix(crate::anchor::BOOKMARK_ID_PREFIX)
                .and_then(|s| s.parse::<usize>().ok())
            {
                max = max.max(n);
            }
        }
    }
    max + 1
}

/// 开标签的名字前缀：`<u style="…">` → `<u`，`<span style="color:…">` → `<span`。
fn tag_prefix(open: &str) -> String {
    open.chars()
        .take_while(|c| !c.is_whitespace() && *c != '>')
        .collect::<String>()
        .to_ascii_lowercase()
}

/// 换色用：若 `text` 外层包着任意颜色的 `<span style="color:…">…</span>`，
/// 返回 `(剥掉所有嵌套颜色 span 后的正文, 共剥掉的字符数, 最外层颜色是否等于 new_open)`。
/// 只认「颜色 span」——带别的属性（font-size 等）或 `<span id=…>` 不动，
/// 免得换色把用户手写的其它 span 语义抹掉。
fn strip_outer_color_span(
    text: &str,
    close: &str,
    new_open: &str,
    marker: Option<&str>,
) -> Option<(String, usize, bool)> {
    let marker = marker?;
    // 开标签前缀由新标签决定（`<span style=…>` → `<span`，`<u style=…>` → `<u`）；
    // 恢复「自动」颜色时新标签为空，仍按 span 处理。
    let open_prefix = if new_open.is_empty() {
        "<span".to_string()
    } else {
        tag_prefix(new_open)
    };
    let mut cur = text.to_string();
    let mut same_color = false;
    let mut stripped = 0usize;
    // 一次换色/换批注把多层嵌套的同类 span 全部剥掉，只留正文。
    // 用户以前反复换色攒出的 `<span 紫><span 黄>…</span></span>` 由此一并清掉，
    // 不必再手动去删那些选区映射会跳过的内层 `</span>`。
    while cur.len() >= open_prefix.len()
        && cur.is_char_boundary(open_prefix.len())
        && cur[..open_prefix.len()].eq_ignore_ascii_case(&open_prefix)
        && cur.ends_with(close)
    {
        let gt = cur.find('>')?;
        let old_open = &cur[..=gt];
        if !old_open.contains(marker) {
            break;
        }
        if stripped == 0 {
            // 同一对标签才算同色；旧的无颜色 `<u>` 再点一次也算取消（与参考页一致）。
            same_color =
                old_open == new_open || (marker == "<u" && old_open.eq_ignore_ascii_case("<u>"));
        }
        cur = cur[gt + 1..cur.len() - close.len()].to_string();
        stripped += 1;
    }
    if stripped == 0 {
        None
    } else {
        let removed = text.chars().count() - cur.chars().count();
        Some((cur, removed, same_color))
    }
}

/// 选区只落在颜色 span 的「正文」里（用户只拖选了可见文字、没连标签一起选）
/// 且**覆盖了整段着色文字**时，找到最外层颜色 span，返回**含开闭标签**的字符
/// 区间。换色据此替换整个旧 span，而不是在它里面再套一层新 span。
///
/// 关键边界：必须选满整段着色文字才扩展。同一行里「甲乙」红、「丙丁」蓝这种
/// 只选后半段再上色的合法用法必须保留嵌套（否则整段会被一起改成蓝色）。
/// 用户报告的 bug 恰是「对着整段已着色文字再换色」——那种情况才该整体替换。
///
/// 用栈配对 `<span …>` 与 `</span>`，只有开标签带 `color:` 才当候选；
/// 正文里可能还嵌着旧的 color span（历史嵌套），剥掉后与选区文字比对，
/// 一致才算「选满了整段」；多层嵌套取最外层。
fn enclosing_color_span_range(
    chars: &[char],
    a: usize,
    z: usize,
    close: &str,
    marker: Option<&str>,
    open_prefix: &str,
) -> Option<(usize, usize)> {
    let marker = marker?;
    let open_chars: Vec<char> = open_prefix.chars().collect();
    let close_chars: Vec<char> = close.chars().collect();
    let selected: String = chars[a..z].iter().collect();
    // 栈元素：(是否颜色 span, 开标签起点, 正文起点)
    let mut stack: Vec<(bool, usize, usize)> = Vec::new();
    let mut best: Option<(usize, usize)> = None;
    let mut i = 0usize;
    while i < chars.len() {
        if i + open_chars.len() <= chars.len()
            && chars[i..i + open_chars.len()]
                .iter()
                .collect::<String>()
                .eq_ignore_ascii_case(open_prefix)
        {
            // 找到开标签的 '>'；找不到说明标签写坏了，停止扫描。
            let Some(rel) = chars[i..].iter().position(|&c| c == '>') else {
                break;
            };
            let gt = i + rel;
            let tag: String = chars[i..=gt].iter().collect();
            stack.push((tag.contains(marker), i, gt + 1));
            i = gt + 1;
            continue;
        }
        if i + close_chars.len() <= chars.len()
            && chars[i..i + close_chars.len()] == close_chars[..]
        {
            if let Some((true, open_start, content_start)) = stack.pop() {
                // 剥掉正文里嵌套的旧 color span，得到这段着色文字的「纯文字」。
                let content: String = chars[content_start..i].iter().collect();
                let plain = strip_outer_color_span(&content, close, "", Some(marker))
                    .map(|(inner, _, _)| inner)
                    .unwrap_or(content);
                if plain == selected {
                    let end = i + close_chars.len();
                    // 最外层 = 覆盖范围最大的候选。
                    if best.is_none_or(|(bs, be)| open_start <= bs && be <= end) {
                        best = Some((open_start, end));
                    }
                }
            }
            i += close_chars.len();
            continue;
        }
        i += 1;
    }
    best
}

/// 剥掉文本最外层的 `open`/`close` 一对标记；没有完整包住时原样返回。
/// 能承载行内样式标记的块：正文类块。代码块 / 图表 / 元数据 / 公式 / 表格 /
/// 代码组走各自的源码结构，不能被反引号或 HTML 标签包裹。
fn supports_inline_markup(b: &Block) -> bool {
    matches!(
        b,
        Block::Paragraph { .. }
            | Block::Heading { .. }
            | Block::Quote { .. }
            | Block::List { .. }
            | Block::Div { .. }
            | Block::Footnote { .. }
            | Block::Blank { .. }
    )
}

/// 行内代码的定界符：内容里有连续 `n` 个反引号时用 `n + 1` 个；
/// 内容以反引号开头或结尾时两端各补一个空格（解析时按 CommonMark 去掉），
/// 避免定界符和内容里的反引号粘成更长的一串。
fn inline_code_markers(seg: &str) -> (String, String) {
    let mut max_run = 0usize;
    let mut run = 0usize;
    for ch in seg.chars() {
        if ch == '`' {
            run += 1;
            max_run = max_run.max(run);
        } else {
            run = 0;
        }
    }
    let ticks = (max_run + 1).max(1);
    let delim = "`".repeat(ticks);
    if seg.starts_with('`') || seg.ends_with('`') {
        (format!("{delim} "), format!(" {delim}"))
    } else {
        (delim.clone(), delim)
    }
}

/// 把所见文本的下标区间 `pt0..pt1` 精确映射回编辑缓冲区（Markdown 源码）的
/// 字符区间。段落里夹着已有的行内代码 / 加粗 / 链接 / 标签时，所见文本是剥掉
/// 标记后的样子，直接拿所见子串去缓冲区里搜是搜不到的（旧实现会静默跳过，
/// 表现为「有时候点行内代码完全没反应，光标还留在代码块里」）。
///
/// 映射只在缓冲区的纯文本与 `plain_chars` 完全一致时生效；其它特殊块
/// （提示框、脚注等）返回 None，由调用方回退到旧的内容搜索。
fn mapped_plain_range(
    b: &Block,
    buf: &str,
    plain_chars: &[char],
    pt0: usize,
    pt1: usize,
) -> Option<(usize, usize)> {
    if pt0 >= pt1 {
        return None;
    }
    // 标题 / 列表项的缓冲区来自 inline_cell_source（保留 span 等标签），
    // 普通段落与引用的缓冲区就是行内 Markdown 源码——都交给同一个扫描器。
    if !matches!(
        b,
        Block::Paragraph { .. } | Block::Heading { .. } | Block::Quote { .. } | Block::List { .. }
    ) {
        return None;
    }
    let (mapped, byte_offsets) = crate::ast::plain_inline_offsets(buf);
    let mapped_chars: Vec<char> = mapped.chars().collect();
    if mapped_chars.len() != plain_chars.len()
        || mapped_chars.iter().zip(plain_chars).any(|(a, b)| a != b)
        || byte_offsets.len() != plain_chars.len()
    {
        return None;
    }
    let buf_chars: Vec<char> = buf.chars().collect();
    let mut char_starts: Vec<usize> = Vec::with_capacity(buf_chars.len());
    let mut off = 0usize;
    for ch in &buf_chars {
        char_starts.push(off);
        off += ch.len_utf8();
    }
    let to_char = |byte: usize| -> usize {
        match char_starts.binary_search(&byte) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        }
    };
    let b0 = to_char(byte_offsets[pt0]).min(buf_chars.len());
    let b1 = (to_char(byte_offsets[pt1 - 1]) + 1).min(buf_chars.len());
    (b0 < b1).then_some((b0, b1))
}

/// 整段文本恰好是一段行内代码时，返回去掉定界符后的源码正文（用于再点一次取消）。
/// 支持多反引号定界符与首尾补空格。
fn inline_code_whole_inner(text: &str) -> Option<String> {
    let b = text.as_bytes();
    if b.first() != Some(&b'`') || b.last() != Some(&b'`') {
        return None;
    }
    let mut n = 0usize;
    while n < b.len() && b[n] == b'`' {
        n += 1;
    }
    let mut m = 0usize;
    while m < b.len() && b[b.len() - 1 - m] == b'`' {
        m += 1;
    }
    if n != m || n * 2 > b.len() {
        return None;
    }
    let mut inner_start = n;
    let mut inner_end = b.len() - n;
    // 正文里若还夹着同长度的反引号串，这段文本就不是「整段一段代码」。
    let mut j = inner_start;
    while j < inner_end {
        if b[j] == b'`' {
            let rs = j;
            while j < inner_end && b[j] == b'`' {
                j += 1;
            }
            if j - rs == n {
                return None;
            }
        } else {
            j += 1;
        }
    }
    if n > 1
        && inner_end > inner_start + 1
        && b[inner_start] == b' '
        && b[inner_end - 1] == b' '
        && text[inner_start..inner_end].trim().len() > 0
    {
        inner_start += 1;
        inner_end -= 1;
    }
    Some(text[inner_start..inner_end].to_string())
}

fn strip_outer_pair(text: &str, open: &str, close: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let oc = open.chars().count();
    let cc = close.chars().count();
    if chars.len() >= oc + cc
        && chars[..oc].iter().collect::<String>() == open
        && chars[chars.len() - cc..].iter().collect::<String>() == close
    {
        chars[oc..chars.len() - cc].iter().collect()
    } else {
        text.to_string()
    }
}

/// 在 `hay` 里找第 `nth` 个（从 0 开始）与 `needle` 完全相同的片段。
/// 匹配不重叠，与 `str::matches` 的口径一致；找不到返回 None。
fn find_nth_match(hay: &[char], needle: &[char], nth: usize) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    let mut seen = 0;
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        if hay[i..i + needle.len()] == *needle {
            if seen == nth {
                return Some(i);
            }
            seen += 1;
            i += needle.len();
        } else {
            i += 1;
        }
    }
    None
}

/// 跨块选区里，选中文字在缓冲区中是否已被下划线标签包着（精确同色或普通 `<u>`）。
fn contains_plain_underline(buf: &str, b0: usize, b1: usize, open: &str, close: &str) -> bool {
    let chars: Vec<char> = buf.chars().collect();
    let close_c = close.chars().count();
    if b1 + close_c > chars.len() || chars[b1..b1 + close_c].iter().collect::<String>() != close {
        return false;
    }
    let mut k = b0;
    while k > 0 && b0 - k <= 96 {
        k -= 1;
        if chars[k] == '<' {
            let tag: String = chars[k..b0].iter().collect();
            if tag.ends_with('>') {
                return match crate::ast::underline_open_tag(&tag) {
                    Some(None) => true,
                    Some(Some(_)) => tag == open,
                    None => false,
                };
            }
            break;
        }
    }
    false
}

/// 给「鼠标拖选的跨块选区」包裹行内标记：只对选中的文字加标记，
/// 覆盖的中间块整块加，光标所在的活动块一律不碰。
///
/// 选区下标基于所见文本（plain），用它切出选中片段的典型文本，再在
/// 可编辑文本（buf，含 **、` 等标记）中按内容定位——这样已加粗的文字
/// 再次点击时能识别外围已有的标记并正确取消。
pub(super) fn wrap_cross_sel(doc: &mut Document, state: &mut EditorState, open: &str, close: &str) {
    let Some(sel) = state.cross_sel.take() else {
        return;
    };
    let (s, sc, e, ec) = cross_sel_range(sel);
    if s >= doc.blocks.len() || e >= doc.blocks.len() {
        return;
    }

    let mut edits: Vec<(usize, String)> = Vec::new();
    let mut first_caret: Option<usize> = None;
    // 第一个真正被改动的块：拖选时活动块往往在别处（甚至默认块 0），
    // 不把活动块挪过来，下一次点按钮就会改错行、视口也跟着跳。
    let mut target: Option<usize> = None;
    let mut wrapped_sel: Option<(usize, usize, usize)> = None;
    for i in s..=e {
        let Some(b) = doc.blocks.get(i) else { continue };
        // 跨块拖选可能越过相邻的代码块 / 图表 / 公式 / 表格：这些块没有行内
        // 标记语义，跳过它们，绝不能把反引号塞进围栏正文里（看起来就像普通
        // 段落跟代码块「关联」在一起了）。
        if !supports_inline_markup(b) {
            continue;
        }
        let buf = block_buffer(b);
        let plain = b.plain();
        let plain_chars: Vec<char> = plain.chars().collect();
        let plen = plain_chars.len();
        let pt0 = if i == s { sc.min(plen) } else { 0 };
        let pt1 = if i == e { ec.min(plen) } else { plen };
        if pt0 >= pt1 {
            continue;
        }
        let buf_chars: Vec<char> = buf.chars().collect();
        // 优先按所见文本 → 源码的逐字符映射精确定位；段落里夹着已有行内代码 /
        // 加粗 / 链接 / 标签时，所见子串在源码里并不是连续文本，旧的内容搜索
        // 会搜不到而静默跳过（表现为点击完全没反应、光标还留在原活动块）。
        let (b0, b1) = if let Some(range) = mapped_plain_range(b, &buf, &plain_chars, pt0, pt1) {
            range
        } else {
            // 兜底：用选中文字的内容在 buf 中定位，并按「在这段纯文本里是第几次
            // 出现」来选（长段落里同一个词常重复多次，不能永远取第一次）。
            let seg: String = plain_chars[pt0..pt1].iter().collect();
            let seg_chars: Vec<char> = seg.chars().collect();
            let prefix: String = plain_chars[..pt0].iter().collect();
            let ordinal = prefix.matches(&seg).count();
            let Some(b0) = find_nth_match(&buf_chars, &seg_chars, ordinal)
                .or_else(|| find_nth_match(&buf_chars, &seg_chars, 0))
            else {
                continue;
            };
            (b0, b0 + seg_chars.len())
        };
        // 行内代码按选中内容挑选定界符（内含反引号时升级成双反引号）。
        let (open_owned, close_owned) = if open == "`" && close == "`" {
            let seg_in_buf: String = buf_chars[b0..b1].iter().collect();
            inline_code_markers(&seg_in_buf)
        } else {
            (open.to_string(), close.to_string())
        };
        let open = open_owned.as_str();
        let close = close_owned.as_str();
        let open_c = open.chars().count();
        let close_c = close.chars().count();
        // 选中片段外围已带同样标记 → 这次是取消。下划线还要认外层任意
        // `<u>` / `<u style="…">` 开标签（换色或取消都按已有下划线处理）。
        let mut outer_open_len = 0usize;
        if b0 >= open_c && buf_chars[b0 - open_c..b0].iter().collect::<String>() == open {
            outer_open_len = open_c;
        } else if open.starts_with("<u") {
            let mut k = b0;
            while k > 0 && b0 - k <= 96 {
                k -= 1;
                if buf_chars[k] == '<' {
                    let tag: String = buf_chars[k..b0].iter().collect();
                    if tag.ends_with('>') && crate::ast::underline_open_tag(&tag).is_some() {
                        outer_open_len = b0 - k;
                    }
                    break;
                }
            }
        }
        let outer_close = b1 + close_c <= buf_chars.len()
            && buf_chars[b1..b1 + close_c].iter().collect::<String>() == close;
        // 标题 / 列表项的缓冲区是剥离标记的纯文本，看不到外围 **；
        // 用「把选中内容整体包一层后重建源码是否等于原文」来兜底。
        let plain_underline =
            open.starts_with("<u") && contains_plain_underline(&buf, b0, b1, open, close);
        let whole_marked = b0 == 0
            && b1 == buf_chars.len()
            && (rebuild_source(b, &format!("{open}{buf}{close}")) == b.source() || plain_underline);
        let removing = whole_marked || (outer_open_len > 0 && outer_close);
        let out = if whole_marked {
            buf.clone()
        } else if removing {
            let mut t: String = buf_chars[..b0 - outer_open_len].iter().collect();
            t.extend(&buf_chars[b0..b1]);
            t.extend(&buf_chars[b1 + close_c..]);
            t
        } else if open.starts_with("<u") && outer_open_len > 0 {
            // 换色：替换外层旧的下划线标签。
            let mut t: String = buf_chars[..b0 - outer_open_len].iter().collect();
            t.push_str(open);
            t.extend(&buf_chars[b0..b1]);
            t.push_str(close);
            t.extend(&buf_chars[b1 + close_c..]);
            t
        } else {
            let mut t: String = buf_chars[..b0].iter().collect();
            t.push_str(open);
            t.extend(&buf_chars[b0..b1]);
            t.push_str(close);
            t.extend(&buf_chars[b1..]);
            t
        };
        let src_out = rebuild_source(b, &out);
        if src_out == b.source() {
            continue;
        }
        if first_caret.is_none() {
            target = Some(i);
            first_caret = Some(if removing {
                b0.saturating_sub(open_c)
            } else {
                b0 + open_c
            });
            // 记住新缓冲区里「刚包好的那一段」：工具条点击会让 TextEdit 失焦，
            // 下一次点加粗要靠 last_sel 才能取消同一段，而不是整行或别的块。
            wrapped_sel = (!removing).then_some((i, b0, b1 + open_c + close_c));
        }
        edits.push((i, src_out));
    }
    if edits.is_empty() {
        return;
    }
    doc.record();
    for (i, src) in edits {
        doc.edit_block(i, &src);
    }
    state.sel = None;
    state.last_sel = wrapped_sel;
    let t = target.unwrap_or(s);
    state.active = t;
    state.focus_req = Some(t);
    if let Some(c) = first_caret {
        state.last_cursor = c;
        state.caret_req = Some((t, c));
    }
    // 跨块选区（含引用块内拖选）套 `<span>` 颜色/高亮后，光标同样被程序放在
    // 开标签边界：压住边界露出，等用户主动点击/按键再恢复，避免刚套完色就跳版。
    if open.starts_with("<span") || open.is_empty() {
        state.suppress_span_reveal = true;
    }
}

/// 当前选区（块下标, 起始, 结束, 选中文字）。
///
/// 点工具条按钮或打开弹窗时编辑框已经失焦，实时选区 `sel` 可能被清空，
/// 所以要回退到 `last_sel`（最近一次有效选区）。选区为空或块已被删除时返回 None。
pub fn selection_text(
    doc: &Document,
    state: &EditorState,
) -> Option<(usize, usize, usize, String)> {
    // 表格里拖选了单元格时，活动块的编辑框已经让位（焦点交出、`sel` 可能是
    // 上一次留下的旧选区）：此时不能把那段旧选区当作用户的选区来剪切/加粗，
    // 否则会改到用户根本没碰的文字。
    if state.table_sel.is_some() {
        return None;
    }
    let (idx, a, z) = match state.sel {
        Some((a, z)) => (state.active, a, z),
        None => state
            .last_sel
            .filter(|(b, _, _)| *b == state.active)
            .map(|(b, a, z)| (b, a, z))?,
    };
    let b = doc.blocks.get(idx)?;
    let chars: Vec<char> = block_buffer(b).chars().collect();
    let (a, z) = (a.min(chars.len()), z.min(chars.len()));
    if a >= z {
        return None;
    }
    Some((idx, a, z, chars[a..z].iter().collect()))
}

/// 把一个链接插进指定块：`[label](url)`。
///
/// - `target` 是打开弹窗前记住的选区；确认时直接按它写回，不依赖编辑框还持有焦点。
/// - 没有选区时插入到光标处；label 为空则用 URL 当显示文字，避免出现看不见的链接。
pub fn insert_link(
    doc: &mut Document,
    state: &mut EditorState,
    target: Option<(usize, usize, usize)>,
    label: &str,
    url: &str,
) -> bool {
    let url = url.trim();
    if url.is_empty() {
        return false;
    }
    let idx = target.map(|(i, _, _)| i).unwrap_or(state.active);
    let Some(b) = doc.blocks.get(idx) else {
        return false;
    };
    // 代码块的链接没有意义，且代码组会破坏围栏结构。
    if matches!(b, Block::CodeGroup { .. }) {
        return false;
    }
    let text = block_buffer(b);
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let (a, z) = target
        .map(|(_, a, z)| (a.min(len), z.min(len)))
        .unwrap_or_else(|| {
            let p = state.last_cursor.min(len);
            (p, p)
        });
    let (a, z) = if a <= z { (a, z) } else { (z, a) };

    // 标签里的方括号会截断 Markdown 链接语法；换行也会破坏单行链接。
    let mut label = label.trim().replace('\n', " ").replace('\r', " ");
    if label.is_empty() {
        label = url.to_string();
    }
    label = label.replace('[', "［").replace(']', "］");
    // 空格和右括号会提前结束 `(url)`，编码掉而不是让解析器截断链接。
    let url = url.replace(' ', "%20").replace(')', "%29");

    let mut out: String = chars[..a].iter().collect();
    out.push('[');
    out.push_str(&label);
    out.push_str("](");
    out.push_str(&url);
    out.push(')');
    out.extend(&chars[z..]);

    let src_out = rebuild_source(b, &out);
    doc.record();
    doc.edit_block(idx, &src_out);
    state.sel = None;
    state.last_sel = None;
    state.last_cursor =
        (a + label.chars().count() + url.chars().count() + 4).min(out.chars().count());
    state.caret_req = Some((idx, state.last_cursor));
    state.focus_req = Some(idx);
    true
}

/// 能承载行内 HTML 标签的块：正文类（标题、段落、提示框、引用、列表项、脚注、空行）。
/// 代码 / 图表 / 公式里 `<br>` `<span>` 只是字面字符，FrontMatter / TOC / 分隔线是整块语法，
/// 在这些块里插标签只会污染内容，所以按钮直接不动它们。
fn accepts_inline_tag(b: &Block) -> bool {
    matches!(
        b,
        Block::Heading { .. }
            | Block::Paragraph { .. }
            | Block::Div { .. }
            | Block::Quote { .. }
            | Block::List { .. }
            | Block::Footnote { .. }
            | Block::Blank { .. }
    )
}

/// 换行按钮：普通段落插入真实换行（所见即所得），其余块插 `<br>` 标签。
///
/// 段落的源码就是正文，裸换行属于块内硬换行，编辑态和渲染态都是断行；标题 /
/// 引用 / 列表 / 表格的源码带块级语法，裸换行会破坏结构，只能退回标签写法
/// （失焦后渲染态同样断行，手动输入的 `</br>` 等写法也照旧支持）。
pub fn insert_line_break(doc: &mut Document, state: &mut EditorState) -> bool {
    // 表格单元格草稿存的是真实 `\n`（编辑态所见即所得），写回源码时由
    // table_source 转成 `<br>`；这里不能插标签字面量，否则格子里会显示 "<br>"。
    if state.table_draft.is_some() {
        return insert_inline_tag(doc, state, LINE_BREAK_NEWLINE);
    }
    // 用户还没点进编辑区、文档又有多块时，active 只是默认的块 0，光标位置无意义。
    // 此时插入会改开头那段、排版一变就把视口拉回首页——宁可拒绝并给提示，也不瞎改。
    // 单块文档放行（光标只能在唯一那块）；表格草稿存在说明点进过单元格，同样有效。
    if !state.editor_clicked && state.table_draft.is_none() && doc.blocks.len() > 1 {
        return false;
    }
    let is_paragraph = matches!(doc.blocks.get(state.active), Some(Block::Paragraph { .. }));
    if is_paragraph {
        let idx = state.active;
        let text = block_buffer(&doc.blocks[idx]);
        let len = text.chars().count();
        let p = state
            .sel
            .map(|(a, _)| a)
            .or_else(|| {
                state
                    .last_sel
                    .filter(|(b, _, _)| *b == idx)
                    .map(|(_, a, _)| a)
            })
            .unwrap_or(state.last_cursor)
            .min(len);
        // 段尾换行也留在当前块：`edit_block` 会把尾部 `\n` 解析成多余空块，
        // 光标请求落在旧块末尾、新块是空的，看起来就像按钮没反应。
        // 用 keep_source 原样写回，编辑缓冲里立刻多出第二行，光标落在行首。
        if p == len {
            let mut out = text;
            out.push('\n');
            doc.record();
            doc.edit_block_keep_source(idx, &out);
            state.sel = None;
            state.last_sel = None;
            state.last_cursor = len + 1;
            state.caret_req = Some((idx, len + 1));
            state.focus_req = Some(idx);
            return true;
        }
        // 段首换行：`\n原文` 会被解析成「空块 + 段落」，直接 `edit_block` 走全文重解析后
        // active 还停在空块 0，原段落瞬间切成非活动块的渲染态——用户看到的就是段落闪一下，
        // 光标也落到上面空行而不是原文行首。与键盘在段首按回车同口径：空块留在前面，
        // 活动块 / 焦点 / 光标一起挪到紧随其后的原段落，原段落始终保持编辑态。
        if p == 0 {
            doc.record();
            doc.edit_block(idx, "");
            doc.insert_block_after(idx, &text);
            state.sel = None;
            state.last_sel = None;
            state.active = idx + 1;
            state.last_cursor = 0;
            state.caret_req = Some((idx + 1, 0));
            state.focus_req = Some(idx + 1);
            return true;
        }
    }
    let tag = if is_paragraph {
        LINE_BREAK_NEWLINE
    } else {
        LINE_BREAK_TAG
    };
    insert_inline_tag(doc, state, tag)
}

/// 往光标处插入一段 HTML 标签原文（`<br>`、`<span …>…</span>` 等）。
///
/// - 普通块（段落/标题/提示框/引用/列表项/脚注）：在光标处（有选区时取选区起点）写进
///   可编辑文本，再 `rebuild_source` 还原成源码，和加粗那条路径同一套口径。
/// - 表格：格子里编辑的是草稿文本，只改源码会被下一次按键用旧草稿盖回去，
///   所以把请求挂到 `table_inline_req`，由视图帧内的单元格循环消费。
/// - 返回 false = 当前块/单元格放不下标签（代码块、没点进单元格），调用方给提示。
pub fn insert_inline_tag(doc: &mut Document, state: &mut EditorState, tag: &str) -> bool {
    let draft_idx = state.table_draft.as_ref().map(|(i, _, _)| *i);
    if draft_idx == Some(state.active) {
        // 单元格与草稿必须指向同一张表：删表/换表后 table_cell 可能是上一张留下的。
        let Some(cell @ (b, _, _, _)) = state.table_cell else {
            return false;
        };
        if b != state.active {
            return false;
        }
        state.table_inline_req = Some((cell, tag.to_string()));
        return true;
    }

    let idx = state.active;
    let Some(b) = doc.blocks.get(idx) else {
        return false;
    };
    if !accepts_inline_tag(b) {
        return false;
    }
    let text = block_buffer(b);
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    // 与 wrap 同源：点按钮时编辑框已失焦，实时选区可能被清空，要回退到 last_sel。
    let sel_start = state
        .sel
        .map(|(a, _)| a)
        .or_else(|| {
            state
                .last_sel
                .filter(|(b, _, _)| *b == idx)
                .map(|(_, a, _)| a)
        })
        .unwrap_or(state.last_cursor);
    let p = sel_start.min(len);

    let mut out: String = chars[..p].iter().collect();
    out.push_str(tag);
    out.extend(&chars[p..]);
    let src_out = rebuild_source(b, &out);
    doc.record();
    doc.edit_block(idx, &src_out);
    state.sel = None;
    state.last_sel = None;
    // 光标落到标签之后，接着打字不会打进标签中间。
    state.last_cursor = (p + tag.chars().count()).min(out.chars().count());
    state.caret_req = Some((idx, state.last_cursor));
    true
}

/// 把文档里旧图片地址替换成新的公网地址（图床上传完成后用）。
/// 只做一次替换：找到第一个包含旧地址的块，写完返回 true。
pub fn replace_image_url(doc: &mut Document, old: &str, new: &str) -> bool {
    if old == new {
        return false;
    }
    // 同一个 URL 可能在文档里被引用多次（例如同一张图贴了两处）：
    // 先收集所有包含旧地址的块，再统一记录一次撤销并替换，避免只换第一处。
    let mut hits: Vec<(usize, String)> = Vec::new();
    for i in 0..doc.blocks.len() {
        let src = doc.blocks[i].source();
        if src.contains(old) {
            hits.push((i, src.replace(old, new)));
        }
    }
    if hits.is_empty() {
        return false;
    }
    doc.record();
    for (i, src) in hits {
        doc.edit_block(i, &src);
    }
    true
}

/// 工具栏「标签」刚插入的一枚 `#内容` 的信息：弹窗定位与改色都按它来。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InsertedWikiTag {
    pub block: usize,
    /// 本块第几枚标签（从 0 起，按缓冲区 `wiki_spans` 顺序）。
    pub ordinal: usize,
    /// 是否包裹了选中文字（弹窗副标题不同）。
    pub wrapped: bool,
}

/// 工具栏「标签」：无选区插入 `#`（彩色时写成 `#{color}`）并把光标放到 `#` 之后；
/// 有选区把选中文字净化后包成 `#内容{color}`；起点在已有标签内部时插到该标签之后。
///
/// `suffix` 是颜色后缀（`""` / `"{blue}"` / `"{#rrggbb}"` / `"{none}"`），与 `TagChoice::suffix` 对应。
pub fn insert_wiki_tag(
    doc: &mut Document,
    state: &mut EditorState,
    suffix: &str,
) -> Option<InsertedWikiTag> {
    if state.table_draft.is_some() || state.cross_sel.is_some() {
        return None;
    }
    let idx = state.active;
    let b = doc.blocks.get(idx)?;
    if !accepts_inline_tag(b) {
        return None;
    }
    let text = block_buffer(b);
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let sel_opt = state.sel.or_else(|| {
        state
            .last_sel
            .filter(|(bb, _, _)| *bb == idx)
            .map(|(_, a, z)| (a, z))
    });
    let (mut a, mut z) = sel_opt
        .map(|(x, y)| (x.min(len), y.min(len)))
        .unwrap_or_else(|| {
            let p = state.last_cursor.min(len);
            (p, p)
        });
    if a > z {
        std::mem::swap(&mut a, &mut z);
    }
    // 编辑态扫描：孤立 `#` 也算已有空标签，ordinal 才能和后续改色/弹窗校验对齐。
    let spans = crate::ast::wiki_spans_allow_empty(&chars);
    // 选区起点落在已有标签里：先把落点挪到该标签之后（与参考页一致）。
    if let Some(sp) = spans.iter().find(|s| a >= s.open && a < s.end) {
        a = sp.end;
        z = sp.end;
    }
    let wrapping = z > a;
    let insert = if wrapping {
        let selected: String = chars[a..z].iter().collect();
        let body = crate::ast::sanitize_tag_body(&selected);
        format!("#{body}{suffix}")
    } else {
        format!("#{suffix}")
    };
    let insert_len = insert.chars().count();
    let ordinal = spans.iter().filter(|s| s.open < a).count();
    let mut out: String = chars[..a].iter().collect();
    out.push_str(&insert);
    out.extend(&chars[z..]);
    let src_out = rebuild_source(b, &out);
    doc.record();
    doc.edit_block(idx, &src_out);
    state.sel = None;
    state.last_sel = None;
    // 空标签：光标放在 `#` 与颜色后缀之间；包裹：光标落到标签之后。
    let caret = if wrapping { a + insert_len } else { a + 1 };
    state.last_cursor = caret.min(out.chars().count());
    state.caret_req = Some((idx, state.last_cursor));
    state.focus_req = Some(idx);
    Some(InsertedWikiTag {
        block: idx,
        ordinal,
        wrapped: wrapping,
    })
}

/// 渲染态点击行尾标签右侧留白：补一个尾随空格并提交标签，光标落到胶囊外，
/// 后续打字才不会继续粘进标签正文里（与编辑态空白点击同口径）。
pub fn commit_wiki_tag_with_space(
    doc: &mut Document,
    state: &mut EditorState,
    block: usize,
) -> bool {
    if state.table_draft.is_some() || state.cross_sel.is_some() {
        return false;
    }
    let Some(b) = doc.blocks.get(block) else {
        return false;
    };
    if !accepts_inline_tag(b) {
        return false;
    }
    let buf = block_buffer(b);
    let chars: Vec<char> = buf.chars().collect();
    let Some(sp) = crate::ast::wiki_spans(&chars).into_iter().find(|sp| {
        // 标签到行尾（或后面只有空白），且后面还没有空格。
        (sp.end >= chars.len()
            || chars[sp.end..]
                .iter()
                .all(|c| *c == '\n' || c.is_whitespace()))
            && !chars.get(sp.end).is_some_and(|c| c.is_whitespace())
    }) else {
        return false;
    };
    let mut out: String = chars[..sp.end].iter().collect();
    out.push(' ');
    out.extend(chars[sp.end..].iter());
    let src_out = rebuild_source(b, &out);
    doc.record();
    doc.edit_block(block, &src_out);
    state.active = block;
    state.sel = None;
    state.last_sel = None;
    state.last_cursor = sp.end + 1;
    state.caret_req = Some((block, sp.end + 1));
    state.focus_req = Some(block);
    true
}

/// 把某块里第 `ordinal` 枚标签的颜色后缀换成 `suffix`（不改内容）。
/// 光标在颜色后缀之后时按长度差平移，避免改色后光标跳位。
pub fn set_wiki_tag_color(
    doc: &mut Document,
    state: &mut EditorState,
    block: usize,
    ordinal: usize,
    suffix: &str,
) -> bool {
    let Some(b) = doc.blocks.get(block) else {
        return false;
    };
    if !accepts_inline_tag(b) {
        return false;
    }
    let text = block_buffer(b);
    let chars: Vec<char> = text.chars().collect();
    let Some(sp) = crate::ast::wiki_spans_allow_empty(&chars)
        .into_iter()
        .nth(ordinal)
    else {
        return false;
    };
    // 后缀没变就不写：避免连点同一个色块时记一堆无意义撤销。
    let old_suffix: String = chars[sp.content_end..sp.end].iter().collect();
    if old_suffix == suffix {
        return true;
    }
    let mut out: String = chars[..sp.content_end].iter().collect();
    out.push_str(suffix);
    out.extend(&chars[sp.end..]);
    let src_out = rebuild_source(b, &out);
    doc.record();
    doc.edit_block(block, &src_out);
    let delta = suffix.chars().count() as isize - old_suffix.chars().count() as isize;
    let adjust = |p: usize| -> usize {
        if p >= sp.end {
            (p as isize + delta).max(sp.content_end as isize) as usize
        } else if p > sp.content_end {
            sp.content_end
        } else {
            p
        }
    };
    if state.active == block {
        state.last_cursor = adjust(state.last_cursor);
        if let Some((bi, cp)) = state.caret_req
            && bi == block
        {
            state.caret_req = Some((bi, adjust(cp)));
        }
    }
    true
}

/// 读某块里第 `ordinal` 枚标签的内容与源码后缀（弹窗副标题 / 当前色块）。
pub fn wiki_tag_info(
    doc: &Document,
    block: usize,
    ordinal: usize,
) -> Option<(String, Option<String>)> {
    let b = doc.blocks.get(block)?;
    let text = block_buffer(b);
    let chars: Vec<char> = text.chars().collect();
    let sp = crate::ast::wiki_spans_allow_empty(&chars)
        .into_iter()
        .nth(ordinal)?;
    let inner: String = chars[sp.content_start..sp.end].iter().collect();
    let (content, spec) = crate::ast::wiki_parts(&inner);
    Some((content.to_string(), spec.map(|s| s.to_string())))
}

/// 行内代码轻弹窗触发前的上下文判定。
#[derive(Clone, Debug, PartialEq)]
pub enum InlineCodeContext {
    /// 光标 / 选区在代码块内，不能插入行内代码。
    CodeBlock,
    /// 光标 / 选区落在已有的行内代码里：再点一次是取消包裹（对齐网页 `inlineCodeTrigger`）。
    InlineCode(InlineCodeSpan),
    /// 当前块（表格等）不支持行内标记，不能插入行内代码。
    Unsupported,
    /// 普通文字块，可以打开样式弹窗。
    Normal,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InlineCodeSpan {
    pub block: usize,
    /// 外层标记（反引号或 `<code …>…</code>`）的字符区间。
    pub outer_start: usize,
    pub outer_end: usize,
    /// 可见正文的字符区间。
    pub inner_start: usize,
    pub inner_end: usize,
    pub style: crate::inline_code::InlineCodeStyle,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InlineCodeInsertResult {
    pub block: usize,
    pub inner_start: usize,
    pub inner_end: usize,
    /// 无选区插入占位文字时为 true（占位文字自动选中，方便直接覆盖）。
    pub placeholder: bool,
}

fn active_selection_range(state: &EditorState, idx: usize, len: usize) -> (usize, usize) {
    if let Some((a, z)) = state.sel {
        return (a.min(len), z.min(len));
    }
    if let Some((b, a, z)) = state.last_sel
        && b == idx
    {
        return (a.min(len), z.min(len));
    }
    let p = state.last_cursor.min(len);
    (p, p)
}

/// 判定当前选区 / 光标在代码块还是行内代码里。
pub fn inline_code_context(doc: &Document, state: &EditorState) -> InlineCodeContext {
    if state.cross_sel.is_some() {
        return InlineCodeContext::Normal;
    }
    let idx = state.active;
    let Some(b) = doc.blocks.get(idx) else {
        return InlineCodeContext::Normal;
    };
    if matches!(b, Block::Code { .. } | Block::CodeGroup { .. }) {
        return InlineCodeContext::CodeBlock;
    }
    if !supports_inline_markup(b) {
        return InlineCodeContext::Unsupported;
    }
    let text = block_buffer(b);
    let len = text.chars().count();
    let (a, z) = active_selection_range(state, idx, len);
    for (outer_start, inner_start, inner_end, outer_end, style) in
        crate::ast::inline_code_full_spans_in_source(&text)
    {
        let hit = if z > a {
            a < inner_end && z > inner_start
        } else {
            inner_start <= a && a <= inner_end
        };
        if hit {
            return InlineCodeContext::InlineCode(InlineCodeSpan {
                block: idx,
                outer_start,
                outer_end,
                inner_start,
                inner_end,
                style,
            });
        }
    }
    InlineCodeContext::Normal
}

/// 取消一段已有的行内代码：去掉反引号或 `<code class="ic-chip">…</code>` 外壳，
/// 保留正文并选中它（对齐网页 `inlineCodeTrigger` 的取消分支）。
pub fn unwrap_inline_code_span(
    doc: &mut Document,
    state: &mut EditorState,
    span: &InlineCodeSpan,
) -> bool {
    let Some(b) = doc.blocks.get(span.block) else {
        return false;
    };
    if !supports_inline_markup(b) {
        return false;
    }
    let text = block_buffer(b);
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let (os, oe) = (span.outer_start.min(len), span.outer_end.min(len));
    let (is, ie) = (
        span.inner_start.min(len).max(os),
        span.inner_end.min(len).max(os),
    );
    if oe <= os || ie < is {
        return false;
    }
    let mut out = String::with_capacity(text.len());
    out.extend(&chars[..os]);
    out.extend(&chars[is..ie.min(oe)]);
    out.extend(&chars[oe..]);
    let src_out = rebuild_source(b, &out);
    if src_out == b.source() {
        return false;
    }
    let inner_len = ie.saturating_sub(is).min(oe - os);
    doc.record();
    doc.edit_block(span.block, &src_out);
    state.active = span.block;
    state.focus_req = Some(span.block);
    state.cross_sel = None;
    state.last_cursor = os + inner_len;
    if inner_len > 0 {
        state.sel = Some((os, os + inner_len));
        state.last_sel = Some((span.block, os, os + inner_len));
        state.select_req = Some((span.block, os, os + inner_len));
        state.caret_req = None;
    } else {
        state.sel = None;
        state.last_sel = None;
        state.select_req = None;
        state.caret_req = Some((span.block, os));
    }
    true
}

/// 把选区（或光标处占位文字）包成带样式的行内代码芯片。
/// 对齐网页 `icApply`：
/// - 有选区：用原文字生成 `<code class="ic-chip" …>…</code>`，光标落在芯片之后；
/// - 无选区：插入占位文字「行内代码」并自动选中，方便直接覆盖输入。
pub fn insert_inline_code_chip(
    doc: &mut Document,
    state: &mut EditorState,
    style: &crate::inline_code::InlineCodeStyle,
    placeholder: &str,
) -> Option<InlineCodeInsertResult> {
    let open = style.open_tag();
    let close = "</code>";
    if state.cross_sel.is_some() {
        // 跨块选区：沿用既有跨块包裹逻辑，不弹占位。
        wrap_cross_sel(doc, state, &open, close);
        return None;
    }
    let idx = state.active;
    let Some(b) = doc.blocks.get(idx) else {
        return None;
    };
    if matches!(b, Block::Table { .. }) || !supports_inline_markup(b) {
        return None;
    }
    let text = block_buffer(b);
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let sel_opt = state
        .sel
        .or_else(|| {
            state
                .last_sel
                .filter(|(b, _, _)| *b == idx)
                .map(|(_, a, z)| (a, z))
        })
        .filter(|&(a, z)| z > a);
    let (a, z, had_text) = match sel_opt {
        Some((a, z)) => (a.min(len), z.min(len), true),
        None => {
            let p = state.last_cursor.min(len);
            (p, p, false)
        }
    };
    let content: String = if had_text {
        chars[a..z].iter().collect()
    } else {
        placeholder.to_string()
    };
    let open_c = open.chars().count();
    let content_c = content.chars().count();
    let close_c = close.chars().count();
    let mut out = String::with_capacity(text.len() + open.len() + content.len() + close.len());
    out.extend(&chars[..a]);
    out.push_str(&open);
    out.push_str(&content);
    out.push_str(close);
    out.extend(&chars[z..]);
    let src_out = rebuild_source(b, &out);
    if src_out == b.source() {
        return None;
    }
    let out_len = out.chars().count();
    doc.record();
    doc.edit_block(idx, &src_out);
    state.active = idx;
    state.focus_req = Some(idx);
    state.cross_sel = None;
    let inner_start = a + open_c;
    let inner_end = inner_start + content_c;
    if had_text {
        // 光标落在芯片闭合标签之后。
        let caret = (inner_end + close_c).min(out_len);
        state.sel = None;
        state.last_sel = None;
        state.select_req = None;
        state.last_cursor = caret;
        state.caret_req = Some((idx, caret));
    } else {
        // 占位文字自动选中，直接打字即可覆盖。
        state.sel = Some((inner_start, inner_end));
        state.last_sel = Some((idx, inner_start, inner_end));
        state.select_req = Some((idx, inner_start, inner_end));
        state.last_cursor = inner_end;
        state.caret_req = None;
    }
    Some(InlineCodeInsertResult {
        block: idx,
        inner_start,
        inner_end,
        placeholder: !had_text,
    })
}

#[cfg(test)]
mod wiki_tag_tests {
    use super::*;

    fn state_in_block(doc: &Document, block: usize) -> EditorState {
        let mut st = EditorState::default();
        st.active = block;
        st.focus_req = Some(block);
        let _ = doc;
        st
    }

    #[test]
    fn insert_tag_wraps_selection_and_keeps_color_in_source() {
        let mut doc = Document::new("你好世界", None);
        let mut st = state_in_block(&doc, 0);
        st.sel = Some((1, 3));
        let info = insert_wiki_tag(&mut doc, &mut st, "{blue}").expect("应能插入标签");
        assert!(info.wrapped);
        assert_eq!(doc.source(), "你#好世{blue}界");
        // 包裹后光标落在标签之后（紧贴后面的「界」之前）。
        assert_eq!(st.last_cursor, 10);
    }

    #[test]
    fn insert_tag_at_caret_puts_caret_inside_brackets() {
        let mut doc = Document::new("前面。后面", None);
        let mut st = state_in_block(&doc, 0);
        st.last_cursor = 3;
        let info = insert_wiki_tag(&mut doc, &mut st, "").expect("应能插入标签");
        assert!(!info.wrapped);
        assert_eq!(doc.source(), "前面。#后面");
        // 光标在 `#` 之后，方便直接输入标签内容。
        assert_eq!(st.last_cursor, 4);
    }

    #[test]
    fn reinsert_after_existing_tag_moves_past_it() {
        let mut doc = Document::new("前#旧 后", None);
        let mut st = state_in_block(&doc, 0);
        // 光标落在已有标签内部。
        st.last_cursor = 2;
        let info = insert_wiki_tag(&mut doc, &mut st, "").expect("应能插入标签");
        assert_eq!(doc.source(), "前#旧# 后");
        assert_eq!(info.ordinal, 1);
    }

    #[test]
    fn change_tag_color_replaces_suffix_and_keeps_content() {
        let mut doc = Document::new("前#重点，后", None);
        let mut st = state_in_block(&doc, 0);
        st.last_cursor = doc.source().chars().count();
        assert!(set_wiki_tag_color(&mut doc, &mut st, 0, 0, "{blue}"));
        assert_eq!(doc.source(), "前#重点{blue}，后");
        assert_eq!(
            wiki_tag_info(&doc, 0, 0),
            Some(("重点".to_string(), Some("blue".to_string())))
        );
        // 再改回默认（无后缀）。
        assert!(set_wiki_tag_color(&mut doc, &mut st, 0, 0, ""));
        assert_eq!(doc.source(), "前#重点，后");
        assert_eq!(wiki_tag_info(&doc, 0, 0), Some(("重点".to_string(), None)));
        // 换自定义 hex。
        assert!(set_wiki_tag_color(&mut doc, &mut st, 0, 0, "{#ff8800}"));
        assert_eq!(doc.source(), "前#重点{#ff8800}，后");
    }

    /// 默认紫罗兰标签刚插入时源码就是孤立 `#`：弹窗校验和改色必须能认出这枚
    /// 还没输入正文的空标签，否则弹窗会因 target 失配闪一下就自动关闭。
    #[test]
    fn default_violet_empty_tag_stays_recognized_for_popup() {
        let mut doc = Document::new("正文", None);
        let mut st = state_in_block(&doc, 0);
        st.last_cursor = 2;
        let info = insert_wiki_tag(&mut doc, &mut st, "").expect("应能插入标签");
        assert!(!info.wrapped);
        assert_eq!(doc.source(), "正文#");
        assert_eq!(
            wiki_tag_info(&doc, 0, info.ordinal),
            Some((String::new(), None))
        );
        // 正式解析仍不把孤立的 # 当标签（Markdown 标题/普通井号不受影响）。
        let chars: Vec<char> = doc.source().chars().collect();
        assert!(crate::ast::wiki_spans(&chars).is_empty());
        // 在弹窗里选蓝色：把颜色后缀补到孤立 # 后面，仍然认得出这枚空标签。
        assert!(set_wiki_tag_color(
            &mut doc,
            &mut st,
            0,
            info.ordinal,
            "{blue}"
        ));
        assert_eq!(doc.source(), "正文#{blue}");
        assert_eq!(
            wiki_tag_info(&doc, 0, info.ordinal),
            Some((String::new(), Some("blue".to_string())))
        );
    }

    #[test]
    fn insert_tag_sanitizes_wrapped_text_to_hash_token() {
        let mut doc = Document::new("前 重点 内容 后", None);
        let mut st = state_in_block(&doc, 0);
        st.sel = Some((2, 7));
        let info = insert_wiki_tag(&mut doc, &mut st, "").expect("应能插入标签");
        assert!(info.wrapped);
        assert_eq!(doc.source(), "前 #重点-内容 后");
        assert_eq!(
            wiki_tag_info(&doc, 0, 0),
            Some(("重点-内容".to_string(), None))
        );
    }
}

#[cfg(test)]
mod inline_code_chip_tests {
    use super::*;
    use crate::inline_code::{InlineCodeCustom, InlineCodePreset, InlineCodeStyle};

    fn state_at(pos: usize) -> EditorState {
        let mut st = EditorState::default();
        st.active = 0;
        st.last_cursor = pos;
        st
    }

    #[test]
    fn preset_chip_wraps_selection_and_puts_caret_after_tag() {
        let mut doc = Document::new("前面重点后面", None);
        let mut st = state_at(4);
        st.sel = Some((2, 4));
        st.last_sel = Some((0, 2, 4));
        let res = insert_inline_code_chip(
            &mut doc,
            &mut st,
            &InlineCodeStyle::Preset(InlineCodePreset::Soft),
            "行内代码",
        )
        .expect("应插入芯片");
        assert_eq!(
            doc.source(),
            "前面<code class=\"ic-chip\" data-ic-preset=\"soft\">重点</code>后面"
        );
        assert!(!res.placeholder);
        let total = doc.source().chars().count();
        let open_len = InlineCodeStyle::Preset(InlineCodePreset::Soft)
            .open_tag()
            .chars()
            .count();
        assert_eq!(res.inner_start, 2 + open_len);
        assert_eq!(res.inner_end, res.inner_start + 2);
        assert_eq!(st.last_cursor, res.inner_end + "</code>".chars().count());
        assert!(st.caret_req.is_some());
        assert!(st.sel.is_none());
        assert_eq!(total, st.last_cursor + 2);
    }

    #[test]
    fn preset_chip_without_selection_inserts_selected_placeholder() {
        let mut doc = Document::new("AB", None);
        let mut st = state_at(1);
        let res = insert_inline_code_chip(
            &mut doc,
            &mut st,
            &InlineCodeStyle::Preset(InlineCodePreset::Accent),
            "行内代码",
        )
        .expect("应插入占位芯片");
        assert!(res.placeholder);
        assert_eq!(
            doc.source(),
            "A<code class=\"ic-chip\" data-ic-preset=\"accent\">行内代码</code>B"
        );
        assert_eq!(st.select_req, Some((0, res.inner_start, res.inner_end)));
        assert_eq!(st.sel, Some((res.inner_start, res.inner_end)));
        assert_eq!(res.inner_end - res.inner_start, 4);
        assert!(st.caret_req.is_none());
        assert_eq!(st.focus_req, Some(0));
    }

    #[test]
    fn custom_chip_roundtrips_css_vars() {
        let mut doc = Document::new("命令", None);
        let mut st = state_at(2);
        st.sel = Some((0, 2));
        st.last_sel = Some((0, 0, 2));
        let style = InlineCodeStyle::Custom(InlineCodeCustom {
            fg: "#059669".into(),
            bg: "transparent".into(),
            border: crate::inline_code::InlineCodeBorder::Dashed,
            radius: 12,
            bold: true,
        });
        insert_inline_code_chip(&mut doc, &mut st, &style, "行内代码").expect("应插入自定义芯片");
        assert!(doc.source().contains("data-ic-preset=\"custom\""));
        assert!(doc.source().contains("--ic-fg:#059669"));
        assert!(doc.source().contains("--ic-bd-style:dashed"));
        assert!(doc.source().contains("--ic-r:12px"));
        assert!(doc.source().contains("--ic-fw:700"));
    }

    #[test]
    fn context_detects_code_block_and_inline_code_then_unwraps() {
        let doc = Document::new("```rust\nfn a() {}\n```", None);
        let st = state_at(5);
        assert_eq!(inline_code_context(&doc, &st), InlineCodeContext::CodeBlock);

        let mut doc = Document::new("前`旧`后", None);
        let mut st = state_at(3);
        match inline_code_context(&doc, &st) {
            InlineCodeContext::InlineCode(span) => {
                assert_eq!(
                    (
                        span.outer_start,
                        span.inner_start,
                        span.inner_end,
                        span.outer_end
                    ),
                    (1, 2, 3, 4)
                );
                assert!(unwrap_inline_code_span(&mut doc, &mut st, &span));
                assert_eq!(doc.source(), "前旧后");
                assert_eq!(st.sel, Some((1, 2)));
                assert_eq!(st.last_sel, Some((0, 1, 2)));
                assert_eq!(st.select_req, Some((0, 1, 2)));
            }
            other => panic!("应识别为行内代码: {other:?}"),
        }
        assert_eq!(inline_code_context(&doc, &st), InlineCodeContext::Normal);
    }

    #[test]
    fn context_marks_table_unsupported() {
        let doc = Document::new("| 列 | 值 |\n| --- | --- |\n| a | b |", None);
        assert!(matches!(doc.blocks.first(), Some(Block::Table { .. })));
        let st = state_at(0);
        assert_eq!(
            inline_code_context(&doc, &st),
            InlineCodeContext::Unsupported
        );
    }

    #[test]
    fn context_detects_styled_chip_and_unwraps_it() {
        let mut doc = Document::new(
            "用<code class=\"ic-chip\" data-ic-preset=\"pill\">术语</code>说明",
            None,
        );
        let open = "<code class=\"ic-chip\" data-ic-preset=\"pill\">";
        let mut st = state_at(1 + open.chars().count() + 1);
        match inline_code_context(&doc, &st) {
            InlineCodeContext::InlineCode(span) => {
                assert!(unwrap_inline_code_span(&mut doc, &mut st, &span));
                assert_eq!(doc.source(), "用术语说明");
                assert_eq!(st.sel, Some((1, 3)));
            }
            other => panic!("应识别为带样式芯片: {other:?}"),
        }
    }
}
