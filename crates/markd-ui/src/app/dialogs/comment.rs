//! 「批注」管理弹窗：按参考页 `markdown-toolbar.html` 的 `commentManager()` 结构 1:1 复现。
//!
//! 布局与尺寸对齐 `.md-box` + `.cm-*`：
//! - 卡片宽 720（内容宽 672）、内边距 22/24/18、圆角 20；
//! - 头部 38×38 渐变批注图标 + 标题「批注」+ 副标题，右上角 30×30 关闭钮；
//! - 主体两列：左侧 410 宽「文档批注」列表（数量胶囊、空态、可滚动卡片），
//!   右侧 248 宽「新建批注」面板（目标提示、输入框、渐变主按钮、快捷键提示）；
//! - 卡片支持位置批注 / 文字批注、章节归属、引文、编辑（就地输入框）、删除、点击定位；
//! - 底部左侧提示、右侧「关闭」按钮；支持 Esc / 点击遮罩关闭、Ctrl / ⌘ + Enter 快速添加。
//!
//! 批注数据直接读写 Markdown 里的 `<span data-cid data-note data-tag>`：
//! - 文字批注包裹一段文字；位置批注带 `data-pin="1"` 且内容为空，由渲染层画小气泡徽标；
//! - 渲染层仍保留项目特色：鼠标悬停在批注文字 / 徽标上时展开气泡卡片显示批注正文。
//!
//! 全部用 Rust + egui 图形原语绘制（底层 WGPU 渲染），不含任何 DOM/JS。

use super::super::paint::{paint_crisp_rounded_stroke, paint_gradient_rounded};
use super::image_insert::{ImPalette, paint_close_button, paint_soft_shadow};
use super::*;
use crate::ast::Block;
use egui::Sense;
use std::sync::atomic::{AtomicU64, Ordering};

const CARD_W: f32 = 720.0;
const BODY_W: f32 = CARD_W - 24.0 * 2.0; // 672
const LIST_W: f32 = 410.0;
const PANEL_W: f32 = 248.0;
const BODY_H: f32 = 320.0;
const COL_GAP: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommentKind {
    Quote,
    Pin,
}

/// 从块的可编辑缓冲区里扫出来的一条批注。所有字符下标都是缓冲区坐标。
#[derive(Clone, Debug)]
struct CommentEntry {
    id: String,
    kind: CommentKind,
    block: usize,
    open_start: usize,
    open_end: usize,
    full_end: usize,
    inner_start: usize,
    inner_end: usize,
    quote: String,
    note: String,
    tag: String,
    section: String,
}

/// 一次扫描到的原始 span 信息（还没补 id / 章节 / 引文）。
#[derive(Clone, Debug)]
struct SpanRaw {
    cid: String,
    open_start: usize,
    open_end: usize,
    close_start: usize,
    full_end: usize,
    tag: String,
    note: String,
    pin: bool,
}

/// 新建批注捕获到的目标。与参考页 `commentTarget()` 的几种模式一一对应。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CommentTarget {
    Selection {
        block: usize,
        a: usize,
        z: usize,
        text: String,
    },
    Caret {
        block: usize,
        pos: usize,
    },
    Info {
        reason: String,
    },
    Blocked {
        reason: String,
    },
    None {
        reason: String,
    },
}

impl CommentTarget {
    fn can_add(&self) -> bool {
        matches!(self, CommentTarget::Selection { .. } | CommentTarget::Caret { .. })
    }
}

/// 批注管理弹窗状态（随当前文档标签页保存，与其它弹窗一致）。
pub(crate) struct CommentManager {
    pub(crate) open: bool,
    pub(crate) input: String,
    pub(crate) target: CommentTarget,
    pub(crate) editing: Option<String>,
    pub(crate) edit_text: String,
    focus_id: Option<String>,
    focus_input: bool,
    focus_edit: bool,
    scroll_focus: bool,
    /// 每次打开 +1，用来重置列表滚动位置与输入框持久状态。
    open_seq: u64,
}

impl Default for CommentManager {
    fn default() -> Self {
        Self {
            open: false,
            input: String::new(),
            target: CommentTarget::None {
                reason: "请把光标放到正文段落、列表或标题中，再新建批注。".to_string(),
            },
            editing: None,
            edit_text: String::new(),
            focus_id: None,
            focus_input: false,
            focus_edit: false,
            scroll_focus: false,
            open_seq: 0,
        }
    }
}

enum CmAction {
    None,
    Close,
    Add,
    StartEdit(String),
    SaveEdit(String),
    CancelEdit,
    Delete(String),
    Jump(String),
}

static COMMENT_SEQ: AtomicU64 = AtomicU64::new(1);

fn new_comment_id() -> String {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let n = COMMENT_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("c-{:06x}-{:03x}", t & 0xffffff, n & 0xfff)
}

fn comment_block_supported(b: &Block) -> bool {
    matches!(
        b,
        Block::Heading { .. }
            | Block::Paragraph { .. }
            | Block::Quote { .. }
            | Block::ListItem { .. }
            | Block::Footnote { .. }
            | Block::Div { .. }
    )
}

fn chars_of(s: &str) -> Vec<char> {
    s.chars().collect()
}

/// 在字符数组里找第 `nth` 次（0 起、不重叠）出现的 `needle`。
fn find_nth_chars(hay: &[char], needle: &[char], nth: usize) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    let mut count = 0usize;
    let mut i = 0usize;
    while i + needle.len() <= hay.len() {
        if hay[i..i + needle.len()] == *needle {
            if count == nth {
                return Some(i);
            }
            count += 1;
            i += needle.len();
        } else {
            i += 1;
        }
    }
    None
}

fn starts_with_ci(chars: &[char], at: usize, pat: &str) -> bool {
    let mut i = at;
    for c in pat.chars() {
        if i >= chars.len() || !chars[i].eq_ignore_ascii_case(&c) {
            return false;
        }
        i += 1;
    }
    true
}

/// 从 `from`（开标签结束处）起找与之配对的 `</span>`，处理嵌套 span。
fn find_close_span(chars: &[char], from: usize) -> Option<(usize, usize)> {
    let mut depth = 1usize;
    let mut i = from;
    while i < chars.len() {
        if chars[i] != '<' {
            i += 1;
            continue;
        }
        if starts_with_ci(chars, i, "</span>") {
            depth -= 1;
            if depth == 0 {
                return Some((i, i + 7));
            }
            i += 7;
            continue;
        }
        if starts_with_ci(chars, i, "<span")
            && chars
                .get(i + 5)
                .is_some_and(|c| c.is_whitespace() || *c == '>')
        {
            depth += 1;
            while i < chars.len() && chars[i] != '>' {
                i += 1;
            }
            i = (i + 1).min(chars.len());
            continue;
        }
        i += 1;
    }
    None
}

/// 扫描一段块缓冲区里的所有批注 span（`data-note` 非空者）。
fn scan_spans(buf: &str) -> Vec<SpanRaw> {
    let chars = chars_of(buf);
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] != '<' {
            i += 1;
            continue;
        }
        let is_span = starts_with_ci(&chars, i, "<span")
            && chars
                .get(i + 5)
                .is_some_and(|c| c.is_whitespace() || *c == '>');
        if !is_span {
            i += 1;
            continue;
        }
        let Some(rel_gt) = chars[i..].iter().position(|c| *c == '>') else {
            break;
        };
        let open_end = i + rel_gt + 1;
        let tag: String = chars[i..open_end].iter().collect();
        let Some(note) = crate::html_style::tag_attr(&tag, "data-note")
            .map(|s| crate::html_style::unescape_attr(&s))
            .filter(|s| !s.trim().is_empty())
        else {
            i = open_end;
            continue;
        };
        let Some((close_start, full_end)) = find_close_span(&chars, open_end) else {
            i = open_end;
            continue;
        };
        let cid = crate::html_style::tag_attr(&tag, "data-cid")
            .map(|s| crate::html_style::unescape_attr(&s))
            .unwrap_or_default();
        let tag_label = crate::html_style::tag_attr(&tag, "data-tag")
            .map(|s| crate::html_style::unescape_attr(&s))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "批注".to_string());
        let pin = crate::html_style::tag_attr(&tag, "data-pin").is_some();
        out.push(SpanRaw {
            cid,
            open_start: i,
            open_end,
            close_start,
            full_end,
            tag: tag_label,
            note,
            pin,
        });
        i = full_end;
    }
    out
}

