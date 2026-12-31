//! Author: aurelianus <aurelianus@126.com>

//! 导出：把 AST 渲染成自包含的 HTML（可用浏览器打印为 PDF）。

use markd_core_ast::ast::{self, Align, Block, CalloutKind, DiagramKind, Inline};
use markd_core_ast::code_mask::{MaskOptions as CodeMaskOptions, masked_display_text};
use std::path::{Path, PathBuf};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// 标签的 CSS 颜色类：预设用 id，无背景用 `none`，自定义色直接写 `wiki-custom`（颜色走 inline style）。
fn wiki_class(spec: Option<&str>) -> (String, String) {
    match spec {
        None => ("tag-violet".to_string(), String::new()),
        Some(s) if s == "none" => ("tag-none".to_string(), String::new()),
        Some(s) if s.starts_with('#') => {
            let ink = ast::parse_hex_rgb(s)
                .map(|[r, g, b]| {
                    let l = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
                    if l > 0.62 { "#111827" } else { "#ffffff" }
                })
                .unwrap_or("#ffffff");
            (
                "tag-custom".to_string(),
                format!(" style=\"--tag-bg:{s};--tag-ink:{ink}\""),
            )
        }
        Some(s) => (format!("tag-{s}"), String::new()),
    }
}

/// 单个行内元素对应的「所见文本」字符数（与 `ast::inline_plain` 一致）。
fn inline_plain_len(i: &Inline) -> usize {
    match i {
        Inline::Text(t) | Inline::Code(t) | Inline::CodeChip { text: t, .. } | Inline::Math(t) => {
            t.chars().count()
        }
        Inline::Wiki(raw) => ast::wiki_visible_len(raw),
        Inline::Strong(v)
        | Inline::Emph(v)
        | Inline::Strike(v)
        | Inline::Highlight(v)
        | Inline::Sup(v)
        | Inline::Sub(v)
        | Inline::Link { label: v, .. } => v.iter().map(inline_plain_len).sum(),
        Inline::Underline { content, .. } => content.iter().map(inline_plain_len).sum(),
        Inline::Image { alt, .. } => alt.chars().count(),
        Inline::Footnote(id) => id.chars().count(),
        Inline::Span { content, .. } => content.iter().map(inline_plain_len).sum(),
        Inline::Anchor(_) => 0,
        Inline::Break => 1,
    }
}

fn slice_chars(s: &str, a: usize, b: usize) -> &str {
    let cs: Vec<(usize, char)> = s.char_indices().collect();
    let start = cs.get(a).map(|(i, _)| *i).unwrap_or(s.len());
    let end = if b >= cs.len() { s.len() } else { cs[b].0 };
    if start >= end { "" } else { &s[start..end] }
}

/// 只输出所见文本 [start, end) 区间的行内 HTML，并尽量保留包裹其外的格式标签
/// （加粗/斜体/链接等），供「块内选中一部分」的富文本复制使用。
fn inline_html_range(v: &[Inline], start: usize, end: usize) -> String {
    let mut out = String::new();
    let mut pos = 0usize;
    for i in v {
        let len = inline_plain_len(i);
        let ipos = pos;
        pos += len;
        if pos <= start {
            continue;
        }
        if ipos >= end {
            break;
        }
        let local_lo = start.saturating_sub(ipos);
        let local_hi = (end - ipos).min(len);
        match i {
            Inline::Anchor(tag) => out.push_str(tag),
            Inline::Text(t) => out.push_str(&esc(slice_chars(t, local_lo, local_hi))),
            Inline::Code(t) => out.push_str(&format!(
                "<code>{}</code>",
                esc(slice_chars(t, local_lo, local_hi))
            )),
            Inline::CodeChip { text, style } => {
                out.push_str(&style.source_html(&esc(slice_chars(text, local_lo, local_hi))))
            }
            Inline::Strong(ch) => out.push_str(&format!(
                "<strong>{}</strong>",
                inline_html_range(ch, local_lo, local_hi)
            )),
            Inline::Emph(ch) => out.push_str(&format!(
                "<em>{}</em>",
                inline_html_range(ch, local_lo, local_hi)
            )),
            Inline::Strike(ch) => out.push_str(&format!(
                "<del>{}</del>",
                inline_html_range(ch, local_lo, local_hi)
            )),
            Inline::Underline { color, content } => out.push_str(&format!(
                "{}{}</u>",
                markd_core_ast::ast::underline_open_html(color.as_deref()),
                inline_html_range(content, local_lo, local_hi)
            )),
            Inline::Highlight(ch) => out.push_str(&format!(
                "<mark>{}</mark>",
                inline_html_range(ch, local_lo, local_hi)
            )),
            Inline::Sup(ch) => out.push_str(&format!(
                "<sup>{}</sup>",
                inline_html_range(ch, local_lo, local_hi)
            )),
            Inline::Sub(ch) => out.push_str(&format!(
                "<sub>{}</sub>",
                inline_html_range(ch, local_lo, local_hi)
            )),
            Inline::Link { label, url } => out.push_str(&format!(
                "<a href=\"{}\">{}</a>",
                esc(url),
                inline_html_range(label, local_lo, local_hi)
            )),
            Inline::Math(t) => out.push_str(&format!(
                "<code class=\"math\">\\({}\\)</code>",
                esc(slice_chars(t, local_lo, local_hi))
            )),
            Inline::Wiki(name) => {
                let (content, spec) = ast::wiki_parts(name);
                let (cls, style) = wiki_class(spec);
                out.push_str(&format!(
                    "<span class=\"md-tag {cls}\"{style}><span class=\"tag-hash\">#</span>{}</span>",
                    esc(slice_chars(content, local_lo, local_hi))
                ));
            }
            // 原子行内元素：只要与选区相交就完整输出。
            Inline::Image { alt, url, width } => {
                let w = width.map(|w| format!(" width=\"{w}\"")).unwrap_or_default();
                out.push_str(&format!(
                    "<img src=\"{}\" alt=\"{}\"{w} />",
                    esc(url),
                    esc(alt)
                ));
            }
            Inline::Span { tag, content } => {
                out.push_str(tag);
                out.push_str(&inline_html_range(content, local_lo, local_hi));
                out.push_str("</span>");
            }
            Inline::Footnote(id) => out.push_str(&format!("<sup class=\"fn\">[{}]</sup>", esc(id))),
            Inline::Break => out.push_str("<br/>"),
        }
    }
    out
}

/// 把一段行内 Markdown 源码渲染成 HTML 片段（无外层段落标签）。
/// 供单块文本选区的富文本复制使用：选中的是一段源码，重新解析即可保留加粗/
/// 斜体/行内代码/链接等格式。
pub fn inline_markdown_html(src: &str) -> String {
    inline_html(&ast::parse_inline(src))
}

/// 把一段行内节点整体序列化回 Markdown 源码（保留加粗/斜体/下划线/行内代码/
/// 链接/高亮等全部标记）。表格单元格进入编辑态时用它构造草稿，避免把单元格里的
/// 富文本格式在首次编辑时摊平成纯文本。
pub fn inline_markdown(v: &[Inline]) -> String {
    let end = v.iter().map(inline_plain_len).sum();
    inline_markdown_range(v, 0, end)
}

/// 只输出所见文本 [start, end) 区间的 **Markdown 源码**，尽量保留包裹其外的
/// 行内标记（`**` / `<em>` / `~~` / 反引号 / 链接……）。
///
/// 这是 `inline_html_range` 的 Markdown 版本：复制到剪贴板的「文本备选」必须是
/// 能重新解析回同样格式的源码，否则从编辑区剪切一段带格式的文字再粘回去，
/// 标记就全丢了（粘贴进来的只是去掉标记的所见文本）。
pub fn inline_markdown_range(v: &[Inline], start: usize, end: usize) -> String {
    let mut out = String::new();
    let mut pos = 0usize;
    for i in v {
        let len = inline_plain_len(i);
        let ipos = pos;
        pos += len;
        if pos <= start {
            continue;
        }
        if ipos >= end {
            break;
        }
        let local_lo = start.saturating_sub(ipos);
        let local_hi = (end - ipos).min(len);
        match i {
            Inline::Anchor(tag) => out.push_str(tag),
            Inline::Text(t) => out.push_str(slice_chars(t, local_lo, local_hi)),
            Inline::Code(t) => {
                out.push('`');
                out.push_str(slice_chars(t, local_lo, local_hi));
                out.push('`');
            }
            Inline::CodeChip { text, style } => {
                out.push_str(&style.source_html(&slice_chars(text, local_lo, local_hi)));
            }
            Inline::Strong(ch) => {
                out.push_str("**");
                out.push_str(&inline_markdown_range(ch, local_lo, local_hi));
                out.push_str("**");
            }
            // 与斜体按钮写出的标记一致（`<em>` 比 `*` 更不容易被空白吃掉）。
            Inline::Emph(ch) => {
                out.push_str("<em>");
                out.push_str(&inline_markdown_range(ch, local_lo, local_hi));
                out.push_str("</em>");
            }
            Inline::Strike(ch) => {
                out.push_str("~~");
                out.push_str(&inline_markdown_range(ch, local_lo, local_hi));
                out.push_str("~~");
            }
            Inline::Sup(ch) => {
                out.push_str("<sup>");
                out.push_str(&inline_markdown_range(ch, local_lo, local_hi));
                out.push_str("</sup>");
            }
            Inline::Sub(ch) => {
                out.push_str("<sub>");
                out.push_str(&inline_markdown_range(ch, local_lo, local_hi));
                out.push_str("</sub>");
            }
            Inline::Underline { color, content } => {
                out.push_str(&markd_core_ast::ast::underline_open_html(color.as_deref()));
                out.push_str(&inline_markdown_range(content, local_lo, local_hi));
                out.push_str("</u>");
            }
            Inline::Highlight(ch) => {
                out.push_str("==");
                out.push_str(&inline_markdown_range(ch, local_lo, local_hi));
                out.push_str("==");
            }
            Inline::Link { label, url } => {
                out.push('[');
                out.push_str(&inline_markdown_range(label, local_lo, local_hi));
                out.push_str(&format!("]({url})"));
            }
            // 数学 / 双链 / 文件嵌入这类原子行内元素：与选区相交就整体输出，
            // 截一半的公式或 `[[双链` 粘回去解析不出原样。
            Inline::Math(t) => {
                let _ = local_lo;
                out.push_str(&format!("${t}$"));
            }
            Inline::Wiki(name) => out.push_str(&format!("#{name}")),
            Inline::Image { alt, url, .. } => out.push_str(&format!("![{alt}]({url})")),
            Inline::Span { tag, content } => {
                out.push_str(tag);
                out.push_str(&inline_markdown_range(content, local_lo, local_hi));
                out.push_str("</span>");
            }
            Inline::Footnote(id) => out.push_str(&format!("[^{id}]")),
            Inline::Break => out.push_str("<br>"),
        }
    }
    out
}

/// 把一段 Markdown 源码（可含多个块）渲染成 HTML 片段。
/// 供「复制整块源码」的按钮使用：表格/代码块等复制按钮除了纯文本，
/// 还要给出带格式的 HTML 版本。
pub fn source_html(src: &str) -> String {
    let blocks = ast::parse(src);
    let mut out = String::new();
    for b in &blocks {
        out.push_str(&block_html(b, &blocks));
    }
    out
}

fn inline_html(v: &[Inline]) -> String {
    let mut s = String::new();
    for i in v {
        match i {
            Inline::Text(t) => s.push_str(&esc(t)),
            Inline::Anchor(tag) => s.push_str(tag),
            Inline::Strong(x) => s.push_str(&format!("<strong>{}</strong>", inline_html(x))),
            Inline::Emph(x) => s.push_str(&format!("<em>{}</em>", inline_html(x))),
            Inline::Strike(x) => s.push_str(&format!("<del>{}</del>", inline_html(x))),
            Inline::Underline { color, content } => s.push_str(&format!(
                "{}{}</u>",
                markd_core_ast::ast::underline_open_html(color.as_deref()),
                inline_html(content)
            )),
            Inline::Highlight(x) => s.push_str(&format!("<mark>{}</mark>", inline_html(x))),
            Inline::Sup(x) => s.push_str(&format!("<sup>{}</sup>", inline_html(x))),
            Inline::Sub(x) => s.push_str(&format!("<sub>{}</sub>", inline_html(x))),
            Inline::Code(t) => s.push_str(&format!("<code>{}</code>", esc(t))),
            Inline::CodeChip { text, style } => {
                s.push_str(&style.source_html(&esc(text)));
            }
            Inline::Link { label, url } => {
                s.push_str(&format!(
                    "<a href=\"{}\">{}</a>",
                    esc(url),
                    inline_html(label)
                ));
            }
            Inline::Image { alt, url, width } => {
                // 拖动缩放写回的宽度导出成 HTML 的 width 属性。
                let w = width.map(|w| format!(" width=\"{w}\"")).unwrap_or_default();
                s.push_str(&format!(
                    "<img src=\"{}\" alt=\"{}\"{w} />",
                    esc(url),
                    esc(alt)
                ));
            }
            Inline::Math(t) => s.push_str(&format!("<code class=\"math\">\\({}\\)</code>", esc(t))),
            Inline::Wiki(name) => {
                let (content, spec) = ast::wiki_parts(name);
                let (cls, style) = wiki_class(spec);
                s.push_str(&format!(
                    "<span class=\"md-tag {cls}\"{style}><span class=\"tag-hash\">#</span>{}</span>",
                    esc(content)
                ));
            }
            Inline::Footnote(id) => s.push_str(&format!("<sup class=\"fn\">[{}]</sup>", esc(id))),
            Inline::Break => s.push_str("<br/>"),
            // 内嵌 HTML：标签原样写出，内部的 Markdown 照常渲染。
            Inline::Span { tag, content } => {
                s.push_str(tag);
                s.push_str(&inline_html(content));
                s.push_str("</span>");
            }
        }
    }
    s
}

/// 视频围栏（```video / ```bilibili）导出成 B 站的嵌入式外链播放器：
/// 浏览器打开导出文件就能播。语言标记不对、或链接认不出时返回 None，
/// 由调用方退回普通代码块。
fn video_html(lang: &str, code: &str) -> Option<String> {
    if !markd_core_document::video::is_video_lang(lang) {
        return None;
    }
    let src = markd_core_document::video::url_from_fence(code)?;
    // player_url 里的标识已在解析阶段校验过字符集，仍然按属性值转义一次。
    Some(format!(
        "<div class=\"video-embed\"><iframe src=\"{}\" title=\"bilibili 视频\" scrolling=\"no\" frameBorder=\"0\" allowfullscreen=\"allowfullscreen\" allow=\"autoplay; video-fullscreen; fullscreen\"></iframe><noscript><a href=\"{}\">在 B 站观看此视频</a></noscript></div>",
        esc(&src.player_url()),
        esc(&src.page_url())
    ))
}

/// 独占一段的文件链接（PDF/Word/Excel…）导出成附件条：一个下载链接、一个
/// 新标签页预览链接，与编辑器里的附件卡片同一套动作。
/// 不是附件（普通网页链接、图片）返回 None，仍走普通 `<a>` 渲染。
fn file_html(content: &[Inline]) -> Option<String> {
    if content.len() != 1 {
        return None;
    }
    let Inline::Link { label, url } = &content[0] else {
        return None;
    };
    let kind = markd_core_media::attachment::kind_of(url)?;
    let name = ast::inline_plain(label);
    let name = if name.trim().is_empty() {
        markd_core_media::attachment::name_of(url)
    } else {
        name
    };
    let href = markd_core_media::attachment::export_href(url);
    // 属性值里的引号/尖括号必须转义，中文名与查询串都可能是用户原文。
    let h = esc(&href);
    let n = esc(&name);
    // 远程地址才给 download：本地 file:// 链接加 download 会被浏览器忽略甚至报错。
    let dl = if markd_core_media::image_host::is_remote(&href) {
        format!("<a href=\"{h}\" download=\"{n}\">下载</a>")
    } else {
        String::new()
    };
    Some(format!(
        "<div class=\"file-embed\"><span class=\"file-kind\">{kind}</span>\
         <span class=\"file-name\">{n}</span>{dl}\
         <a href=\"{h}\" target=\"_blank\" rel=\"noopener\">新标签页打开</a></div>",
        kind = esc(kind.label()),
        h = h,
        n = n,
        dl = dl,
    ))
}

/// 提示框的 HTML 片段：与编辑器里的左色条 + 图标 + 标题 + 正文同构。
/// 图标用内联 SVG，不依赖字体里有没有对应符号；`inner` 是已渲染的正文 HTML。
/// `<figure>` 图片容器导出：保留对齐与图注，宽度写成 `<img width="N" />`。
fn figure_html(fig: &ast::FigureInfo) -> String {
    let align = match fig.align {
        ast::Align::Left => "left",
        ast::Align::Center => "center",
        ast::Align::Right => "right",
    };
    let mut s = format!(
        "<figure style=\"text-align: {align}\">\n<img src=\"{}\" alt=\"{}\"",
        esc(&fig.url),
        esc(&fig.alt)
    );
    if let Some(w) = fig.width {
        s.push_str(&format!(" width=\"{w}\""));
    }
    s.push_str(" />");
    if !fig.caption.trim().is_empty() {
        s.push_str(&format!(
            "\n<figcaption>{}</figcaption>",
            esc(fig.caption.trim())
        ));
    }
    s.push_str("\n</figure>");
    s
}

fn callout_html(kind: CalloutKind, inner: &str) -> String {
    let class = kind.class();
    let icon = match kind {
        CalloutKind::Note => {
            "<svg viewBox=\"0 0 16 16\" width=\"15\" height=\"15\" fill=\"none\" \
             stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\">\
             <circle cx=\"8\" cy=\"8\" r=\"6.2\"/><path d=\"M8 7.2v3.6\"/>\
             <circle cx=\"8\" cy=\"4.7\" r=\".8\" fill=\"currentColor\" stroke=\"none\"/></svg>"
        }
        CalloutKind::Tip => {
            "<svg viewBox=\"0 0 16 16\" width=\"15\" height=\"15\" fill=\"none\" \
             stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\">\
             <path d=\"M5.4 9.3a4.6 4.6 0 1 1 5.2 0c-.4.3-.7.8-.8 1.3H6.2\
             c-.1-.5-.4-1-.8-1.3Z\"/><path d=\"M6.3 12.6h3.4M6.8 14.2h2.4\"/>\
             <path d=\"M8 1.4V.3M4.1 3 3.3 2.2M11.9 3l.8-.8\"/></svg>"
        }
        CalloutKind::Important => {
            "<svg viewBox=\"0 0 16 16\" width=\"15\" height=\"15\" fill=\"none\" \
             stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linejoin=\"round\">\
             <path d=\"M8 1.6l1.9 3.9 4.3.6-3.1 3 .7 4.3L8 11.6l-3.8 1.8.7-4.3\
             -3.1-3 4.3-.6L8 1.6Z\"/></svg>"
        }
        CalloutKind::Caution => {
            "<svg viewBox=\"0 0 16 16\" width=\"15\" height=\"15\" fill=\"none\" \
             stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\" \
             stroke-linejoin=\"round\"><path d=\"M8 1.8 15 13.8H1L8 1.8Z\"/>\
             <path d=\"M8 6v3.4\"/><circle cx=\"8\" cy=\"11.5\" r=\".8\" \
             fill=\"currentColor\" stroke=\"none\"/></svg>"
        }
        CalloutKind::Warning => {
            "<svg viewBox=\"0 0 16 16\" width=\"15\" height=\"15\" fill=\"none\" \
             stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\" \
             stroke-linejoin=\"round\"><path d=\"M5.2 1.7h5.6l4.2 4.2v4.2\
             L10.8 14.4H5.2L1 10.1V5.9L5.2 1.7Z\"/>\
             <path d=\"M8 4.8v4\"/><circle cx=\"8\" cy=\"11\" r=\".9\" \
             fill=\"currentColor\" stroke=\"none\"/></svg>"
        }
    };
    format!(
        "<div class=\"markd-callout {class}\">\
         <div class=\"markd-callout-title\"><span class=\"markd-callout-icon\">{icon}</span>{title}</div>\
         <div class=\"markd-callout-body\">{inner}</div></div>",
        title = kind.title()
    )
}