fn clean_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 行内 Markdown / HTML 转成所见纯文本。
fn visible_plain(s: &str) -> String {
    let inlines = crate::ast::parse_inline(s);
    crate::ast::inline_plain(&inlines)
}

fn truncate_chars(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        s.to_string()
    } else {
        let mut out: String = chars[..max.saturating_sub(1)].iter().collect();
        out.push('…');
        out
    }
}

/// 位置批注的引文：把块内所有批注标记替换成占位符后取上下文（对齐参考页
/// 从 `TreeWalker` 取前后文、遇到位置批注记 `〔批注〕` 的做法）。
fn pin_context(buf: &str, spans: &[SpanRaw], target_open: usize) -> String {
    let chars = chars_of(buf);
    let mut text = String::new();
    let mut cursor = 0usize;
    for sp in spans {
        if cursor < sp.open_start {
            let seg: String = chars[cursor..sp.open_start].iter().collect();
            text.push_str(&visible_plain(&seg));
        }
        if sp.open_start == target_open {
            text.push('\u{FFFC}');
        } else if !sp.pin {
            let inner: String = chars[sp.open_end..sp.close_start].iter().collect();
            text.push_str(&visible_plain(&inner));
        }
        cursor = sp.full_end.max(cursor);
    }
    if cursor < chars.len() {
        let tail: String = chars[cursor..].iter().collect();
        text.push_str(&visible_plain(&tail));
    }
    let flat = clean_ws(&text);
    let Some(pos) = flat.find('\u{FFFC}') else {
        return "（位置批注）".to_string();
    };
    let before = clean_ws(&flat[..pos]);
    let after = clean_ws(&flat[pos + '\u{FFFC}'.len_utf8()..]);
    let bchars: Vec<char> = before.chars().collect();
    let achars: Vec<char> = after.chars().collect();
    let b = if bchars.len() > 26 {
        format!("…{}", bchars[bchars.len() - 26..].iter().collect::<String>())
    } else {
        before
    };
    let a = if achars.len() > 32 {
        format!("{}…", achars[..32].iter().collect::<String>())
    } else {
        after
    };
    let out = format!("{b}〔批注〕{a}");
    let out = out.trim().to_string();
    if out.is_empty() || out == "〔批注〕" {
        "（位置批注）".to_string()
    } else {
        out
    }
}

fn section_for_block(doc: &crate::document::Document, block: usize) -> String {
    let mut title = "正文".to_string();
    for (i, b) in doc.blocks.iter().enumerate() {
        if i > block {
            break;
        }
        if let Block::Heading { content, .. } = b {
            let t = clean_ws(&crate::ast::inline_plain(content));
            if !t.is_empty() {
                title = t;
            }
        }
    }
    title
}

/// 扫当前文档的全部批注。按块顺序、块内出现顺序返回；缺 `data-cid` 的旧数据
/// 生成稳定的临时 id（不写回文档），保证列表编辑/删除能对上同一条。
fn collect_comments(doc: &crate::document::Document) -> Vec<CommentEntry> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (bi, b) in doc.blocks.iter().enumerate() {
        if !comment_block_supported(b) {
            continue;
        }
        let buf = crate::editor::block_buffer(b);
        let spans = scan_spans(&buf);
        if spans.is_empty() {
            continue;
        }
        let chars = chars_of(&buf);
        let section = section_for_block(doc, bi);
        for sp in &spans {
            let mut id = sp.cid.clone();
            if id.is_empty() || seen.contains(&id) {
                id = format!("legacy-{bi}-{}", sp.open_start);
                let mut k = 1usize;
                while seen.contains(&id) {
                    id = format!("legacy-{bi}-{}-{k}", sp.open_start);
                    k += 1;
                }
            }
            seen.insert(id.clone());
            let quote = if sp.pin {
                pin_context(&buf, &spans, sp.open_start)
            } else {
                let inner: String = chars[sp.open_end..sp.close_start].iter().collect();
                let q = clean_ws(&visible_plain(&inner));
                if q.is_empty() {
                    "（文字批注）".to_string()
                } else {
                    q
                }
            };
            out.push(CommentEntry {
                id,
                kind: if sp.pin {
                    CommentKind::Pin
                } else {
                    CommentKind::Quote
                },
                block: bi,
                open_start: sp.open_start,
                open_end: sp.open_end,
                full_end: sp.full_end,
                inner_start: sp.open_end,
                inner_end: sp.close_start,
                quote,
                note: sp.note.clone(),
                tag: sp.tag.clone(),
                section: section.clone(),
            });
        }
    }
    out
}

fn annotate_attr(v: &str) -> String {
    let mut out = String::with_capacity(v.len() + 8);
    for c in v.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#10;"),
            '\r' => {}
            _ => out.push(c),
        }
    }
    out
}

fn canonical_open_tag(id: &str, note: &str, tag: &str, pin: bool) -> String {
    let mut s = format!(
        "<span data-cid=\"{}\" data-note=\"{}\" data-tag=\"{}\"",
        annotate_attr(id),
        annotate_attr(note),
        annotate_attr(tag)
    );
    if pin {
        s.push_str(" data-pin=\"1\"");
    }
    s.push('>');
    s
}

/// 用 `new_buf` 写回某块的编辑缓冲，并同步编辑器的激活块/光标/选区状态。
fn write_block_buffer(
    doc: &mut crate::document::Document,
    block: usize,
    new_buf: &str,
    editor: &mut crate::editor::EditorState,
    caret_after: Option<usize>,
) {
    let Some(b) = doc.blocks.get(block) else {
        return;
    };
    let src = crate::editor::rebuild_source(b, new_buf);
    doc.record();
    doc.edit_block(block, &src);
    editor.active = block;
    editor.sel = None;
    editor.last_sel = None;
    editor.cross_sel = None;
    if let Some(pos) = caret_after {
        editor.last_cursor = pos;
    }
    editor.caret_req = caret_after.map(|pos| (block, pos));
    editor.focus_req = None;
}

impl MarkdApp {
    /// 「插入 → 批注」入口：捕获当前选区 / 光标位置并打开管理弹窗。
    pub(crate) fn open_comment_manager(&mut self) {
        let target = self.capture_comment_target();
        let focus_input = target.can_add();
        let open_seq = self.comment_dialog.open_seq.wrapping_add(1);
        self.comment_dialog = CommentManager {
            open: true,
            input: String::new(),
            target,
            editing: None,
            edit_text: String::new(),
            focus_id: None,
            focus_input,
            focus_edit: false,
            scroll_focus: false,
            open_seq,
        };
    }

    /// 点击正文里的批注文字 / 徽标：打开弹窗并聚焦这条批注（只读查看模式）。
    pub(crate) fn open_comment_manager_for(&mut self, id: String) {
        if id.trim().is_empty() {
            self.open_comment_manager();
            return;
        }
        let comments = collect_comments(&self.doc);
        if !comments.iter().any(|c| c.id == id) {
            self.open_comment_manager();
            return;
        }
        let open_seq = self.comment_dialog.open_seq.wrapping_add(1);
        self.comment_dialog = CommentManager {
            open: true,
            input: String::new(),
            target: CommentTarget::Info {
                reason: "正在查看已有批注；如需新建，请关闭窗口后在正文中选中文字，或将光标放到要批注的位置。"
                    .to_string(),
            },
            editing: None,
            edit_text: String::new(),
            focus_id: Some(id),
            focus_input: false,
            focus_edit: false,
            scroll_focus: true,
            open_seq,
        };
    }