fn align_attr(a: Align) -> &'static str {
    match a {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
    }
}

fn style(dark: bool) -> &'static str {
    if dark {
        "body{background:#202124;color:#dee0e3} a{color:#78b2fa} code,pre{background:#2a2c30} table th{background:#26282c} blockquote{border-color:#3e4046;color:#8c8e94} h1,h2{border-color:#3e4046} .markd-callout-note{border-color:#6ea8fe} .markd-callout-note .markd-callout-title{color:#6ea8fe} .markd-callout-tip{border-color:#56c880} .markd-callout-tip .markd-callout-title{color:#56c880} .markd-callout-important{border-color:#b39dff} .markd-callout-important .markd-callout-title{color:#b39dff} .markd-callout-caution{border-color:#f5b971} .markd-callout-caution .markd-callout-title{color:#f5b971} .markd-callout-warning{border-color:#f87171} .markd-callout-warning .markd-callout-title{color:#f87171}"
    } else {
        "body{background:#fff;color:#262628} a{color:#2e75b6} code,pre{background:#f5f5f7} table th{background:#f9f9fb} blockquote{border-color:#e0e0e4;color:#78787d} h1,h2{border-color:#eee} .markd-callout-note{border-color:#2f80ed} .markd-callout-note .markd-callout-title{color:#2f80ed} .markd-callout-tip{border-color:#2e9e5b} .markd-callout-tip .markd-callout-title{color:#2e9e5b} .markd-callout-important{border-color:#8250df} .markd-callout-important .markd-callout-title{color:#8250df} .markd-callout-caution{border-color:#d97706} .markd-callout-caution .markd-callout-title{color:#d97706} .markd-callout-warning{border-color:#dc2626} .markd-callout-warning .markd-callout-title{color:#dc2626}"
    }
}