    fn capture_comment_target(&self) -> CommentTarget {
        let doc = &self.doc;
        let st = &self.editor;

        // 1) 渲染态拖选（cross_sel）：只允许同一块内的非空选区。
        if let Some((s, sc, e, ec)) = st.cross_sel
            && (sc != ec || s != e)
        {
            if s != e {
                return CommentTarget::Blocked {
                    reason: "当前选区跨段落或包含块级元素，请在同一段内选中文字。".to_string(),
                };
            }
            let Some(b) = doc.blocks.get(s) else {
                return CommentTarget::None {
                    reason: "请把光标放到正文段落、列表或标题中，再新建批注。".to_string(),
                };
            };
            if !comment_block_supported(b) {
                return CommentTarget::Blocked {
                    reason: "该区域不支持添加批注，请回到正文文字中。".to_string(),
                };
            }
            let plain: Vec<char> = b.plain().chars().collect();
            let sc = sc.min(plain.len());
            let ec = ec.min(plain.len());
            if sc < ec {
                let seg: String = plain[sc..ec].iter().collect();
                let needle = chars_of(&seg);
                let prefix: String = plain[..sc].iter().collect();
                let nth = prefix.matches(&seg).count();
                let buf = crate::editor::block_buffer(b);
                let bchars = chars_of(&buf);
                let Some(a) = find_nth_chars(&bchars, &needle, nth)
                    .or_else(|| find_nth_chars(&bchars, &needle, 0))
                else {
                    return CommentTarget::Blocked {
                        reason: "该区域不支持添加批注，请回到正文文字中。".to_string(),
                    };
                };
                let z = a + needle.len();
                let spans = scan_spans(&buf);
                if spans.iter().any(|sp| sp.open_start < z && sp.full_end > a) {
                    return CommentTarget::Blocked {
                        reason: "选区包含了已有批注，请调整选区后再新建批注。".to_string(),
                    };
                }
                return CommentTarget::Selection {
                    block: s,
                    a,
                    z,
                    text: truncate_chars(&clean_ws(&seg), 80),
                };
            }
        }

        let active = st.active;
        let Some(b) = doc.blocks.get(active) else {
            return CommentTarget::None {
                reason: "请把光标放到正文段落、列表或标题中，再新建批注。".to_string(),
            };
        };

        // 2) 编辑态选区：优先 sel，其次最近一次有效选区 last_sel。
        let edit_sel = st
            .sel
            .filter(|(a, z)| z > a)
            .or_else(|| {
                st.last_sel
                    .filter(|(blk, a, z)| *blk == active && z > a)
                    .map(|(_, a, z)| (a, z))
            });
        if let Some((a, z)) = edit_sel {
            if !comment_block_supported(b) {
                return CommentTarget::Blocked {
                    reason: "该区域不支持添加批注，请回到正文文字中。".to_string(),
                };
            }
            let buf = crate::editor::block_buffer(b);
            let chars = chars_of(&buf);
            let a = a.min(chars.len());
            let z = z.min(chars.len());
            if a < z {
                let spans = scan_spans(&buf);
                if spans.iter().any(|sp| sp.open_start < z && sp.full_end > a) {
                    return CommentTarget::Blocked {
                        reason: "选区包含了已有批注，请调整选区后再新建批注。".to_string(),
                    };
                }
                let raw: String = chars[a..z].iter().collect();
                let text = clean_ws(&visible_plain(&raw));
                return CommentTarget::Selection {
                    block: active,
                    a,
                    z,
                    text: truncate_chars(&text, 80),
                };
            }
        }

        // 3) 光标位置：在支持批注的正文块里插位置批注。
        if !comment_block_supported(b) {
            return CommentTarget::None {
                reason: "请把光标放到正文段落、列表或标题中，再新建批注。".to_string(),
            };
        }
        let buf = crate::editor::block_buffer(b);
        let chars = chars_of(&buf);
        let pos = st.last_cursor.min(chars.len());
        let spans = scan_spans(&buf);
        if spans
            .iter()
            .any(|sp| pos > sp.open_start && pos < sp.full_end)
        {
            return CommentTarget::Blocked {
                reason: "光标位于已有批注中，请移动到正文中的其他位置。".to_string(),
            };
        }
        CommentTarget::Caret {
            block: active,
            pos,
        }
    }

    /// 根据当前目标重新捕获一次（新增批注后目标会变成新标记之后的插入点）。
    fn refresh_comment_target(&mut self) {
        let target = self.capture_comment_target();
        self.comment_dialog.target = target;
    }

    /// 在目标位置写入一条新批注。
    pub(crate) fn apply_new_comment(&mut self, ctx: &egui::Context) {
        let note = self.comment_dialog.input.trim().to_string();
        if note.is_empty() {
            self.notify(ctx, "请输入批注内容".to_string());
            if self.comment_dialog.target.can_add() {
                self.comment_dialog.focus_input = true;
            }
            return;
        }
        let id = new_comment_id();
        let target = self.comment_dialog.target.clone();
        let (block, new_buf, caret_after, inserted_at, removed) = match target {
            CommentTarget::Selection { block, a, z, .. } => {
                let Some(b) = self.doc.blocks.get(block) else {
                    self.notify(ctx, "批注插入失败，请重新选择文字位置".to_string());
                    return;
                };
                let buf = crate::editor::block_buffer(b);
                let chars = chars_of(&buf);
                let a = a.min(chars.len());
                let z = z.min(chars.len());
                if a >= z {
                    self.notify(ctx, "批注插入失败，请重新选择文字位置".to_string());
                    return;
                }
                let spans = scan_spans(&buf);
                if spans.iter().any(|sp| sp.open_start < z && sp.full_end > a) {
                    self.notify(ctx, "批注插入失败，请重新选择文字位置".to_string());
                    return;
                }
                let open = canonical_open_tag(&id, &note, "批注", false);
                let open_len = open.chars().count();
                let mut new_buf = String::new();
                new_buf.extend(chars[..a].iter());
                new_buf.push_str(&open);
                new_buf.extend(chars[a..z].iter());
                new_buf.push_str("</span>");
                new_buf.extend(chars[z..].iter());
                (block, new_buf, z + open_len + 7, a, 0usize)
            }
            CommentTarget::Caret { block, pos } => {
                let Some(b) = self.doc.blocks.get(block) else {
                    self.notify(ctx, "批注插入失败，请重新选择文字位置".to_string());
                    return;
                };
                let buf = crate::editor::block_buffer(b);
                let chars = chars_of(&buf);
                let pos = pos.min(chars.len());
                let spans = scan_spans(&buf);
                if spans
                    .iter()
                    .any(|sp| pos > sp.open_start && pos < sp.full_end)
                {
                    self.notify(ctx, "批注插入失败，请重新选择文字位置".to_string());
                    return;
                }
                let open = canonical_open_tag(&id, &note, "批注", true);
                let open_len = open.chars().count();
                let mut new_buf = String::new();
                new_buf.extend(chars[..pos].iter());
                new_buf.push_str(&open);
                new_buf.push_str("</span>");
                new_buf.extend(chars[pos..].iter());
                (block, new_buf, pos + open_len + 7, pos, 0usize)
            }
            _ => {
                self.notify(ctx, "请先在正文中选中文字，或将光标放到要批注的位置".to_string());
                return;
            }
        };
        let _ = (inserted_at, removed);
        write_block_buffer(
            &mut self.doc,
            block,
            &new_buf,
            &mut self.editor,
            Some(caret_after),
        );
        self.on_changed();
        self.comment_dialog.input.clear();
        self.comment_dialog.focus_id = Some(id);
        self.comment_dialog.scroll_focus = true;
        self.comment_dialog.editing = None;
        self.refresh_comment_target();
        self.comment_dialog.focus_input = true;
        self.notify(ctx, "批注已添加".to_string());
    }

    /// 就地修改一条批注的正文。
    pub(crate) fn apply_edit_comment(&mut self, ctx: &egui::Context, id: &str) {
        let note = self.comment_dialog.edit_text.trim().to_string();
        if note.is_empty() {
            self.notify(ctx, "批注内容不能为空".to_string());
            self.comment_dialog.focus_edit = true;
            return;
        }
        let entries = collect_comments(&self.doc);
        let Some(entry) = entries.into_iter().find(|c| c.id == id) else {
            self.comment_dialog.editing = None;
            return;
        };
        let Some(b) = self.doc.blocks.get(entry.block) else {
            self.comment_dialog.editing = None;
            return;
        };
        let buf = crate::editor::block_buffer(b);
        let chars = chars_of(&buf);
        let new_open = canonical_open_tag(
            &entry.id,
            &note,
            &entry.tag,
            entry.kind == CommentKind::Pin,
        );
        let old_len = entry.open_end.saturating_sub(entry.open_start);
        let new_len = new_open.chars().count();
        let mut new_buf = String::new();
        new_buf.extend(chars[..entry.open_start].iter());
        new_buf.push_str(&new_open);
        new_buf.extend(chars[entry.open_end..].iter());
        let caret_after = current_single_caret(&self.editor, entry.block);
        write_block_buffer(
            &mut self.doc,
            entry.block,
            &new_buf,
            &mut self.editor,
            caret_after,
        );
        shift_target_after_edit(
            &mut self.comment_dialog.target,
            entry.block,
            entry.open_end,
            new_len as isize - old_len as isize,
        );
        self.on_changed();
        self.comment_dialog.editing = None;
        self.comment_dialog.focus_edit = false;
        self.comment_dialog.focus_id = Some(id.to_string());
        self.comment_dialog.focus_input = false;
        self.notify(ctx, "批注已更新".to_string());
    }

    /// 删除一条批注：文字批注保留原文字（只剥掉标记），位置批注直接移除徽标。
    pub(crate) fn apply_delete_comment(&mut self, ctx: &egui::Context, id: &str) {
        let entries = collect_comments(&self.doc);
        let Some(entry) = entries.into_iter().find(|c| c.id == id) else {
            return;
        };
        let Some(b) = self.doc.blocks.get(entry.block) else {
            return;
        };
        let buf = crate::editor::block_buffer(b);
        let chars = chars_of(&buf);
        let mut new_buf = String::new();
        new_buf.extend(chars[..entry.open_start].iter());
        if entry.kind == CommentKind::Quote {
            new_buf.extend(chars[entry.inner_start..entry.inner_end].iter());
        }
        new_buf.extend(chars[entry.full_end..].iter());
        let new_len = new_buf.chars().count();
        let old_len = chars.len();
        let caret_after = current_single_caret(&self.editor, entry.block)
            .map(|p| p.min(new_len));
        write_block_buffer(
            &mut self.doc,
            entry.block,
            &new_buf,
            &mut self.editor,
            caret_after,
        );
        shift_target_after_edit(
            &mut self.comment_dialog.target,
            entry.block,
            entry.full_end,
            new_len as isize - old_len as isize,
        );
        if self.comment_dialog.editing.as_deref() == Some(id) {
            self.comment_dialog.editing = None;
            self.comment_dialog.focus_edit = false;
        }
        if self.comment_dialog.focus_id.as_deref() == Some(id) {
            self.comment_dialog.focus_id = None;
        }
        self.on_changed();
        self.notify(ctx, "批注已删除".to_string());
    }

    /// 点击批注卡片：关闭弹窗，跳到正文中对应的块并选中批注区间，便于一眼定位。
    fn jump_to_comment(&mut self, id: &str) {
        let entries = collect_comments(&self.doc);
        let Some(entry) = entries.into_iter().find(|c| c.id == id) else {
            self.comment_dialog.open = false;
            return;
        };
        self.comment_dialog.open = false;
        self.comment_dialog.editing = None;
        let (a, z) = match entry.kind {
            CommentKind::Quote => (entry.inner_start, entry.inner_end.max(entry.inner_start + 1)),
            CommentKind::Pin => (entry.open_start, entry.full_end),
        };
        self.editor.active = entry.block;
        self.editor.sel = Some((a, z));
        self.editor.last_sel = Some((entry.block, a, z));
        self.editor.cross_sel = None;
        self.editor.last_cursor = a;
        self.editor.scroll_req = Some(entry.block);
        self.editor.scroll_top = false;
        self.editor.focus_req = Some(entry.block);
        self.editor.caret_req = None;
        self.status = "已定位到批注".to_string();
    }
}

/// 当前编辑器中单一光标（没有选区）的位置；只在同块时返回。
fn current_single_caret(editor: &crate::editor::EditorState, block: usize) -> Option<usize> {
    if editor.active == block && editor.sel.is_none() && editor.cross_sel.is_none() {
        Some(editor.last_cursor)
    } else {
        None
    }
}

/// 某块的缓冲改写后，把弹窗里已捕获的目标位置同步平移（选区/光标都在同块时）。
fn shift_target_after_edit(
    target: &mut CommentTarget,
    block: usize,
    edit_end: usize,
    delta_chars: isize,
) {
    if delta_chars == 0 {
        return;
    }
    let shift = |v: usize| -> usize {
        if v >= edit_end {
            (v as isize + delta_chars).max(0) as usize
        } else {
            v
        }
    };
    match target {
        CommentTarget::Selection {
            block: tb,
            a,
            z,
            ..
        } if *tb == block => {
            *a = shift(*a);
            *z = shift(*z).max(*a);
        }
        CommentTarget::Caret { block: tb, pos } if *tb == block => {
            *pos = shift(*pos);
        }
        _ => {}
    }
}

// ============================== 绘制辅助 ==============================

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

fn bold_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("markd-bold".into()))
}

fn mono_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Proportional)
}

fn layout_text(
    painter: &egui::Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_w: f32,
    line_height: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = max_w.max(10.0);
    job.wrap.break_anywhere = true;
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: font,
            color,
            line_height: Some(line_height),
            ..Default::default()
        },
    );
    painter.layout_job(job)
}