pub fn to_html(title: &str, source: &str, dark: bool) -> String {
    let blocks = ast::parse(source);
    let mut out = String::new();
    let mut list_open: Option<&'static str> = None;
    // 标题 id 与文档里的 `#锚点` 链接、目录链接共用同一套分配（含重名后缀）。
    let mut slugger = markd_core_ast::anchor::Slugger::new();

    for b in &blocks {
        match b {
            _ => {
                if let Some(tag) = list_open.take() {
                    out.push_str(&format!("</{}>", tag));
                }
            }
        }
        match b {
            Block::Heading { level, content, .. } => {
                let text = ast::inline_plain(content);
                out.push_str(&format!(
                    "<h{0} id=\"{1}\">{2}</h{0}>\n",
                    level,
                    esc(&slugger.next(&text)),
                    inline_html(content)
                ));
            }
            Block::Paragraph { content, .. } => {
                // 独占一段的附件链接画成附件条，其余段落照旧走行内渲染。
                match file_html(content) {
                    Some(html) => out.push_str(&format!("{html}\n")),
                    None => out.push_str(&format!("<p>{}</p>\n", inline_html(content))),
                }
            }
            Block::Div {
                tag,
                content,
                source,
            } => {
                if ast::is_figure_tag(tag)
                    && let Some(fig) = ast::figure_info(source.as_str())
                {
                    out.push_str(&figure_html(&fig));
                    out.push('\n');
                } else if let Some(kind) = ast::callout_kind(tag) {
                    out.push_str(&callout_html(kind, &inline_html(content)));
                    out.push('\n');
                } else {
                    // 内嵌 HTML 块：开始标签原样写出，内部的 Markdown 照常渲染成 HTML。
                    out.push_str(&format!("{tag}{}\n</div>\n", inline_html(content)));
                }
            }
            Block::Quote { content, .. } => {
                out.push_str(&format!(
                    "<blockquote>{}</blockquote>\n",
                    inline_html(content)
                ));
            }
            Block::List { items, .. } => {
                if let Some(prev) = list_open.take() {
                    out.push_str(&format!("</{}>", prev));
                }
                out.push_str("<ul>\n");
                for item in items {
                    let cb = match item.checked {
                        Some(true) => "<input type=\"checkbox\" checked disabled/> ",
                        Some(false) => "<input type=\"checkbox\" disabled/> ",
                        None => "",
                    };
                    out.push_str(&format!(
                        "<li style=\"margin-left:{}em\">{}{}</li>\n",
                        item.indent / 2,
                        cb,
                        inline_html(&item.content)
                    ));
                }
                out.push_str("</ul>\n");
            }
            Block::Code { lang, code, .. } => {
                if let Some(html) = video_html(lang, code) {
                    out.push_str(&html);
                    out.push('\n');
                } else {
                    out.push_str(&format!(
                        "<pre><code class=\"language-{}\">{}</code></pre>\n",
                        esc(lang),
                        esc(&masked_display_text(code, CodeMaskOptions::default()))
                    ));
                }
            }
            Block::CodeGroup { items, .. } => {
                // 代码组：HTML 里保留 Tab 切换（与编辑器一致）。
                out.push_str("<div class=\"code-group\">\n<div class=\"code-group-tabs\">\n");
                for (i, it) in items.iter().enumerate() {
                    let label = if it.lang.trim().is_empty() {
                        "Plain Text"
                    } else {
                        it.lang.as_str()
                    };
                    // 点击切换：内联脚本按 data-lang 找对应的代码面板，
                    // 不依赖全局函数，导出的 HTML 单文件即可用。
                    out.push_str(&format!(
                        "<button class=\"{}\" data-lang=\"{}\" onclick=\"var g=this.closest('.code-group');g.querySelectorAll('.code-group-tabs button').forEach(function(x){{x.classList.remove('active')}});this.classList.add('active');var l=this.dataset.lang;g.querySelectorAll('.code-group-panel').forEach(function(p){{p.classList.toggle('active',p.dataset.lang===l)}});\">{}</button>\n",
                        if i == 0 { "active" } else { "" },
                        esc(&it.lang),
                        esc(label)
                    ));
                }
                out.push_str("</div>\n");
                for (i, it) in items.iter().enumerate() {
                    out.push_str(&format!(
                        "<pre class=\"code-group-panel{}\" data-lang=\"{}\"><code class=\"language-{}\">{}</code></pre>\n",
                        if i == 0 { " active" } else { "" },
                        esc(&it.lang),
                        esc(&it.lang),
                        esc(&masked_display_text(&it.code, CodeMaskOptions::default()))
                    ));
                }
                out.push_str("</div>\n");
            }
            Block::Table {
                caption,
                head,
                rows,
                align,
                ..
            } => {
                let cap = caption.trim();
                if cap.is_empty() {
                    out.push_str("<table>");
                } else {
                    out.push_str(&format!(
                        "<table data-caption=\"{}\"><caption>{}</caption>",
                        esc(cap),
                        esc(cap)
                    ));
                }
                out.push_str("<thead><tr>");
                for (i, c) in head.iter().enumerate() {
                    let a = align.get(i).copied().unwrap_or(Align::Left);
                    out.push_str(&format!(
                        "<th style=\"text-align:{}\">{}</th>",
                        align_attr(a),
                        inline_html(c)
                    ));
                }
                out.push_str("</tr></thead><tbody>");
                for row in rows {
                    out.push_str("<tr>");
                    for (i, c) in row.iter().enumerate() {
                        let a = align.get(i).copied().unwrap_or(Align::Left);
                        out.push_str(&format!(
                            "<td style=\"text-align:{}\">{}</td>",
                            align_attr(a),
                            inline_html(c)
                        ));
                    }
                    out.push_str("</tr>");
                }
                out.push_str("</tbody></table>\n");
            }
            Block::LiveTable {
                head, rows, align, ..
            } => {
                out.push_str("<table><thead><tr>");
                for (i, c) in head.iter().enumerate() {
                    let a = align.get(i).copied().unwrap_or(Align::Left);
                    out.push_str(&format!(
                        "<th style=\"text-align:{}\">{}</th>",
                        align_attr(a),
                        inline_html(c)
                    ));
                }
                out.push_str("</tr></thead><tbody>");
                for row in rows {
                    out.push_str("<tr>");
                    for (i, c) in row.iter().enumerate() {
                        let a = align.get(i).copied().unwrap_or(Align::Left);
                        out.push_str(&format!(
                            "<td style=\"text-align:{}\">{}</td>",
                            align_attr(a),
                            inline_html(c)
                        ));
                    }
                    out.push_str("</tr>");
                }
                out.push_str("</tbody></table>\n");
            }
            Block::Rule { .. } => out.push_str("<hr/>\n"),
            Block::Math { tex, .. } => {
                out.push_str(&format!(
                    "<div class=\"math-block\">$${}$$</div>\n",
                    esc(tex)
                ));
            }
            Block::Diagram { kind, code, .. } => {
                let cls = match kind {
                    DiagramKind::Mermaid => "mermaid",
                    _ => "diagram",
                };
                out.push_str(&format!("<pre class=\"{}\">{}</pre>\n", cls, esc(code)));
            }
            Block::FrontMatter { yaml, .. } => {
                out.push_str(&format!(
                    "<pre class=\"front-matter\">---\n{}\n---</pre>\n",
                    esc(yaml)
                ));
            }
            Block::Footnote { id, content, .. } => {
                out.push_str(&format!(
                    "<div class=\"footnote\"><sup>{}</sup> {}</div>\n",
                    esc(id),
                    inline_html(content)
                ));
            }
            Block::Toc { .. } => {
                out.push_str("<nav class=\"toc\"><strong>目录</strong><ul>");
                // 与正文标题同序、同一套 id：重名标题也各跳各的段落。
                // 目录只显示一、二级标题；三级及以下仍推进 slugger 以保证锚点一致。
                let mut toc_slugs = markd_core_ast::anchor::Slugger::new();
                for h in blocks.iter().filter_map(|x| x.heading()) {
                    let slug = toc_slugs.next(&h.1);
                    if h.0 > 2 {
                        continue;
                    }
                    out.push_str(&format!(
                        "<li style=\"margin-left:{}em\"><a href=\"#{}\">{}</a></li>",
                        (h.0 - 1) as usize,
                        esc(&slug),
                        esc(&h.1)
                    ));
                }
                out.push_str("</ul></nav>\n");
            }
            Block::Blank { .. } => {}
        }
    }
    if let Some(tag) = list_open.take() {
        out.push_str(&format!("</{}>", tag));
    }

    format!(
        r#"<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1"/>
<meta name="generator" content="Markd {version}"/>
<title>{title}</title>
<style>
*{{box-sizing:border-box}}
{style}
body{{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI","PingFang SC","Microsoft YaHei",sans-serif;
line-height:1.75;max-width:760px;margin:0 auto;padding:48px 28px 96px;font-size:16px}}
h1,h2,h3,h4,h5,h6{{line-height:1.3;margin:1.6em 0 .6em}}
h1{{font-size:2em}} h2{{font-size:1.6em;padding-bottom:.3em;border-bottom:1px solid}}
h3{{font-size:1.3em}} p{{margin:.8em 0}}
a{{text-decoration:none}} a:hover{{text-decoration:underline}}
u{{text-decoration-thickness:1.4px;text-underline-offset:3.5px;text-decoration-skip-ink:none}}
code{{font-family:"SF Mono",Menlo,Consolas,monospace;padding:.15em .35em;border-radius:4px;font-size:.9em}}
pre{{padding:16px;border-radius:8px;overflow:auto;line-height:1.5}}
pre code{{padding:0;background:none}}
blockquote{{margin:1em 0;padding:.4em 1em;border-left:4px solid}}
table{{border-collapse:collapse;width:100%;margin:1em 0}}
caption{{caption-side:top;padding:0 0 8px;text-align:center;font-weight:600;line-height:1.5}}
th,td{{border:1px solid #ddd;padding:8px 12px}} th{{font-weight:600}}
hr{{border:none;border-top:1px solid #ddd;margin:2em 0}}
img{{max-width:100%}} .md-tag{{display:inline;padding:1px 8px 2px 7px;margin:0 1.5px;border-radius:8px;background:var(--tag-bg,#f0ebff);color:var(--tag-ink,#5a3cc8);font-weight:600;font-size:.93em;line-height:1.35;letter-spacing:.15px;box-decoration-break:clone;-webkit-box-decoration-break:clone;box-shadow:inset 0 0 0 1px rgba(90,60,200,.14),0 1px 1.5px rgba(25,35,80,.05)}} .md-tag .tag-hash{{font-weight:700;opacity:.6;margin-right:1.5px}} .md-tag.tag-violet{{--tag-bg:#f0ebff;--tag-ink:#5a3cc8}} .md-tag.tag-blue{{--tag-bg:#e7f3ff;--tag-ink:#1c5fa8}} .md-tag.tag-teal{{--tag-bg:#e4f7f3;--tag-ink:#0e6b63}} .md-tag.tag-green{{--tag-bg:#e8f7ed;--tag-ink:#1b7844}} .md-tag.tag-amber{{--tag-bg:#fff4da;--tag-ink:#8a5a00}} .md-tag.tag-orange{{--tag-bg:#ffede1;--tag-ink:#a34a1c}} .md-tag.tag-rose{{--tag-bg:#ffe9ec;--tag-ink:#a62945}} .md-tag.tag-pink{{--tag-bg:#fceaf4;--tag-ink:#a02a6c}} .md-tag.tag-slate{{--tag-bg:#eef1f6;--tag-ink:#44546b}} .md-tag.tag-none{{padding:0 2px;margin:0;background:transparent;color:inherit;box-shadow:none}} .md-tag.tag-custom{{--tag-bg:#8b5cf6;--tag-ink:#fff}} @media (prefers-color-scheme:dark){{.md-tag.tag-violet{{--tag-bg:rgba(139,92,246,.24);--tag-ink:#e5dcff}} .md-tag.tag-blue{{--tag-bg:rgba(56,189,248,.2);--tag-ink:#dbf1ff}} .md-tag.tag-teal{{--tag-bg:rgba(45,212,191,.2);--tag-ink:#d3faf4}} .md-tag.tag-green{{--tag-bg:rgba(74,222,128,.2);--tag-ink:#d9f9e4}} .md-tag.tag-amber{{--tag-bg:rgba(251,191,36,.22);--tag-ink:#ffefc4}} .md-tag.tag-orange{{--tag-bg:rgba(251,146,60,.22);--tag-ink:#ffe3d1}} .md-tag.tag-rose{{--tag-bg:rgba(251,113,133,.22);--tag-ink:#ffdde3}} .md-tag.tag-pink{{--tag-bg:rgba(244,114,182,.22);--tag-ink:#ffdcf0}} .md-tag.tag-slate{{--tag-bg:rgba(148,163,184,.24);--tag-ink:#e8edf5}}}}
.video-embed{{position:relative;width:100%;padding-top:56.25%;margin:1em 0;background:#000;border-radius:8px;overflow:hidden}}
.video-embed iframe{{position:absolute;left:0;top:0;width:100%;height:100%;border:0}}
.file-embed{{display:flex;align-items:center;gap:.7em;flex-wrap:wrap;margin:1em 0;padding:.7em 1em;border:1px solid #ddd;border-radius:8px;background:rgba(127,127,127,.07)}}
.file-kind{{font-size:.7em;font-weight:700;letter-spacing:.04em;padding:.3em .55em;border-radius:4px;background:rgba(127,127,127,.2)}}
.file-name{{flex:1;min-width:8em;font-weight:600;word-break:break-all}}
.file-embed a{{font-size:.85em;white-space:nowrap;border:1px solid #ddd;border-radius:5px;padding:.25em .7em}}
.math-block{{text-align:center;font-family:Georgia,serif;font-size:1.15em;margin:1.2em 0}}
.front-matter{{font-size:.85em;opacity:.8}}
.toc{{border:1px solid #ddd;border-radius:8px;padding:12px 20px;margin:1em 0}}
.toc ul{{margin:.4em 0}} .footnote{{font-size:.9em;opacity:.85}}
.markd-callout{{margin:1em 0;padding:.15em 0 .15em 14px;border-left:4px solid;border-radius:2px}}
.markd-callout-title{{display:flex;align-items:center;gap:.45em;font-weight:600}}
.markd-callout-icon{{display:inline-flex;flex:none}}
.markd-callout-body{{margin-top:.3em}}
.code-group{{margin:1em 0;border:1px solid #ddd;border-radius:8px;overflow:hidden}}
.code-group-tabs{{display:flex;gap:2px;padding:4px;border-bottom:1px solid #ddd;flex-wrap:wrap}}
.code-group-tabs button{{background:none;border:none;padding:6px 12px;cursor:pointer;font:inherit;font-size:.85em;opacity:.65;border-radius:4px}}
.code-group-tabs button.active{{opacity:1;font-weight:600;background:rgba(127,127,127,.14)}}
.code-group-panel{{display:none;margin:0;border-radius:0}}
.code-group-panel.active{{display:block}}
/* 批注：轻量虚线标记 + 纯 CSS 悬停气泡（data-tag / data-note 已写在 span 上） */
span[data-note]{{position:relative;border-bottom:1.5px dashed #6366f1;cursor:help;padding:0 1px;transition:background .2s}}
span[data-note]::after{{content:"";position:absolute;top:-2px;right:-6px;width:6px;height:6px;border-radius:50%;background:#6366f1;opacity:.55}}
span[data-note]:hover{{background:rgba(99,102,241,.22);border-bottom-style:solid}}
span[data-note]:hover::before{{content:attr(data-tag) "\A" attr(data-note);white-space:pre-wrap;position:absolute;left:0;top:calc(100% + 12px);z-index:50;width:290px;padding:14px 16px;background:#fff;color:#3d3d44;border:1px solid #e7e7ee;border-radius:12px;box-shadow:0 8px 28px rgba(30,30,60,.14);font-size:14px;line-height:1.7}}
@media print{{body{{padding:0;max-width:none}}}}
</style></head><body>
{body}
</body></html>
"#,
        title = esc(title),
        version = env!("CARGO_PKG_VERSION"),
        style = style(dark),
        body = out
    )
}

/// 列表块按所见文本字符区间裁剪成 `<li>` 片段。
fn list_html_range(items: &[ast::ListItem], lo: usize, hi: usize) -> String {
    let mut out = String::new();
    let mut cursor = 0usize;
    for item in items {
        let len = ast::inline_plain(&item.content).chars().count();
        let start = cursor;
        let end = start + len;
        if end > lo && start < hi {
            let a = lo.saturating_sub(start).min(len);
            let z = hi.saturating_sub(start).min(len);
            let cb = match item.checked {
                Some(true) => "<input type=\"checkbox\" checked disabled/> ",
                Some(false) => "<input type=\"checkbox\" disabled/> ",
                None => "",
            };
            out.push_str(&format!(
                "<li style=\"margin-left:{}em\">{}{}</li>",
                item.indent / 2,
                cb,
                inline_html_range(&item.content, a, z)
            ));
        }
        cursor = end + 1;
    }
    out
}

/// 把一个块渲染成 HTML 片段（不含外层样式）。供剪贴板富文本复制复用。
fn block_html(b: &Block, blocks: &[Block]) -> String {
    let mut out = String::new();
    match b {
        Block::Heading { level, content, .. } => {
            out.push_str(&format!("<h{0}>{1}</h{0}>", level, inline_html(content)));
        }
        Block::Paragraph { content, .. } => {
            out.push_str(&match file_html(content) {
                Some(html) => html,
                None => format!("<p>{}</p>", inline_html(content)),
            });
        }
        Block::Div {
            tag,
            content,
            source,
        } => {
            if ast::is_figure_tag(tag)
                && let Some(fig) = ast::figure_info(source.as_str())
            {
                out.push_str(&figure_html(&fig));
            } else if let Some(kind) = ast::callout_kind(tag) {
                out.push_str(&callout_html(kind, &inline_html(content)));
            } else {
                // 内嵌 HTML 块：与整篇导出同一口径，标签原样、内部照常渲染。
                out.push_str(&format!("{tag}{}\n</div>", inline_html(content)));
            }
        }
        Block::Quote { content, .. } => {
            out.push_str(&format!(
                "<blockquote>{}</blockquote>",
                inline_html(content)
            ));
        }
        Block::List { items, .. } => {
            out.push_str("<ul>");
            for item in items {
                let cb = match item.checked {
                    Some(true) => "<input type=\"checkbox\" checked disabled/> ",
                    Some(false) => "<input type=\"checkbox\" disabled/> ",
                    None => "",
                };
                out.push_str(&format!(
                    "<li style=\"margin-left:{}em\">{}{}</li>",
                    item.indent / 2,
                    cb,
                    inline_html(&item.content)
                ));
            }
            out.push_str("</ul>");
        }
        Block::Code { lang, code, .. } => {
            if let Some(html) = video_html(lang, code) {
                out.push_str(&html);
            } else {
                out.push_str(&format!(
                    "<pre><code class=\"language-{}\">{}</code></pre>",
                    esc(lang),
                    esc(&masked_display_text(code, CodeMaskOptions::default()))
                ));
            }
        }
        Block::CodeGroup { items, .. } => {
            out.push_str("<div class=\"code-group\">\n<div class=\"code-group-tabs\">\n");
            for (i, it) in items.iter().enumerate() {
                let label = if it.lang.trim().is_empty() {
                    "Plain Text"
                } else {
                    it.lang.as_str()
                };
                out.push_str(&format!(
                    "<button class=\"{}\" data-lang=\"{}\">{}</button>\n",
                    if i == 0 { "active" } else { "" },
                    esc(&it.lang),
                    esc(label)
                ));
            }
            out.push_str("</div>\n");
            for (i, it) in items.iter().enumerate() {
                out.push_str(&format!(
                    "<pre class=\"code-group-panel{}\" data-lang=\"{}\"><code class=\"language-{}\">{}</code></pre>\n",
                    if i == 0 { " active" } else { "" },
                    esc(&it.lang),
                    esc(&it.lang),
                    esc(&masked_display_text(&it.code, CodeMaskOptions::default()))
                ));
            }
            out.push_str("</div>\n");
        }
        Block::Table {
            caption,
            head,
            rows,
            align,
            ..
        } => {
            let cap = caption.trim();
            if cap.is_empty() {
                out.push_str("<table>");
            } else {
                out.push_str(&format!(
                    "<table data-caption=\"{}\"><caption>{}</caption>",
                    esc(cap),
                    esc(cap)
                ));
            }
            out.push_str("<thead><tr>");
            for (i, c) in head.iter().enumerate() {
                let a = align.get(i).copied().unwrap_or(Align::Left);
                out.push_str(&format!(
                    "<th style=\"text-align:{}\">{}</th>",
                    align_attr(a),
                    inline_html(c)
                ));
            }
            out.push_str("</tr></thead><tbody>");
            for row in rows {
                out.push_str("<tr>");
                for (i, c) in row.iter().enumerate() {
                    let a = align.get(i).copied().unwrap_or(Align::Left);
                    out.push_str(&format!(
                        "<td style=\"text-align:{}\">{}</td>",
                        align_attr(a),
                        inline_html(c)
                    ));
                }
                out.push_str("</tr>");
            }
            out.push_str("</tbody></table>");
        }
        Block::LiveTable {
            head, rows, align, ..
        } => {
            out.push_str("<table><thead><tr>");
            for (i, c) in head.iter().enumerate() {
                let a = align.get(i).copied().unwrap_or(Align::Left);
                out.push_str(&format!(
                    "<th style=\"text-align:{}\">{}</th>",
                    align_attr(a),
                    inline_html(c)
                ));
            }
            out.push_str("</tr></thead><tbody>");
            for row in rows {
                out.push_str("<tr>");
                for (i, c) in row.iter().enumerate() {
                    let a = align.get(i).copied().unwrap_or(Align::Left);
                    out.push_str(&format!(
                        "<td style=\"text-align:{}\">{}</td>",
                        align_attr(a),
                        inline_html(c)
                    ));
                }
                out.push_str("</tr>");
            }
            out.push_str("</tbody></table>");
        }
        Block::Rule { .. } => out.push_str("<hr/>"),
        Block::Math { tex, .. } => {
            out.push_str(&format!("<div class=\"math-block\">$${}$$</div>", esc(tex)));
        }
        Block::Diagram { kind, code, .. } => {
            let cls = match kind {
                DiagramKind::Mermaid => "mermaid",
                _ => "diagram",
            };
            out.push_str(&format!("<pre class=\"{}\">{}</pre>", cls, esc(code)));
        }
        Block::FrontMatter { yaml, .. } => {
            out.push_str(&format!(
                "<pre class=\"front-matter\">---\n{}\n---</pre>",
                esc(yaml)
            ));
        }
        Block::Footnote { id, content, .. } => {
            out.push_str(&format!(
                "<div class=\"footnote\"><sup>{}</sup> {}</div>",
                esc(id),
                inline_html(content)
            ));
        }
        Block::Toc { .. } => {
            out.push_str("<nav class=\"toc\"><strong>目录</strong><ul>");
            let mut toc_slugs = markd_core_ast::anchor::Slugger::new();
            for h in blocks.iter().filter_map(|x| x.heading()) {
                let slug = toc_slugs.next(&h.1);
                if h.0 > 2 {
                    continue;
                }
                out.push_str(&format!(
                    "<li style=\"margin-left:{}em\"><a href=\"#{}\">{}</a></li>",
                    (h.0 - 1) as usize,
                    esc(&slug),
                    esc(&h.1)
                ));
            }
            out.push_str("</ul></nav>");
        }
        Block::Blank { .. } => {}
    }
    out
}

/// 把跨块选区渲染成 HTML 片段，供「带格式复制」写入剪贴板。
/// `sel` 为 (起块, 起字符, 止块, 止字符)（所见文本坐标，顺序不限）。
/// 首尾块按选中字符区间裁剪并保留行内格式，中间块完整输出。
pub fn cross_sel_html(blocks: &[Block], sel: (usize, usize, usize, usize)) -> String {
    let (a, ac, b, bc) = if (sel.0, sel.1) <= (sel.2, sel.3) {
        (sel.0, sel.1, sel.2, sel.3)
    } else {
        (sel.2, sel.3, sel.0, sel.1)
    };
    let mut out = String::new();
    for idx in a..=b {
        let Some(block) = blocks.get(idx) else {
            continue;
        };
        match block {
            Block::Heading { level, content, .. } => {
                let lo = if idx == a { ac } else { 0 };
                let hi = if idx == b { bc } else { usize::MAX };
                out.push_str(&format!(
                    "<h{0}>{1}</h{0}>",
                    level,
                    inline_html_range(content, lo, hi)
                ));
            }
            Block::Paragraph { content, .. } => {
                let lo = if idx == a { ac } else { 0 };
                let hi = if idx == b { bc } else { usize::MAX };
                out.push_str(&format!("<p>{}</p>", inline_html_range(content, lo, hi)));
            }
            Block::Quote { content, .. } => {
                let lo = if idx == a { ac } else { 0 };
                let hi = if idx == b { bc } else { usize::MAX };
                out.push_str(&format!(
                    "<blockquote>{}</blockquote>",
                    inline_html_range(content, lo, hi)
                ));
            }
            Block::List { items, .. } => {
                let lo = if idx == a { ac } else { 0 };
                let hi = if idx == b { bc } else { usize::MAX };
                out.push_str(&list_html_range(items, lo, hi));
            }
            // 代码块：正文逐字符可映射（拖选可以只选其中几行），按区间裁剪。
            Block::Code { .. } => {
                let lo = if idx == a { ac } else { 0 };
                let hi = if idx == b { bc } else { usize::MAX };
                let code = block.plain();
                let slice: String = code.chars().skip(lo).take(hi.saturating_sub(lo)).collect();
                out.push_str(&selected_text_html(block, &slice));
            }
            // 图表/表格/公式等原子块：整块输出。
            _ => out.push_str(&block_html(block, blocks)),
        }
    }
    out
}

/// 把跨块选区导出成 **Markdown 源码**，供「复制/剪切」写进剪贴板的文本备选。
///
/// 为什么不用所见文本：从编辑区剪切一段带格式的文字再粘回编辑区时，粘贴走的是
/// 剪贴板的文本格式，去掉 `` ** `` / `<em>` 这些标记后就再也解析不回格式了。
/// 写成源码则粘回本编辑器、或粘到别的 Markdown 工具都能原样还原。
///
/// `sel` 为 (起块, 起字符, 止块, 止字符)（所见文本坐标，顺序不限）。
/// 首尾块按选中区间裁出行内源码；整块被选中时直接用块源码（保留 `# `、`- `
/// 这类块级标记）；代码块按区间裁；表格/公式/图表等原子块整块输出。
pub fn cross_sel_markdown(blocks: &[Block], sel: (usize, usize, usize, usize)) -> String {
    let (a, ac, b, bc) = if (sel.0, sel.1) <= (sel.2, sel.3) {
        (sel.0, sel.1, sel.2, sel.3)
    } else {
        (sel.2, sel.3, sel.0, sel.1)
    };
    let mut parts: Vec<String> = Vec::new();
    for idx in a..=b {
        let Some(block) = blocks.get(idx) else {
            continue;
        };
        let plain_len = block.plain().chars().count();
        let lo = if idx == a { ac.min(plain_len) } else { 0 };
        let hi = if idx == b {
            bc.min(plain_len)
        } else {
            plain_len
        };
        // 连续列表是一个块：整块选中用块源码；部分选中按条目裁内容并保留
        // 选区完整覆盖的条目原来的前缀（`- ` / `1. ` / 任务框 / 引用层级）。
        if let Block::List { items, .. } = block {
            if lo >= hi {
                continue;
            }
            if lo == 0 && hi >= plain_len {
                let src = block.source();
                if !src.is_empty() {
                    parts.push(src.to_string());
                }
            } else {
                let md = list_markdown_range(items, lo, hi, true);
                if !md.is_empty() {
                    parts.push(md);
                }
            }
            continue;
        }
        match block_inlines(block) {
            Some(content) => {
                if lo >= hi {
                    continue;
                }
                if lo == 0 && hi >= plain_len {
                    // 整块选中：块源码才能保住 `# `、`> `、`- ` 这些块级标记。
                    let src = block.source();
                    if !src.is_empty() {
                        parts.push(src.to_string());
                    }
                } else {
                    parts.push(inline_markdown_range(content, lo, hi));
                }
            }
            // 代码块正文逐字符可映射（拖选可以只选其中几行），按区间裁剪。
            None if matches!(block, Block::Code { .. }) => {
                if lo >= hi {
                    continue;
                }
                parts.push(block.plain().chars().skip(lo).take(hi - lo).collect());
            }
            // 其余是表格 / 公式 / 图表 / 目录这类原子块：整块输出。
            None => {
                let src = block.source();
                if !src.is_empty() {
                    parts.push(src.to_string());
                }
            }
        }
    }
    parts.join("\n\n")
}

/// 取块里 [lo, hi) 所见文本对应的 **Markdown 源码片段**（超出范围自动钳住）。
///
/// 删除/替换一段选区时，选区两侧剩下的文字也必须用源码表示，否则选区旁边的
/// 加粗、链接会被 `plain()` 抹成纯文本（剪切中间几个字，整行格式就散了）。
/// 代码块等没有行内树的块退回纯文本切片。
pub fn block_markdown_range(b: &Block, lo: usize, hi: usize) -> String {
    // 列表块的活动缓冲区是「每行一个条目正文」的源码（行前缀由
    // `EditKind::List::rebuild` 补回），所以这里按条目裁行内源码、用 `\n`
    // 拼接，不能再走 `plain()` 把 `**加粗**`、链接等标记抹掉。
    if let Block::List { items, .. } = b {
        return list_markdown_range(items, lo, hi, false);
    }
    match block_inlines(b) {
        Some(content) => inline_markdown_range(content, lo, hi),
        None => {
            let chars: Vec<char> = b.plain().chars().collect();
            let hi = hi.min(chars.len());
            let lo = lo.min(hi);
            chars[lo..hi].iter().collect()
        }
    }
}

/// 裁取列表块 `[lo, hi)` 的 Markdown 片段（字符坐标按整块 `plain()`，项间
/// 是 `\n`）。`with_prefixes` 为真时，被完整选中的条目输出原行源码（保留
/// 列表标记/引用前缀，供复制粘贴）；为假时只输出条目正文源码（供编辑缓冲
/// 区重建，前缀由 `EditKind::List::rebuild` 统一补）。
fn list_markdown_range(
    items: &[ast::ListItem],
    lo: usize,
    hi: usize,
    with_prefixes: bool,
) -> String {
    let mut out = String::new();
    let mut off = 0usize;
    for (ii, item) in items.iter().enumerate() {
        let plen = item.content.iter().map(inline_plain_len).sum::<usize>();
        let end = off.saturating_add(plen);
        let a = lo.max(off);
        let b = hi.min(end);
        if a < b {
            let local_a = a.saturating_sub(off);
            let local_b = b.saturating_sub(off);
            if with_prefixes && local_a == 0 && local_b == plen {
                out.push_str(&item.line);
            } else {
                out.push_str(&inline_markdown_range(&item.content, local_a, local_b));
            }
        }
        // 项间分隔符 `\n` 也是整块 `plain()` 的一个字符：选区包含它时
        // 保留换行（删除「甲乙之间的换行」则会因为两段都不含它而合并成一行）。
        if ii + 1 < items.len() && lo <= end && end < hi {
            out.push('\n');
        }
        off = end.saturating_add(1);
    }
    out
}

/// 块里可按字符区间裁剪的行内内容（标题 / 段落 / 引用 / 列表项 / 提示框 / 脚注）。
fn block_inlines(b: &Block) -> Option<&[Inline]> {
    match b {
        Block::Heading { content, .. }
        | Block::Paragraph { content, .. }
        | Block::Div { content, .. }
        | Block::Quote { content, .. }
        | Block::Footnote { content, .. } => Some(content),
        _ => None,
    }
}

/// 把「某一块中被选中的源码片段」渲染成带格式的 HTML。
/// 选中片段来自编辑缓冲区（标题=纯文字、代码块=纯代码、其余=Markdown 源码），
/// 因此重新解析这段 Markdown 即可保留行内加粗/斜体/代码/链接等格式。
pub fn selected_text_html(block: &Block, text: &str) -> String {
    match block {
        Block::Code { lang, .. } => format!(
            "<pre><code class=\"language-{}\">{}</code></pre>",
            esc(lang),
            esc(text)
        ),
        Block::Diagram { .. } => format!("<pre>{}</pre>", esc(text)),
        Block::Heading { level, .. } => {
            format!("<h{0}>{1}</h{0}>", level, inline_markdown_html(text))
        }
        Block::Quote { .. } => format!("<blockquote>{}</blockquote>", inline_markdown_html(text)),
        Block::List { items, .. } => {
            let indent = items.first().map(|i| i.indent).unwrap_or(0);
            format!(
                "<li style=\"margin-left:{}em\">{}</li>",
                indent / 2,
                inline_markdown_html(text)
            )
        }
        Block::Footnote { .. } => {
            format!(
                "<div class=\"footnote\">{}</div>",
                inline_markdown_html(text)
            )
        }
        // 表格/代码组是结构化块，单独取一段源码无法反映结构；用普通段落承载
        // 选中文本，至少保留行内格式与转义。
        _ => format!("<p>{}</p>", inline_markdown_html(text)),
    }
}

/// 单块内所选字符区间的 HTML 片段（所见文本坐标）。
pub fn block_range_html(block: &Block, a: usize, z: usize) -> String {
    match block {
        Block::Heading { level, content, .. } => {
            format!("<h{0}>{1}</h{0}>", level, inline_html_range(content, a, z))
        }
        Block::Paragraph { content, .. } => {
            format!("<p>{}</p>", inline_html_range(content, a, z))
        }
        Block::Quote { content, .. } => format!(
            "<blockquote>{}</blockquote>",
            inline_html_range(content, a, z)
        ),
        Block::List { items, .. } => format!("<ul>{}</ul>", list_html_range(items, a, z)),
        _ => block_html(block, &[]),
    }
}

pub fn export_html(
    path: Option<&Path>,
    source: &str,
    title: &str,
    dark: bool,
) -> std::io::Result<PathBuf> {
    let target = match path {
        Some(p) => p.with_extension("html"),
        None => std::env::current_dir()?.join("untitled.html"),
    };
    markd_core_media::workspace::write(&target, &to_html(title, source, dark))?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 跨块选区导出的「文本备选」必须是 Markdown 源码：从编辑区剪切一段带格式的
    /// 文字再粘回去，只有源码才解析得回同样格式（纯所见文本会把标记全丢掉）。
    #[test]
    fn cross_sel_markdown_keeps_inline_markers() {
        let src = "**粗体**与<em>斜体</em>和`码`与~~删除~~与[链](https://e.com)尾";
        let blocks = ast::parse(src);
        let len = blocks[0].plain().chars().count();
        // 整块选中：源码原样带出。
        assert_eq!(cross_sel_markdown(&blocks, (0, 0, 0, len)), src);
        // 只选「粗体」两个字：外层 ** 要保留。
        assert_eq!(cross_sel_markdown(&blocks, (0, 0, 0, 2)), "**粗体**");
        // 跨界片段「体和码」：斜体标记跟着补全，行内代码整体带出。
        // 所见下标：粗0 体1 与2 斜3 体4 和5 码6 …
        let md = cross_sel_markdown(&blocks, (0, 4, 0, 7));
        assert_eq!(md, "<em>体</em>和`码`");
    }

    /// 跨块选区：整块选中带块级标记（`# ` / `- `），部分选中只带行内源码。
    #[test]
    fn cross_sel_markdown_keeps_block_markers() {
        let blocks = ast::parse("# 标题**粗**\n\n- 列表`码`项");
        let md = cross_sel_markdown(&blocks, (0, 0, 2, blocks[2].plain().chars().count()));
        assert_eq!(md, "# 标题**粗**\n\n- 列表`码`项");

        let title_only = cross_sel_markdown(&blocks, (0, 0, 0, blocks[0].plain().chars().count()));
        assert_eq!(title_only, "# 标题**粗**");

        // 只选标题里的「标题」两字：不带 `# `，但保留 `**` 之外的原文。
        assert_eq!(cross_sel_markdown(&blocks, (0, 0, 0, 2)), "标题");
    }

    /// 行内区间导出的 Markdown 与「重新解析后再导出 HTML」应当一致：
    /// 保住的格式是真格式，不是摆设。
    #[test]
    fn inline_markdown_range_round_trips_through_html() {
        let inlines = ast::parse_inline("前**粗**中`码`后");
        // 所见下标：前0 粗1 中2 码3 后4。
        let md = inline_markdown_range(&inlines, 1, 4);
        assert_eq!(md, "**粗**中`码`");
        let html = inline_markdown_html(&md);
        assert!(html.contains("<strong>粗</strong>"), "{html}");
        assert!(html.contains("<code>码</code>"), "{html}");
    }

    /// 导出 HTML 的标题 id、目录链接必须和文档里的 `#锚点` 链接同一套 slug：
    /// 统一走 `anchor::Slugger`（GitHub 规则 + 重名后缀），否则导出页里点了
    /// 「插入 → 锚点」生成的链接跳不过去。
    #[test]
    fn exported_heading_ids_match_anchor_slugs() {
        let src = "# Hello World\n\n## 第四节\n\n## 重复\n\n## 重复\n\n[TOC]";
        let blocks = ast::parse(src);
        let slugs: Vec<String> = markd_core_ast::anchor::collect(&blocks)
            .into_iter()
            .filter(|a| !a.explicit)
            .map(|a| a.slug)
            .collect();
        assert_eq!(slugs, vec!["hello-world", "第四节", "重复", "重复-1"]);
        let html = to_html("T", src, false);
        for s in &slugs {
            assert!(
                html.contains(&format!("id=\"{s}\"")),
                "导出 HTML 缺少标题 id {s}"
            );
            assert!(
                html.contains(&format!("href=\"#{s}\"")),
                "目录里缺少指向 {s} 的链接"
            );
        }
    }

    /// 目录只列一、二级标题；三级标题不进入目录，但它的 id 仍正常输出。
    #[test]
    fn exported_toc_lists_only_two_levels() {
        let src = "# 一级\n\n## 二级\n\n### 三级\n\n[TOC]";
        let h = to_html("T", src, false);
        let toc = &h[h.find("<nav class=\"toc\">").expect("应有目录")..];
        let toc = &toc[..toc.find("</nav>").unwrap()];
        assert!(toc.contains("一级"), "{toc}");
        assert!(toc.contains("二级"), "{toc}");
        assert!(!toc.contains("三级"), "目录不应包含三级标题：{toc}");
        assert!(h.contains("id=\"三级\""), "三级标题仍需保留锚点 id");
    }

    #[test]
    fn html_renders_table_caption_as_centered_caption() {
        let src = ": 核心 交付进度\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n";
        let h = to_html("T", src, false);
        assert!(
            h.contains("<table data-caption=\"核心 交付进度\"><caption>核心 交付进度</caption>"),
            "{h}"
        );
        assert!(h.contains("caption{caption-side:top"), "{h}");
    }

    #[test]
    fn html_contains_structure() {
        let src = "# 标题\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\n```rust\nfn main(){}\n```\n";
        let h = to_html("T", src, false);
        assert!(h.contains("<h1"));
        assert!(h.contains("<table>"));
        assert!(h.contains("language-rust"));
        assert!(h.contains("<!doctype html>"));
    }

    /// 五种提示框都导出成带左色条的盒子，而不是裸 `<blockquote>`：
    /// 类名、标题、图标与解析出的语义一一对应，正文 Markdown 照常渲染。
    #[test]
    fn callouts_export_styled_boxes() {
        for kind in CalloutKind::ALL {
            let h = to_html("T", &format!("> {} 小心 **地滑**", kind.marker()), false);
            assert!(h.contains(kind.class()), "{kind:?}: {h}");
            assert!(h.contains("markd-callout-title"), "{kind:?}: {h}");
            assert!(h.contains(kind.title()), "{kind:?}: {h}");
            assert!(h.contains("<svg"), "{kind:?} 应有内联图标: {h}");
            assert!(h.contains("小心 <strong>地滑</strong>"), "{kind:?}: {h}");
            assert!(!h.contains("<blockquote>"), "{kind:?}: {h}");
        }
        let tip = to_html("T", "> [!TIP]\n> 用 `Cmd+P` 打开命令面板", false);
        assert!(tip.contains("<code>Cmd+P</code>"), "{tip}");
    }

    /// 内嵌 HTML 透传：`<span>` / `<div>` 的标签必须原样写进导出的 HTML（样式跟着走），
    /// 标签内部的 Markdown 照常渲染成 HTML；`<hr>` 走 Rule 分支导出 `<hr/>`。
    #[test]
    fn to_html_keeps_embedded_html_tags() {
        let src = "前<span style=\"color:red; font-size:18px\">红色**粗**</span>后\n\n<div style=\"background:#eee; padding:10px;\">提示框<span style=\"color:blue\">蓝</span></div>\n\n<hr>\n\n结束";
        let h = to_html("T", src, false);
        assert!(
            h.contains("<span style=\"color:red; font-size:18px\">红色<strong>粗</strong></span>"),
            "span 标签要原样带出、正文照常渲染: {h}"
        );
        assert!(
            h.contains("<div style=\"background:#eee; padding:10px;\">提示框<span style=\"color:blue\">蓝</span>\n</div>"),
            "div 要写成成对标签包住已渲染的正文: {h}"
        );
        assert!(h.contains("<hr/>"), "hr 标签应导出成分割线: {h}");
        assert!(
            !h.contains("**粗**"),
            "span 内不能漏出 Markdown 字面量: {h}"
        );
        assert!(h.contains("<p>结束</p>"), "hr 之后的段落照常: {h}");
    }

    #[test]
    fn to_html_exports_annotation_with_hover_css() {
        let src = r#"重点<span data-note="A &gt; B" data-tag="设计要点">文字</span>"#;
        let h = to_html("T", src, false);
        assert!(
            h.contains(r#"<span data-note="A &gt; B" data-tag="设计要点">文字</span>"#),
            "批注的 data-* 要原样带出: {h}"
        );
        assert!(
            h.contains("span[data-note]:hover"),
            "导出 HTML 要自带悬停气泡样式: {h}"
        );
        assert!(
            h.contains("attr(data-note)"),
            "气泡内容要取自 data-note: {h}"
        );
    }

    /// 块级导出（拖选复制用的片段 HTML）与整篇导出同一口径：div 带标签、span 带标签。
    #[test]
    fn block_html_keeps_embedded_html_tags() {
        let src = "<div style=\"background:#eee;\">提示<span style=\"color:red\">红</span></div>";
        let blocks = ast::parse(src);
        let h = block_html(&blocks[0], &blocks);
        assert_eq!(
            h, "<div style=\"background:#eee;\">提示<span style=\"color:red\">红</span>\n</div>",
            "{h}"
        );
    }

    /// span 的字符数必须按「只算正文、不算标签」计入口内偏移：
    /// `inline_plain_len` 漏掉这一支时，跨块选区的端点会切错位置。
    #[test]
    fn cross_sel_html_counts_span_body_only() {
        let src = "甲<span style=\"color:red\">乙丙</span>丁";
        let blocks = ast::parse(src);
        // 所见文本是「甲乙丙丁」，全选应拿到四个字的正文与 span 标签。
        let h = cross_sel_html(&blocks, (0, 0, 0, 4));
        assert_eq!(
            h, "<p>甲<span style=\"color:red\">乙丙</span>丁</p>",
            "按所见字符下标切片: {h}"
        );
        // 只选「丙丁」：起点落在 span 内部第二个字，终点在 span 之后。
        let part = cross_sel_html(&blocks, (0, 2, 0, 4));
        assert!(
            part.contains("丙"),
            "起要点在 span 内要拿到那半个 span: {part}"
        );
        assert!(part.contains('丁'), "span 之后的字要跟上: {part}");
    }

    #[test]
    fn cross_sel_html_preserves_block_and_inline_format() {
        let src = "# 标题 **粗**\n\n段落含 `代码` 与 *斜体*\n\n```rust\nfn main(){}\n```\n\n| A | B |\n| --- | --- |\n| 1 | 2 |";
        let blocks = ast::parse(src);
        // 全选：标题 0 到表格末尾
        let last = blocks.len() - 1;
        let h = cross_sel_html(&blocks, (0, 0, last, 100));
        assert!(h.contains("<h1>"), "{h}");
        assert!(h.contains("<strong>粗</strong>"), "{h}");
        assert!(h.contains("<code>代码</code>"), "{h}");
        assert!(h.contains("<em>斜体</em>"), "{h}");
        assert!(h.contains("language-rust"), "{h}");
        assert!(h.contains("<table>"), "{h}");
    }

    #[test]
    fn cross_sel_html_slices_endpoint_inline() {
        let src = "甲乙**粗体丙**丁";
        let blocks = ast::parse(src);
        let content = match &blocks[0] {
            Block::Paragraph { content, .. } => content.clone(),
            _ => panic!("应为段落"),
        };
        // 只选「粗体丙」：所见文本 2..5
        let h = inline_html_range(&content, 2, 5);
        assert_eq!(h, "<strong>粗体丙</strong>", "裁剪应保留加粗标签：{h}");
        // 选「乙粗体」：所见文本 1..4，跨越普通文字与加粗起点
        let h2 = inline_html_range(&content, 1, 4);
        assert!(h2.contains("乙"), "{h2}");
        assert!(h2.contains("<strong>粗体</strong>"), "{h2}");
    }

    #[test]
    fn escapes_html() {
        let h = to_html("T", "<script>alert(1)</script>", false);
        assert!(!h.contains("<script>"));
        assert!(h.contains("&lt;script&gt;"));
    }

    /// 代码组导出成可点击切换的 Tab 结构，两个语言各占一个面板。
    #[test]
    fn code_group_exports_tabs() {
        let src = r#####"````code-group
```java
int a = 1;
```
```python
a = 1
```
````"#####;
        let h = to_html("T", src, false);
        assert!(h.contains("code-group-tabs"), "{h}");
        assert!(h.contains("data-lang=\"java\""), "{h}");
        assert!(h.contains("data-lang=\"python\""), "{h}");
        assert!(
            h.contains("code-group-panel active"),
            "默认第一个面板可见：{h}"
        );
        assert!(h.contains("int a = 1;") && h.contains("a = 1"), "{h}");
    }

    /// 视频围栏导出成 B 站嵌入式播放器 iframe，16:9 容器由 CSS 保证。
    #[test]
    fn video_fence_exports_embed_player() {
        let src = "```video\nhttps://www.bilibili.com/bangumi/play/ep406221\n```";
        let h = to_html("T", src, false);
        assert!(h.contains("<div class=\"video-embed\">"), "{h}");
        assert!(h.contains("<iframe src="), "{h}");
        assert!(h.contains("player.bilibili.com/player.html"), "{h}");
        assert!(h.contains("ep_id=406221"), "{h}");
        // 属性值里的 & 必须转义，否则 HTML 无效
        assert!(h.contains("isOutside=true&amp;"), "{h}");
        assert!(!h.contains("<pre>"), "视频不该导出成代码块：{h}");
        assert!(h.contains("padding-top:56.25%"), "缺少 16:9 容器样式：{h}");
    }

    /// 只有 video/bilibili 标记的围栏才转 iframe：其它语言、认不出的链接都保持代码块。
    #[test]
    fn video_export_falls_back_to_code() {
        // 代码注释里贴 B 站链接是常事，绝不能被当成视频。
        let other = to_html(
            "T",
            "```rust\n// https://www.bilibili.com/video/BV1GJ411x7h7\nfn main(){}\n```",
            false,
        );
        assert!(other.contains("language-rust"), "{other}");
        assert!(!other.contains("<div class=\"video-embed\""), "{other}");
        assert!(!other.contains("<iframe"), "{other}");
        assert!(other.contains("BV1GJ411x7h7"), "{other}");
        let bad = to_html(
            "T",
            "```video\nhttps://example.com/not-bilibili\n```",
            false,
        );
        assert!(bad.contains("language-video"), "{bad}");
        assert!(bad.contains("example.com"), "{bad}");
        assert!(!bad.contains("<iframe"), "{bad}");
    }

    /// 独占一段的附件链接导出成附件条：类型徽标 + 文件名 + 下载 + 新标签页。
    #[test]
    fn attachment_link_exports_file_bar() {
        let src = "[年报 2026.pdf](https://x.com/f/%E5%B9%B4%E6%8A%A5%202026.pdf?v=2&t=1)";
        let h = to_html("T", src, false);
        assert!(h.contains("<div class=\"file-embed\">"), "{h}");
        assert!(h.contains("file-kind\">PDF<"), "{h}");
        assert!(
            h.contains("<span class=\"file-name\">年报 2026.pdf</span>"),
            "{h}"
        );
        assert!(h.contains("download=\"年报 2026.pdf\""), "{h}");
        assert!(h.contains("target=\"_blank\" rel=\"noopener\""), "{h}");
        // 查询串里的 & 在属性值里必须转义
        assert!(h.contains("?v=2&amp;t=1"), "{h}");
        assert!(!h.contains("<p>"), "附件段不该包成普通段落：{h}");
        assert!(h.contains(".file-embed{"), "缺少附件条样式：{h}");
    }

    /// 行内的附件链接、普通网页链接、图片都不能被当成附件卡片。
    #[test]
    fn only_lone_attachment_link_becomes_file_bar() {
        let mixed = to_html("T", "正文 [附件.xlsx](https://x.com/a.xlsx) 结尾", false);
        assert!(mixed.contains("<p>正文"), "{mixed}");
        assert!(!mixed.contains("class=\"file-embed\""), "{mixed}");
        // 链接在段首的夹句同样不是「独占一段」：只看第一个内联元素的实现会在这里翻车
        let leading = to_html("T", "[附件.xlsx](https://x.com/a.xlsx) 结尾", false);
        assert!(
            leading.contains("<p><a href=\"https://x.com/a.xlsx\">"),
            "{leading}"
        );
        assert!(!leading.contains("class=\"file-embed\""), "{leading}");
        let page = to_html("T", "[官网](https://x.com/home)", false);
        assert!(
            page.contains("<p><a href=\"https://x.com/home\">"),
            "{page}"
        );
        assert!(!page.contains("class=\"file-embed\""), "{page}");
        let img = to_html("T", "![](https://x.com/a.png)", false);
        assert!(img.contains("<img"), "{img}");
        assert!(!img.contains("class=\"file-embed\""), "{img}");
    }

    /// 本地绝对路径导出成 `file://`（中文与空格编码），相对路径保持相对、不给 download。
    #[test]
    fn local_attachment_exports_file_url() {
        let abs = to_html("T", "[台账.xlsx](/tmp/台账%201月.xlsx)", false);
        assert!(
            abs.contains("href=\"file:///tmp/%E5%8F%B0%E8%B4%A6%201%E6%9C%88.xlsx\""),
            "{abs}"
        );
        assert!(!abs.contains("download="), "本地链接不给下载属性：{abs}");
        let rel = to_html("T", "[合同.pdf](files/合同.pdf)", false);
        assert!(rel.contains("href=\"files/合同.pdf\""), "{rel}");
    }

    /// 复制为富文本走 block_html：附件同样要出附件条，不能退化成裸链接。
    #[test]
    fn block_html_renders_attachment() {
        let blocks = ast::parse("[包.tar.gz](https://x.com/dl/包.tar.gz)");
        let h = block_html(&blocks[0], &blocks);
        assert!(h.contains("file-embed"), "{h}");
        assert!(h.contains("压缩包"), "{h}");
    }

    /// 硬换行导出的三种落点：段落、表格单元格、富文本片段都要出 `<br/>`，
    /// 不能在导出/复制这一层退化成空格或被吞掉。
    #[test]
    fn hard_break_exports_as_br() {
        let para = to_html("T", "上文<br>下文", false);
        assert!(para.contains("上文<br/>下文"), "{para}");
        let table = to_html("T", "| A | B |\n| --- | --- |\n| 甲<br>乙 | 丙 |", false);
        assert!(table.contains("甲<br/>乙"), "{table}");
        let blocks = ast::parse("甲<br>乙");
        let rich = block_html(&blocks[0], &blocks);
        assert!(rich.contains("甲<br/>乙"), "{rich}");
        // 跨块选区复制走的是另一套区间输出（inline_html_range），同样要留标签
        let sel = cross_sel_html(&blocks, (0, 0, 0, 100));
        assert!(sel.contains("甲<br/>乙"), "{sel}");
    }

    #[test]
    fn export_keeps_underline_color_style() {
        let h = to_html(
            "T",
            r##"<u style="text-decoration-color:#ef4444">红字</u>"##,
            false,
        );
        assert!(
            h.contains(r##"<u style="text-decoration-color:#ef4444">红字</u>"##),
            "{h}"
        );
        let h2 = to_html("T", "<u>普通</u>", false);
        assert!(h2.contains("<u>普通</u>"), "{h2}");
    }

    #[test]
    fn export_figure_keeps_align_width_and_caption() {
        let md = "<figure style=\"text-align: right\">\n<img src=\"a.png\" alt=\"图\" width=\"300\" />\n<figcaption>图 1 &amp; 说明</figcaption>\n</figure>";
        let html = to_html("T", md, false);
        assert!(html.contains("text-align: right"), "{html}");
        assert!(
            html.contains("<img src=\"a.png\" alt=\"图\" width=\"300\" />"),
            "{html}"
        );
        assert!(
            html.contains("<figcaption>图 1 &amp; 说明</figcaption>"),
            "{html}"
        );
    }

    #[test]
    fn list_block_partial_selection_keeps_inline_and_line_prefixes() {
        let src = "- **甲乙**\n- 丙";
        let blocks = ast::parse(src);
        assert_eq!(blocks.len(), 1, "连续列表应是一个块");
        // 所见文本：甲(0) 乙(1) \n(2) 丙(3)。
        assert_eq!(
            cross_sel_markdown(&blocks, (0, 1, 0, 4)),
            "**乙**\n- 丙",
            "复制列表部分选区要保留粗体标记、项间换行与完整条目的列表前缀"
        );
        assert_eq!(
            cross_sel_markdown(&blocks, (0, 0, 0, 4)),
            src,
            "整块选中直接输出块源码"
        );
        // 编辑缓冲区的两段切片：行内标记不能丢，选区外的项间换行要保留。
        let list = &blocks[0];
        assert_eq!(block_markdown_range(list, 0, 1), "**甲**");
        assert_eq!(block_markdown_range(list, 2, 4), "\n丙");
    }

    #[test]
    fn exported_html_masks_sensitive_code_without_leaking_secret() {
        let src = "```js\nconst API_KEY = \"sk-abcdefghijklmnop1234\"; // markd:mask\nconst token = \"sk-zyxwvutsrqponmlk1234\";\n```\n";
        let h = to_html("T", src, false);
        assert!(
            !h.contains("sk-abcdefghijklmnop1234"),
            "整行标记内容不应泄漏"
        );
        assert!(
            !h.contains("sk-zyxwvutsrqponmlk1234"),
            "自动识别密钥不应泄漏"
        );
        assert!(!h.contains("markd:mask"), "显式标记不应出现在导出结果中");
        assert!(h.contains('•'), "遮蔽后应输出圆点占位");
    }
}