fn layout_single(
    painter: &egui::Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.wrap = egui::text::TextWrapping {
        max_width: max_w.max(8.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    painter.layout_job(job)
}

/// 画一行不换行文字（返回实际宽高，便于横排接续）。
fn paint_single(
    painter: &egui::Painter,
    pos: egui::Pos2,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_w: f32,
) -> egui::Vec2 {
    let g = layout_single(painter, text, font, color, max_w);
    let size = g.size();
    painter.galley(pos, g, color);
    size
}

/// 把最多 `max_lines` 行的文本裁剪并以省略号收尾。
fn clamp_lines(
    painter: &egui::Painter,
    text: &str,
    size: f32,
    max_w: f32,
    line_height: f32,
    max_lines: usize,
) -> String {
    let fits = |s: &str| {
        layout_text(
            painter,
            s,
            mono_font(size),
            Color32::WHITE,
            max_w,
            line_height,
        )
        .rows
        .len()
            <= max_lines
    };
    if fits(text) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut n = chars.len();
    while n > 0 {
        n -= 1;
        let mut s: String = chars[..n].iter().collect();
        s.push('…');
        if fits(&s) {
            return s;
        }
    }
    "…".to_string()
}

fn paint_cm_icon(painter: &egui::Painter, rect: egui::Rect, kind: &str, color: Color32) {
    let p = |x: f32, y: f32| -> egui::Pos2 {
        egui::pos2(
            rect.left() + x * rect.width() / 24.0,
            rect.top() + y * rect.height() / 24.0,
        )
    };
    let stroke = egui::Stroke::new(1.65, color);
    let poly = |pts: Vec<egui::Pos2>| {
        painter.add(egui::Shape::line(pts, stroke));
    };
    match kind {
        "comment" => {
            poly(vec![
                p(21.0, 15.0),
                p(19.0, 17.0),
                p(7.0, 17.0),
                p(3.0, 21.0),
                p(3.0, 5.0),
                p(5.0, 3.0),
                p(19.0, 3.0),
                p(21.0, 5.0),
                p(21.0, 15.0),
            ]);
        }
        "text" => {
            poly(vec![p(4.0, 8.0), p(4.0, 4.0), p(8.0, 4.0)]);
            poly(vec![p(16.0, 4.0), p(20.0, 4.0), p(20.0, 8.0)]);
            poly(vec![p(20.0, 16.0), p(20.0, 20.0), p(16.0, 20.0)]);
            poly(vec![p(8.0, 20.0), p(4.0, 20.0), p(4.0, 16.0)]);
            poly(vec![p(8.0, 9.0), p(16.0, 9.0)]);
            poly(vec![p(8.0, 15.0), p(14.0, 15.0)]);
        }
        "caret" => {
            poly(vec![
                p(20.0, 14.0),
                p(18.0, 16.0),
                p(7.0, 16.0),
                p(4.0, 19.0),
                p(4.0, 5.0),
                p(6.0, 3.0),
                p(18.0, 3.0),
                p(20.0, 5.0),
                p(20.0, 14.0),
            ]);
            poly(vec![p(9.0, 10.0), p(15.0, 10.0)]);
        }
        "warn" => {
            painter.circle_stroke(p(12.0, 12.0), rect.width() * 9.5 / 24.0, stroke);
            poly(vec![p(12.0, 7.0), p(12.0, 13.0)]);
            painter.circle_filled(p(12.0, 17.0), 1.15, color);
        }
        "jump" => {
            poly(vec![p(7.0, 17.0), p(17.0, 7.0)]);
            poly(vec![p(8.0, 7.0), p(17.0, 7.0), p(17.0, 16.0)]);
        }
        "edit" => {
            poly(vec![
                p(4.0, 20.0),
                p(5.0, 15.0),
                p(16.0, 4.0),
                p(20.0, 8.0),
                p(9.0, 19.0),
                p(4.0, 20.0),
            ]);
            poly(vec![p(14.0, 6.0), p(18.0, 10.0)]);
        }
        "del" => {
            poly(vec![p(4.0, 7.0), p(20.0, 7.0)]);
            poly(vec![p(9.0, 7.0), p(9.0, 4.0), p(15.0, 4.0), p(15.0, 7.0)]);
            poly(vec![p(6.0, 7.0), p(7.0, 20.0), p(17.0, 20.0), p(18.0, 7.0)]);
            poly(vec![p(10.0, 11.0), p(10.0, 16.5)]);
            poly(vec![p(14.0, 11.0), p(14.0, 16.5)]);
        }
        "plus" => {
            poly(vec![p(12.0, 5.0), p(12.0, 19.0)]);
            poly(vec![p(5.0, 12.0), p(19.0, 12.0)]);
        }
        _ => {}
    }
}

/// 主按钮（渐变、圆角 10，37 高）或次按钮（描边、圆角 10/11）。
fn paint_action_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    label: &str,
    primary: bool,
    enabled: bool,
    pal: &ImPalette,
) -> egui::Response {
    let id = ui.make_persistent_id(("cm_btn", rect.left().to_bits(), rect.top().to_bits(), label));
    let resp = ui.interact(rect, id, Sense::click());
    let hovered = enabled && resp.hovered();
    // 鼠标悬停时上浮 1px（与 .btn:hover / :active 对齐）。
    let mut r = rect;
    if hovered {
        r = r.translate(egui::vec2(0.0, -1.0));
    }
    if resp.is_pointer_button_down_on() && enabled {
        let c = r.center();
        r = egui::Rect::from_center_size(c, r.size() * 0.97);
    }
    let p = ui.painter();
    if primary {
        let opacity = if enabled { 1.0 } else { 0.42 };
        let c0 = pal.primary.gamma_multiply(opacity);
        let c1 = pal.primary2.gamma_multiply(opacity);
        if enabled && hovered {
            paint_soft_shadow(p, r, 10, pal.glow, 6.0, 18.0);
        }
        paint_gradient_rounded(p, r, 10, c0, c1);
        let fg = Color32::WHITE.gamma_multiply(if enabled { 1.0 } else { 0.75 });
        if label == "添加批注" {
            let plus = egui::Rect::from_center_size(
                egui::pos2(r.left() + 29.0, r.center().y),
                egui::vec2(13.0, 13.0),
            );
            paint_cm_icon(p, plus, "plus", fg);
            p.text(
                egui::pos2(r.left() + 41.0, r.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                bold_font(12.0),
                fg,
            );
        } else {
            p.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                label,
                bold_font(12.0),
                fg,
            );
        }
    } else {
        let radius = 11u8;
        let base = if hovered {
            mix(pal.hover_bg, pal.card, 0.35)
        } else {
            pal.hover_bg
        };
        p.rect_filled(r, radius, base);
        let stroke_c = if hovered { pal.primary } else { pal.pill_line };
        paint_crisp_rounded_stroke(p, r, radius, 1.0, stroke_c);
        let color = if hovered { pal.primary } else { pal.ink_soft };
        p.text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            label,
            mono_font(12.0),
            color,
        );
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp.on_hover_cursor(egui::CursorIcon::NotAllowed)
    }
}

/// 卡片右上角的 23×23 图标按钮，悬停出圆角底与主题色图标。
fn paint_square_icon_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    key: (&str, &str),
    icon: &str,
    danger: bool,
    pal: &ImPalette,
) -> bool {
    let id = ui.make_persistent_id(key);
    let resp = ui.interact(rect, id, Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter();
    if hovered {
        let bg = if danger {
            Color32::from_rgba_unmultiplied(244, 63, 94, if pal.dark { 34 } else { 24 })
        } else {
            pal.pill
        };
        p.rect_filled(rect, 7.0, bg);
    }
    let color = if hovered {
        if danger {
            if pal.dark {
                Color32::from_rgb(251, 113, 133)
            } else {
                Color32::from_rgb(225, 29, 72)
            }
        } else {
            pal.primary
        }
    } else {
        pal.muted
    };
    let icon_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(14.0, 14.0));
    paint_cm_icon(p, icon_rect, icon, color);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// 定制圆角输入框：底/边由自绘负责，TextEdit 透明无边框；聚焦时套主题色光圈。
fn comment_textarea(
    ui: &mut egui::Ui,
    id: egui::Id,
    value: &mut String,
    hint: &str,
    width: f32,
    height: f32,
    pal: &ImPalette,
    font_size: f32,
    rows: usize,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
    let radius = 11u8;
    let p = ui.painter();
    p.rect_filled(rect, radius, pal.hover_bg);
    paint_crisp_rounded_stroke(p, rect, radius, 1.0, pal.pill_line);
    let inner = rect.shrink2(egui::vec2(10.0, 9.0));
    let child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(inner)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    let mut child = child;
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    let text_color = pal.ink;
    let hint_color = pal.muted;
    let resp = child.add(
        egui::TextEdit::multiline(value)
            .id(id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::same(0))
            .desired_width(inner.width())
            .desired_rows(rows)
            .font(mono_font(font_size))
            .text_color(text_color)
            .hint_text(egui::RichText::new(hint).color(hint_color).font(mono_font(font_size))),
    );
    let focus = resp.has_focus();
    let p = ui.painter();
    if focus {
        paint_crisp_rounded_stroke(p, rect, radius, 1.5, pal.primary);
        paint_crisp_rounded_stroke(p, rect.expand(3.0), radius + 3, 2.0, pal.glow);
    }
    resp
}

impl MarkdApp {
    /// 批注管理弹窗（每次打开/刷新时 `comments` 都是按当前文档重新扫描的）。
    pub(crate) fn comment_manager_modal(&mut self, ctx: &egui::Context) {
        if !self.comment_dialog.open {
            return;
        }
        let dark = self.theme.kind.is_dark();
        let pal = ImPalette::new(dark);
        let comments = collect_comments(&self.doc);
        let mut action = CmAction::None;

        let modal = egui::Modal::new(egui::Id::unique("markd_comment_modal"))
            .backdrop_color(pal.mask)
            .frame(
                egui::Frame::new()
                    .fill(pal.card)
                    .stroke(egui::Stroke::new(1.0, pal.card_border))
                    .corner_radius(egui::CornerRadius::same(20))
                    .inner_margin(egui::Margin {
                        left: 24,
                        right: 24,
                        top: 22,
                        bottom: 18,
                    })
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 34],
                        blur: 86,
                        spread: 0,
                        color: if dark {
                            Color32::from_black_alpha(170)
                        } else {
                            Color32::from_rgba_unmultiplied(30, 40, 100, 72)
                        },
                    }),
            )
            .show(ctx, |ui| {
                ui.set_width(BODY_W);
                self.comment_modal_ui(ui, &pal, &comments, &mut action);
            });

        if modal.backdrop_response.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            action = CmAction::Close;
        }

        match action {
            CmAction::None => {}
            CmAction::Close => {
                self.comment_dialog.open = false;
                self.comment_dialog.editing = None;
                self.comment_dialog.focus_edit = false;
            }
            CmAction::Add => self.apply_new_comment(ctx),
            CmAction::StartEdit(id) => {
                let comments = collect_comments(&self.doc);
                if let Some(c) = comments.iter().find(|c| c.id == id) {
                    self.comment_dialog.editing = Some(id);
                    self.comment_dialog.edit_text = c.note.clone();
                    self.comment_dialog.focus_edit = true;
                    self.comment_dialog.focus_id = Some(c.id.clone());
                }
            }
            CmAction::SaveEdit(id) => {
                let id2 = id.clone();
                self.apply_edit_comment(ctx, &id2);
            }
            CmAction::CancelEdit => {
                self.comment_dialog.editing = None;
                self.comment_dialog.edit_text.clear();
                self.comment_dialog.focus_edit = false;
            }
            CmAction::Delete(id) => self.apply_delete_comment(ctx, &id),
            CmAction::Jump(id) => self.jump_to_comment(&id),
        }
    }

    fn comment_modal_ui(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ImPalette,
        comments: &[CommentEntry],
        action: &mut CmAction,
    ) {
        // 头部：38 图标 + 标题 + 副标题 + 右上角关闭钮。
        let (head, _) = ui.allocate_exact_size(egui::vec2(BODY_W, 38.0), Sense::hover());
        {
            let p = ui.painter();
            let icon = egui::Rect::from_min_size(head.left_top(), egui::vec2(38.0, 38.0));
            paint_soft_shadow(p, icon, 12, pal.glow, 6.0, 18.0);
            paint_gradient_rounded(p, icon, 12, pal.primary, pal.primary2);
            let glyph = egui::Rect::from_center_size(icon.center(), egui::vec2(19.0, 19.0));
            paint_cm_icon(p, glyph, "comment", Color32::WHITE);
            paint_single(
                p,
                egui::pos2(icon.right() + 11.0, head.top() + 1.0),
                "批注",
                bold_font(16.0),
                pal.ink,
                200.0,
            );
            paint_single(
                p,
                egui::pos2(icon.right() + 11.0, head.top() + 21.0),
                "查看当前文档的全部批注，或为选中文字与光标位置添加新批注。",
                mono_font(12.0),
                pal.muted,
                BODY_W - 60.0,
            );
        }
        let close_rect = egui::Rect::from_min_size(
            egui::pos2(head.right() - 20.0, head.top() - 8.0),
            egui::vec2(30.0, 30.0),
        );
        let close_id = ui.make_persistent_id("cm_modal_close");
        let close_resp = ui.interact(close_rect, close_id, Sense::click());
        paint_close_button(
            ui.painter(),
            close_rect,
            pal,
            close_resp.hovered(),
        );
        if close_resp.clicked() {
            *action = CmAction::Close;
        }

        ui.add_space(16.0);

        // 主体两列：左列表 410，右新建面板 248。
        let (cols, _) = ui.allocate_exact_size(egui::vec2(BODY_W, BODY_H), Sense::hover());
        let list_rect = egui::Rect::from_min_size(cols.left_top(), egui::vec2(LIST_W, BODY_H));
        let panel_rect = egui::Rect::from_min_size(
            egui::pos2(list_rect.right() + COL_GAP, cols.top()),
            egui::vec2(PANEL_W, BODY_H),
        );
        self.comment_list_ui(ui, list_rect, pal, comments, action);
        self.comment_new_panel_ui(ui, panel_rect, pal, action);

        ui.add_space(18.0);
        // 底部：顶部分隔线 + 左侧定位提示 + 右侧「关闭」。
        let y0 = ui.cursor().top();
        ui.painter().line_segment(
            [
                egui::pos2(cols.left(), y0),
                egui::pos2(cols.right(), y0),
            ],
            egui::Stroke::new(1.0, pal.line),
        );
        ui.add_space(14.0);
        let (foot, _) = ui.allocate_exact_size(egui::vec2(BODY_W, 36.0), Sense::hover());
        {
            let p = ui.painter();
            p.text(
                egui::pos2(foot.left(), foot.center().y),
                egui::Align2::LEFT_CENTER,
                "点击批注卡片可定位到正文位置",
                mono_font(11.0),
                pal.muted,
            );
        }
        let close_btn = egui::Rect::from_min_size(
            egui::pos2(foot.right() - 62.0, foot.top()),
            egui::vec2(62.0, 36.0),
        );
        let clicked = paint_action_button(ui, close_btn, "关闭", false, true, pal).clicked();
        if clicked {
            *action = CmAction::Close;
        }
    }

    fn comment_list_ui(
        &mut self,
        parent: &mut egui::Ui,
        list_rect: egui::Rect,
        pal: &ImPalette,
        comments: &[CommentEntry],
        action: &mut CmAction,
    ) {
        let count_text = if comments.is_empty() {
            "暂无批注".to_string()
        } else {
            format!("共 {} 条", comments.len())
        };
        let count_w = (count_text.chars().count() as f32 * 10.5 + 18.0).max(42.0);
        let head_y = list_rect.top();
        let h = 20.0;
        {
            let p = parent.painter();
            let title_pos = egui::pos2(list_rect.left() + 2.0, head_y + h * 0.5);
            let ts = p.text(
                title_pos,
                egui::Align2::LEFT_CENTER,
                "文档批注",
                bold_font(12.5),
                pal.ink,
            );
            // p.text 返回 Rect，使用宽度放下数量胶囊。
            let pill = egui::Rect::from_min_size(
                egui::pos2(list_rect.left() + 2.0 + ts.width() + 8.0, head_y),
                egui::vec2(count_w, h),
            );
            p.rect_filled(pill, 10.0, pal.pill);
            paint_crisp_rounded_stroke(p, pill, 10, 1.0, pal.pill_line);
            p.text(
                pill.center(),
                egui::Align2::CENTER_CENTER,
                &count_text,
                bold_font(10.5),
                if comments.is_empty() {
                    pal.muted
                } else {
                    pal.ink_soft
                },
            );
        }
        let outer = egui::Rect::from_min_size(
            egui::pos2(list_rect.left(), list_rect.top() + 28.0),
            egui::vec2(LIST_W, BODY_H - 28.0),
        );
        parent.painter().rect_filled(outer, 15.0, pal.pill);
        paint_crisp_rounded_stroke(parent.painter(), outer, 15, 1.0, pal.line);

        if comments.is_empty() {
            let p = parent.painter();
            let cx = outer.center().x;
            let icon = egui::Rect::from_center_size(
                egui::pos2(cx, outer.top() + 96.0),
                egui::vec2(44.0, 44.0),
            );
            paint_gradient_rounded(
                p,
                icon,
                14,
                mix(pal.card, pal.primary, 0.14),
                mix(pal.card, pal.primary2, 0.12),
            );
            paint_crisp_rounded_stroke(p, icon, 14, 1.0, mix(pal.line, pal.primary, 0.16));
            paint_cm_icon(
                p,
                egui::Rect::from_center_size(icon.center(), egui::vec2(21.0, 21.0)),
                "comment",
                pal.primary,
            );
            p.text(
                egui::pos2(cx, icon.bottom() + 17.0),
                egui::Align2::CENTER_CENTER,
                "还没有批注",
                bold_font(12.5),
                pal.ink,
            );
            let g = layout_text(
                p,
                "选中正文中的一段文字，或把光标放到想批注的位置，在右侧写下第一条批注。",
                mono_font(10.5),
                pal.muted,
                (LIST_W - 80.0).max(120.0),
                17.85,
            );
            let gsize = g.size();
            p.galley(
                egui::pos2(cx - gsize.x * 0.5, icon.bottom() + 34.0),
                g,
                pal.muted,
            );
            return;
        }

        // 滚动列表：外层内边距 8，卡片之间 8px 间距。
        let inner = outer.shrink(8.0);
        let mut child = parent.new_child(
            egui::UiBuilder::new()
                .id_salt(("cm_list_scroll", self.comment_dialog.open_seq))
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(inner.intersect(parent.clip_rect()));
        let editing = self.comment_dialog.editing.clone();
        let focus_id = self.comment_dialog.focus_id.clone();
        let scroll_focus = self.comment_dialog.scroll_focus;
        let mut need_clear_scroll = false;
        egui::ScrollArea::vertical()
            .id_salt(("cm_scroll", self.comment_dialog.open_seq))
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, entry) in comments.iter().enumerate() {
                    let selected = focus_id.as_deref() == Some(entry.id.as_str());
                    let is_editing = editing.as_deref() == Some(entry.id.as_str());
                    let inner_action = self.comment_card_ui(
                        ui,
                        entry,
                        i,
                        is_editing,
                        pal,
                        action,
                    );
                    if let Some(rect) = inner_action.rect
                        && selected
                        && scroll_focus
                    {
                        ui.scroll_to_rect(rect, Some(egui::Align::Center));
                        need_clear_scroll = true;
                    }
                    if matches!(&inner_action.action, CmAction::None) {}
                    if i + 1 < comments.len() {
                        ui.add_space(8.0);
                    }
                }
            });
        if need_clear_scroll {
            self.comment_dialog.scroll_focus = false;
        }
    }

    /// 画一张批注卡片；返回卡片矩形与卡片内产生的动作（跳转/编辑/删除）。
    fn comment_card_ui(
        &mut self,
        ui: &mut egui::Ui,
        entry: &CommentEntry,
        index: usize,
        editing: bool,
        pal: &ImPalette,
        outer_action: &mut CmAction,
    ) -> CardRenderResult {
        let avail_w = ui.available_width().max(160.0);
        let card_w = (avail_w - 2.0).max(150.0);
        let content_w = card_w - 22.0;
        let focus_id = self.comment_dialog.focus_id.clone();
        let selected = focus_id.as_deref() == Some(entry.id.as_str());

        let mut inner_action = CmAction::None;
        let frame = egui::Frame::new()
            .fill(pal.hover_bg)
            .corner_radius(12)
            .inner_margin(egui::Margin {
                left: 11,
                right: 11,
                top: 10,
                bottom: 11,
            })
            .stroke(egui::Stroke::new(1.0, pal.pill_line));
        let frame_resp = frame.show(ui, |ui| {
            ui.set_width(content_w.max(120.0));
            ui.spacing_mut().item_spacing.y = 0.0;

            // 卡片头：序号徽标 + 类型 + 所在章节 + 三个操作按钮。
            let (head, _) =
                ui.allocate_exact_size(egui::vec2(content_w.max(120.0), 23.0), Sense::hover());
            let p = ui.painter();
            let badge = egui::Rect::from_min_size(
                egui::pos2(head.left(), head.center().y - 9.5),
                egui::vec2(19.0, 19.0),
            );
            let (yb, yb_border, yb_ink) = if pal.dark {
                (
                    Color32::from_rgba_unmultiplied(250, 204, 21, 28),
                    Color32::from_rgba_unmultiplied(250, 204, 21, 60),
                    Color32::from_rgb(253, 224, 71),
                )
            } else {
                (
                    Color32::from_rgba_unmultiplied(250, 204, 21, 46),
                    Color32::from_rgba_unmultiplied(202, 138, 4, 68),
                    Color32::from_rgb(133, 77, 14),
                )
            };
            p.rect_filled(badge, 6.0, yb);
            paint_crisp_rounded_stroke(p, badge, 6, 1.0, yb_border);
            p.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                format!("{}", index + 1),
                bold_font(10.0),
                yb_ink,
            );
            let kind_text = match entry.kind {
                CommentKind::Pin => "位置批注",
                CommentKind::Quote => "文字批注",
            };
            let kind_pos = egui::pos2(badge.right() + 6.0, head.center().y);
            let ks = paint_single(p, kind_pos, kind_text, bold_font(10.0), pal.ink_soft, 80.0);
            let actions_w = 71.0;
            let sec_x = kind_pos.x + ks.x + 7.0;
            let sec_max = (head.right() - actions_w - 6.0 - sec_x).max(10.0);
            paint_single(
                p,
                egui::pos2(sec_x, head.center().y),
                &entry.section,
                mono_font(10.0),
                pal.muted,
                sec_max,
            );
            let btn_top = head.center().y - 11.5;
            let bx = head.right() - actions_w;
            let jump_rect = egui::Rect::from_min_size(egui::pos2(bx, btn_top), egui::vec2(23.0, 23.0));
            let edit_rect =
                egui::Rect::from_min_size(egui::pos2(bx + 24.0, btn_top), egui::vec2(23.0, 23.0));
            let del_rect =
                egui::Rect::from_min_size(egui::pos2(bx + 48.0, btn_top), egui::vec2(23.0, 23.0));
            let jump_clicked = paint_square_icon_button(
                ui,
                jump_rect,
                ("cm_jump", entry.id.as_str()),
                "jump",
                false,
                pal,
            );
            let edit_clicked = paint_square_icon_button(
                ui,
                edit_rect,
                ("cm_edit_btn", entry.id.as_str()),
                "edit",
                false,
                pal,
            );
            let del_clicked = paint_square_icon_button(
                ui,
                del_rect,
                ("cm_del_btn", entry.id.as_str()),
                "del",
                true,
                pal,
            );
            if jump_clicked {
                inner_action = CmAction::Jump(entry.id.clone());
            } else if edit_clicked {
                inner_action = CmAction::StartEdit(entry.id.clone());
            } else if del_clicked {
                inner_action = CmAction::Delete(entry.id.clone());
            }

            if editing {
                ui.add_space(8.0);
                let edit_id = ui.make_persistent_id(("cm_edit_area", entry.id.as_str()));
                let focus_edit = self.comment_dialog.focus_edit;
                let resp = comment_textarea(
                    ui,
                    edit_id,
                    &mut self.comment_dialog.edit_text,
                    "写下你的批注内容…",
                    content_w.max(120.0),
                    74.0,
                    pal,
                    11.5,
                    3,
                );
                if focus_edit {
                    resp.request_focus();
                    self.comment_dialog.focus_edit = false;
                }
                let save_key = resp.has_focus()
                    && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
                ui.add_space(8.0);
                let (row, _) = ui.allocate_exact_size(
                    egui::vec2(content_w.max(120.0), 27.0),
                    Sense::hover(),
                );
                let save_rect = egui::Rect::from_min_size(
                    egui::pos2(row.right() - 56.0, row.top()),
                    egui::vec2(56.0, 27.0),
                );
                let cancel_rect = egui::Rect::from_min_size(
                    egui::pos2(save_rect.left() - 8.0 - 52.0, row.top()),
                    egui::vec2(52.0, 27.0),
                );
                let cancel = paint_action_button(ui, cancel_rect, "取消", false, true, pal).clicked();
                let save =
                    paint_action_button(ui, save_rect, "保存", true, true, pal).clicked();
                if save || save_key {
                    inner_action = CmAction::SaveEdit(entry.id.clone());
                } else if cancel {
                    inner_action = CmAction::CancelEdit;
                }
            } else {
                ui.add_space(8.0);
                // 引文块：文字批注用黄色左边线 + 淡黄底；位置批注用主题色系。
                let (bar, bg, txt) = match entry.kind {
                    CommentKind::Quote => {
                        if pal.dark {
                            (
                                Color32::from_rgb(250, 204, 21),
                                Color32::from_rgba_unmultiplied(250, 204, 21, 22),
                                Color32::from_rgba_unmultiplied(253, 230, 138, 255),
                            )
                        } else {
                            (
                                Color32::from_rgb(234, 179, 8),
                                Color32::from_rgba_unmultiplied(250, 204, 21, 33),
                                Color32::from_rgb(124, 90, 18),
                            )
                        }
                    }
                    CommentKind::Pin => (
                        pal.primary,
                        Color32::from_rgba_unmultiplied(
                            pal.primary.r(),
                            pal.primary.g(),
                            pal.primary.b(),
                            if pal.dark { 22 } else { 14 },
                        ),
                        pal.ink_soft,
                    ),
                };
                let qw = (content_w - 16.0).max(60.0);
                let q = clamp_lines(ui.painter(), &entry.quote, 11.0, qw, 17.6, 2);
                let g = layout_text(
                    ui.painter(),
                    &q,
                    mono_font(11.0),
                    txt,
                    qw,
                    17.6,
                );
                let qh = g.size().y + 10.0;
                let (qrect, _) = ui.allocate_exact_size(
                    egui::vec2(content_w.max(120.0), qh),
                    Sense::hover(),
                );
                let p = ui.painter();
                p.rect_filled(
                    qrect,
                    egui::CornerRadius {
                        nw: 0,
                        sw: 0,
                        ne: 6,
                        se: 6,
                    },
                    bg,
                );
                p.rect_filled(
                    egui::Rect::from_min_size(qrect.left_top(), egui::vec2(2.0, qrect.height())),
                    0.0,
                    bar,
                );
                p.galley(
                    egui::pos2(qrect.left() + 8.0, qrect.top() + 5.0),
                    g,
                    txt,
                );

                ui.add_space(7.0);
                let tw = content_w.max(120.0);
                let tg = layout_text(
                    ui.painter(),
                    &entry.note,
                    mono_font(12.0),
                    pal.ink,
                    tw,
                    19.8,
                );
                let tsize = tg.size();
                let (trect, _) = ui.allocate_exact_size(
                    egui::vec2(tw, tsize.y.max(18.0)),
                    Sense::hover(),
                );
                ui.painter().galley(trect.left_top(), tg, pal.ink);
            }
        });

        let rect = frame_resp.response.rect;
        // 悬停 / 选中态：覆盖一层强调色描边与柔和光圈。
        let pointer = ui.ctx().pointer_hover_pos();
        let hovered = pointer.is_some_and(|p| rect.contains(p))
            && ui.rect_contains_pointer(rect);
        let p = ui.painter();
        if selected {
            paint_crisp_rounded_stroke(p, rect, 12, 1.5, pal.primary.gamma_multiply(0.85));
            paint_crisp_rounded_stroke(p, rect.expand(2.0), 14, 2.2, pal.glow);
        } else if hovered && !editing {
            paint_crisp_rounded_stroke(p, rect, 12, 1.2, pal.primary.gamma_multiply(0.55));
        }

        if matches!(inner_action, CmAction::None) {
            let clicked = ui.input(|i| i.pointer.primary_clicked());
            let inside = ui
                .ctx()
                .pointer_interact_pos()
                .is_some_and(|p| rect.contains(p))
                && ui.rect_contains_pointer(rect);
            if !editing && clicked && inside {
                inner_action = CmAction::Jump(entry.id.clone());
            }
        }
        if !matches!(inner_action, CmAction::None) {
            *outer_action = inner_action;
        }
        CardRenderResult {
            rect: Some(rect),
            action: CmAction::None,
        }
    }
}

struct CardRenderResult {
    rect: Option<egui::Rect>,
    action: CmAction,
}

impl MarkdApp {
    fn comment_new_panel_ui(
        &mut self,
        parent: &mut egui::Ui,
        rect: egui::Rect,
        pal: &ImPalette,
        action: &mut CmAction,
    ) {
        let p = parent.painter();
        paint_gradient_rounded(
            p,
            rect,
            15,
            mix(pal.card, pal.primary, if pal.dark { 0.08 } else { 0.04 }),
            pal.card,
        );
        paint_crisp_rounded_stroke(p, rect, 15, 1.0, pal.line);

        let content = rect.shrink(12.0);
        let mut child = parent.new_child(
            egui::UiBuilder::new()
                .id_salt(("cm_new_panel", self.comment_dialog.open_seq))
                .max_rect(content)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(content.intersect(parent.clip_rect()));
        child.spacing_mut().item_spacing.y = 0.0;

        // 面板标题：新建批注 + NEW COMMENT。
        let (head, _) =
            child.allocate_exact_size(egui::vec2(content.width(), 16.0), Sense::hover());
        {
            let p = child.painter();
            p.text(
                egui::pos2(head.left(), head.center().y),
                egui::Align2::LEFT_CENTER,
                "新建批注",
                bold_font(12.5),
                pal.ink,
            );
            p.text(
                egui::pos2(head.right(), head.center().y),
                egui::Align2::RIGHT_CENTER,
                "NEW COMMENT",
                bold_font(9.5),
                pal.muted,
            );
        }
        child.add_space(9.0);

        // 目标提示卡：选中文字 / 光标位置 / 已有批注 / 不可添加。
        let target = self.comment_dialog.target.clone();
        let (title, body, tone, icon) = match &target {
            CommentTarget::Selection { text, .. } => (
                "批注选中文字".to_string(),
                format!("“{}”", text),
                1u8,
                "text",
            ),
            CommentTarget::Caret { .. } => (
                "在光标位置添加批注".to_string(),
                "将在光标处插入一个批注标记，点击标记可再次查看。".to_string(),
                0u8,
                "caret",
            ),
            CommentTarget::Info { reason } => (
                "正在查看已有批注".to_string(),
                reason.clone(),
                0u8,
                "caret",
            ),
            CommentTarget::Blocked { reason } => (
                "此位置暂不能添加批注".to_string(),
                reason.clone(),
                2u8,
                "warn",
            ),
            CommentTarget::None { reason } => (
                "未检测到可批注位置".to_string(),
                reason.clone(),
                2u8,
                "warn",
            ),
        };
        let inner_w = content.width();
        let text_w = (inner_w - 18.0 - 25.0 - 8.0).max(60.0);
        let body_clamped = clamp_lines(child.painter(), &body, 10.5, text_w, 16.3, 2);
        let body_g = layout_text(
            child.painter(),
            &body_clamped,
            mono_font(10.5),
            if tone == 1 { pal.ink_soft } else { pal.muted },
            text_w,
            16.3,
        );
        let body_h = body_g.size().y;
        let inner_h = (25.0_f32).max(14.0 + 3.0 + body_h);
        let box_h = inner_h + 18.0;
        let (tbox, _) =
            child.allocate_exact_size(egui::vec2(inner_w, box_h), Sense::hover());
        {
            let p = child.painter();
            let (bg, border, icon_color, title_color) = match tone {
                2 => {
                    if pal.dark {
                        (
                            Color32::from_rgba_unmultiplied(245, 158, 11, 20),
                            Color32::from_rgba_unmultiplied(217, 119, 6, 82),
                            Color32::from_rgb(251, 191, 36),
                            pal.ink,
                        )
                    } else {
                        (
                            Color32::from_rgba_unmultiplied(245, 158, 11, 20),
                            Color32::from_rgba_unmultiplied(217, 119, 6, 82),
                            Color32::from_rgb(217, 119, 6),
                            pal.ink,
                        )
                    }
                }
                1 => (
                    mix(pal.pill, pal.primary, 0.05),
                    mix(pal.line, pal.primary, 0.24),
                    pal.primary,
                    pal.ink,
                ),
                _ => (pal.pill, pal.line, pal.primary, pal.ink),
            };
            p.rect_filled(tbox, 11.0, bg);
            paint_crisp_rounded_stroke(p, tbox, 11, 1.0, border);
            let ibox = egui::Rect::from_min_size(
                egui::pos2(tbox.left() + 9.0, tbox.top() + 9.0),
                egui::vec2(25.0, 25.0),
            );
            if tone == 2 {
                let ibg = if pal.dark {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 15)
                } else {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 140)
                };
                p.rect_filled(ibox, 8.0, ibg);
            } else {
                p.rect_filled(ibox, 8.0, pal.card);
                paint_crisp_rounded_stroke(p, ibox, 8, 1.0, pal.line);
            }
            paint_cm_icon(
                p,
                egui::Rect::from_center_size(ibox.center(), egui::vec2(14.0, 14.0)),
                icon,
                icon_color,
            );
            let tx = ibox.right() + 8.0;
            let ty = tbox.top() + 9.0;
            paint_single(
                p,
                egui::pos2(tx, ty),
                &title,
                bold_font(11.5),
                title_color,
                text_w,
            );
            p.galley(egui::pos2(tx, ty + 17.0), body_g, pal.ink_soft);
        }
        child.add_space(9.0);

        // 批注输入框。
        let input_id = parent.make_persistent_id(("cm_new_input", self.comment_dialog.open_seq));
        let focus_input = self.comment_dialog.focus_input;
        let resp = comment_textarea(
            &mut child,
            input_id,
            &mut self.comment_dialog.input,
            "写下你的批注内容…",
            inner_w,
            98.0,
            pal,
            12.0,
            4,
        );
        if focus_input {
            resp.request_focus();
            self.comment_dialog.focus_input = false;
        }
        let submit_key = resp.has_focus()
            && child.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
        child.add_space(9.0);

        // 渐变主按钮：目标不可用时置灰。
        let enabled = target.can_add();
        let (brect, _) =
            child.allocate_exact_size(egui::vec2(inner_w, 37.0), Sense::hover());
        let clicked = paint_action_button(&mut child, brect, "添加批注", true, enabled, pal).clicked();
        if (clicked || submit_key) && enabled {
            *action = CmAction::Add;
        }
        child.add_space(7.0);

        let hint = "支持对选中文字批注，或在光标位置插入批注标记；Ctrl / ⌘ + Enter 快速添加。";
        let hint_g = layout_text(
            child.painter(),
            hint,
            mono_font(10.0),
            pal.muted,
            inner_w,
            16.0,
        );
        let hsize = hint_g.size();
        let (hrect, _) =
            child.allocate_exact_size(egui::vec2(inner_w, hsize.y.max(14.0)), Sense::hover());
        child.painter().galley(hrect.left_top(), hint_g, pal.muted);
    }
}
