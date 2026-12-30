//! Author: aurelianus <aurelianus@126.com>

//! 自研 Markdown 解析器：块级 + 行内，完全不依赖第三方解析库。
//!
//! 设计要点：每个 [`Block`] 都保留自己的原始 `source`，这样编辑器可以在
//! 「当前块显示源码、其余块渲染成富文本」的 Hybrid View 之间无损往返。

#[derive(Clone, Debug, PartialEq)]
pub enum Inline {
    Text(String),
    Strong(Vec<Inline>),
    Emph(Vec<Inline>),
    Strike(Vec<Inline>),
    /// 下划线：`<u>文字</u>` 或带颜色的 `<u style="text-decoration-color:#ef4444">文字</u>`；
    /// `color` 为规整后的小写 `#rrggbb`，`None` 表示跟随正文颜色。
    Underline {
        color: Option<String>,
        content: Vec<Inline>,
    },
    Highlight(Vec<Inline>),
    /// 上标：`<sup>…</sup>`（选区快捷栏「上标」写入）。
    Sup(Vec<Inline>),
    /// 下标：`<sub>…</sub>`（选区快捷栏「下标」写入）。
    Sub(Vec<Inline>),
    Code(String),
    /// 带样式的行内代码芯片：源码为 `<code class="ic-chip" data-ic-preset="…">文字</code>`。
    /// 预设与自定义样式保存在 [`crate::inline_code::InlineCodeStyle`] 里。
    CodeChip {
        text: String,
        style: crate::inline_code::InlineCodeStyle,
    },
    Link {
        label: Vec<Inline>,
        url: String,
    },
    Image {
        alt: String,
        url: String,
        /// 可选显示宽度（像素）：来自图片后的 `{width=300}` 属性，
        /// 鼠标拖动缩放时写回源码。
        width: Option<u32>,
    },
    Math(String),
    Wiki(String),
    Footnote(String),
    /// 内嵌 HTML 的 `<span style="color:red; font-size:18px">文字</span>`。
    /// `tag` 存开始标签原文（导出时原样写回，`class` 之类的自定义属性不会丢），
    /// 渲染层用 [`crate::html_style::style_of`] 现读颜色与字号。
    Span {
        tag: String,
        content: Vec<Inline>,
    },
    /// 内嵌 HTML 的显式锚点：`<a id="…"></a>` / `<a name="…"></a>`。
    ///
    /// 存整段标签原文，导出时原样写回；**所见文本里没有它**（`plain()` 为空），
    /// 渲染态也不画——它就是给「插入 → 锚点」和别处粘来的文档当一个跳转落点用。
    /// 以前这种标签会被当普通文字渲染，文档里一眼就能看到 `<a id="x"></a>`。
    Anchor(String),
    Break,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListItem {
    pub indent: usize,
    pub marker: String,
    pub checked: Option<bool>,
    pub content: Vec<Inline>,
    pub line: String,
    /// 引用层级：> 0 表示这项列表写在引用内部（`> - 项`），
    /// 渲染/编辑时左侧沿用引用竖线与背景，源码每行保留 `>` 前缀。
    pub quote: usize,
}

/// 带图注 / 对齐的图片容器 `<figure>…</figure>` 的解析结果。
///
/// 源码里用 HTML 承载（Markdown 本身没有对齐与图注语法）：
/// ```html
/// <figure style="text-align: center">
/// <img src="assets/a.png" alt="说明" width="420" />
/// <figcaption>图 1：示例</figcaption>
/// </figure>
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FigureInfo {
    pub tag: String,
    pub alt: String,
    pub url: String,
    pub width: Option<u32>,
    pub align: Align,
    /// 图注原文（去掉 `<figcaption>` 外壳）；空串表示没有图注。
    pub caption: String,
}

/// 以这个开始标签开头的是不是 `<figure>` 容器。
pub fn is_figure_tag(tag: &str) -> bool {
    let t = tag.trim_start();
    let Some(rest) = t.strip_prefix('<') else {
        return false;
    };
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    name.eq_ignore_ascii_case("figure")
}

fn align_from_figure_tag(tag: &str) -> Align {
    let lower = tag.to_ascii_lowercase();
    let compact: String = lower.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.contains("text-align:left")
        || compact.contains("align=\"left\"")
        || compact.contains("align='left'")
        || compact.contains("align=left")
    {
        return Align::Left;
    }
    if compact.contains("text-align:right")
        || compact.contains("align=\"right\"")
        || compact.contains("align='right'")
        || compact.contains("align=right")
    {
        return Align::Right;
    }
    Align::Center
}

/// 解析 `<figure>` 容器：返回首张图片、对齐方式与图注原文。
/// 找不到合法 `<img>` 时返回 None（当普通 HTML 盒子处理）。
pub fn figure_info(source: &str) -> Option<FigureInfo> {
    let text = source.trim_start();
    let (tag, after) = open_tag_at(text, "figure")?;
    let close = find_ci(text, after, "</figure>")?;
    let body = &text[after..close];
    let img_at = find_ci(body, 0, "<img")?;
    let gt = body[img_at..].find('>')? + img_at;
    let (alt, url, width) = parse_html_img_tag(&body[img_at..=gt])?;
    let caption = find_ci(body, 0, "<figcaption")
        .and_then(|start| {
            let gt = body[start..].find('>')? + start;
            let end = find_ci(body, gt + 1, "</figcaption>")?;
            Some(html_unescape_basic(body[gt + 1..end].trim()))
        })
        .unwrap_or_default();
    Some(FigureInfo {
        tag: tag.to_string(),
        alt,
        url,
        width,
        align: align_from_figure_tag(tag),
        caption,
    })
}

/// 仅还原 `<figure>` 写入时转义过的基础 HTML 实体（图注回到原文再渲染 / 再编辑，
/// 否则二次保存会把 `&amp;` 再转成 `&amp;amp;`）。
fn html_unescape_basic(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// 图注容器在所见文本里的内容：图片 alt + 图注。
fn figure_plain_text(info: &FigureInfo) -> String {
    let mut s = info.alt.clone();
    if !info.caption.is_empty() {
        if !s.is_empty() {
            s.push('\n');
        }
        plain_inline(&info.caption, &mut s);
    }
    s
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagramKind {
    Mermaid,
    Flow,
    Sequence,
    Gantt,
    /// 原生思维导图：```mindmap 围栏，正文是缩进大纲 + @style 指令行。
    MindMap,
    /// 原生 Git 图：```gitgraph 围栏，正文是自研的提交 / 分支事件序列。
    GitGraph,
    /// 原生架构图：```architecture 围栏，正文是 @node / @edge 指令。
    Architecture,
    /// 活表：```livetable 围栏，正文是一行 JSON（模板/字段/记录）。
    LiveTable,
}

/// 代码组里的一个语言标签：语言名 + 该标签下的代码。
///
/// 源码用四反引号的外层围栏表示：
/// ````text
/// ````code-group
/// ```java
/// ...
/// ```
/// ```python
/// ...
/// ```
/// ````
/// ````
#[derive(Clone, Debug, PartialEq)]
pub struct CodeGroupItem {
    pub lang: String,
    pub code: String,
}

/// 大文档共享的整篇文本：既可以是接管来的 `String`，也可以是 mmap 的文件。
///
/// `text` 是指向 backing 的切片，生命周期靠 unsafe 延长到 `'static`；**只在
/// `SharedText` 自身存活期间通过 `as_str()` 取出**，backing 与它同生共死，
/// 因此不会悬垂。这样避免每次取块源码都重新做一遍整篇 UTF-8 校验。
pub struct SharedText {
    // SAFETY: 这个字段只负责让 Arc<String>/Arc<Mmap> 与 text 同生共死，
    // 本身不会被读取；删掉会让上面的 &'static str 变成悬垂指针。
    #[allow(dead_code)]
    backing: Backing,
    text: &'static str,
}

// 两个字段都只负责持有底层内存、延长 text 的生命周期，本身不会被读取。
#[allow(dead_code)]
enum Backing {
    String(std::sync::Arc<String>),
    Mapped(std::sync::Arc<memmap2::Mmap>),
}

impl SharedText {
    pub fn from_string(s: String) -> Self {
        let backing = Backing::String(std::sync::Arc::new(s));
        let slice: &str = match &backing {
            Backing::String(v) => v.as_str(),
            Backing::Mapped(_) => unreachable!(),
        };
        // SAFETY: backing 与 text 同在本结构体里，只要 Self 存活，Arc 的堆内存就不释放。
        let text: &'static str = unsafe { std::mem::transmute(slice) };
        Self { backing, text }
    }

    /// 把文件映射成整篇文本；UTF-8 在这里校验一次，之后所有块直接切片。
    pub fn from_path(path: &std::path::Path) -> std::io::Result<Self> {
        let file = std::fs::File::open(path)?;
        if file.metadata()?.len() == 0 {
            return Ok(Self::from_string(String::new()));
        }
        // SAFETY: 映射期间调用方不修改文件；映射只读，文件被截断/改写属调用方契约。
        let map = std::sync::Arc::new(unsafe { memmap2::MmapOptions::new().map(&file)? });
        std::str::from_utf8(&map[..])
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let slice: &str = unsafe { std::str::from_utf8_unchecked(&map[..]) };
        // SAFETY: 同 from_string，Arc<Mmap> 与切片同生共死。
        let text: &'static str = unsafe { std::mem::transmute(slice) };
        Ok(Self {
            backing: Backing::Mapped(map),
            text,
        })
    }

    pub fn as_str(&self) -> &str {
        self.text
    }
}

// `&'static str` 与 Arc<Mmap>/Arc<String> 都是 Send + Sync。
unsafe impl Send for SharedText {}
unsafe impl Sync for SharedText {}

/// 块的原始源码。
///
/// 小文档走 `Owned(String)`，编辑时可直接改；大文档打开时走 `Shared`，
/// 只持有整篇共享文本与字节区间，866 万个块不再各拷一份源码。
#[derive(Clone)]
pub enum SourceText {
    Owned(String),
    Shared {
        text: std::sync::Arc<SharedText>,
        start: usize,
        end: usize,
    },
}

impl SourceText {
    pub fn as_str(&self) -> &str {
        match self {
            SourceText::Owned(s) => s,
            SourceText::Shared { text, start, end } => &text.as_str()[*start..*end],
        }
    }

    /// 共享源码表示「行内内容尚未构建」，由渲染路径按需补全。
    pub fn is_shared(&self) -> bool {
        matches!(self, SourceText::Shared { .. })
    }
}

impl std::fmt::Debug for SourceText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.as_str().fmt(f)
    }
}

impl PartialEq for SourceText {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for SourceText {}

impl From<String> for SourceText {
    fn from(s: String) -> Self {
        SourceText::Owned(s)
    }
}

impl From<&str> for SourceText {
    fn from(s: &str) -> Self {
        SourceText::Owned(s.to_string())
    }
}

/// 提示框的源码语法是 GitHub 风格引用提示：`> [!NOTE]` / `> [!TIP]` 等标记起的
/// 连续引用行。解析后复用 `Block::Div` 承载（多行块、编辑态露源码），用 tag
/// 与用户自己写的 `<div>` 区分；渲染与导出都按 tag 认领，不另加 Block 变体。
pub const NOTE_CALLOUT_TAG: &str = "div class=\"markd-callout markd-callout-note\"";
pub const TIP_CALLOUT_TAG: &str = "div class=\"markd-callout markd-callout-tip\"";
pub const IMPORTANT_CALLOUT_TAG: &str = "div class=\"markd-callout markd-callout-important\"";
pub const CAUTION_CALLOUT_TAG: &str = "div class=\"markd-callout markd-callout-caution\"";
pub const WARNING_CALLOUT_TAG: &str = "div class=\"markd-callout markd-callout-warning\"";

/// 提示框的五种语义，与「插入」选项卡下拉里的五项一一对应。
/// 旧文档里的 `[!WARNING]` / `[!TIP]` 原样兼容，只是标题换成更明确的说法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalloutKind {
    Note,
    Tip,
    Important,
    Caution,
    Warning,
}

impl CalloutKind {
    /// 下拉顺序：提醒 / 建议 / 重要 / 注意 / 警告。
    pub const ALL: [CalloutKind; 5] = [
        CalloutKind::Note,
        CalloutKind::Tip,
        CalloutKind::Important,
        CalloutKind::Caution,
        CalloutKind::Warning,
    ];

    /// 源码里的 GitHub 风格标记，如 `[!NOTE]`。
    pub fn marker(self) -> &'static str {
        match self {
            CalloutKind::Note => "[!NOTE]",
            CalloutKind::Tip => "[!TIP]",
            CalloutKind::Important => "[!IMPORTANT]",
            CalloutKind::Caution => "[!CAUTION]",
            CalloutKind::Warning => "[!WARNING]",
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            CalloutKind::Note => NOTE_CALLOUT_TAG,
            CalloutKind::Tip => TIP_CALLOUT_TAG,
            CalloutKind::Important => IMPORTANT_CALLOUT_TAG,
            CalloutKind::Caution => CAUTION_CALLOUT_TAG,
            CalloutKind::Warning => WARNING_CALLOUT_TAG,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            CalloutKind::Note => "提醒内容",
            CalloutKind::Tip => "建议内容",
            CalloutKind::Important => "重要内容",
            CalloutKind::Caution => "注意内容",
            CalloutKind::Warning => "警告内容",
        }
    }

    /// HTML 导出的语义类名。
    pub fn class(self) -> &'static str {
        match self {
            CalloutKind::Note => "markd-callout-note",
            CalloutKind::Tip => "markd-callout-tip",
            CalloutKind::Important => "markd-callout-important",
            CalloutKind::Caution => "markd-callout-caution",
            CalloutKind::Warning => "markd-callout-warning",
        }
    }
}

/// 这个 `<div>` 是哪一类提示框；普通 HTML 盒子返回 None。
pub fn callout_kind(tag: &str) -> Option<CalloutKind> {
    CalloutKind::ALL.into_iter().find(|kind| kind.tag() == tag)
}

/// 兼容旧调用：只关心「是不是警告框」。
pub fn is_warning_callout(tag: &str) -> bool {
    callout_kind(tag) == Some(CalloutKind::Warning)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading {
        level: u8,
        content: Vec<Inline>,
        source: SourceText,
    },
    Paragraph {
        content: Vec<Inline>,
        source: SourceText,
    },
    /// 内嵌 HTML 的 `<div style="background:#eee; padding:10px">提示框</div>`：
    /// 一段带自定义背景与内边距的块级容器，渲染态画成盒子，编辑态露出源码。
    /// `tag` 是开始标签原文，`content` 是标签内部的行内树，`source` 是整段原文。
    Div {
        tag: String,
        content: Vec<Inline>,
        source: SourceText,
    },
    Quote {
        level: usize,
        content: Vec<Inline>,
        source: SourceText,
    },
    List {
        items: Vec<ListItem>,
        source: SourceText,
    },
    Code {
        lang: String,
        code: String,
        source: SourceText,
        /// 引用层级：> 0 表示这段代码块写在引用内部（`> ```…`），
        /// 渲染时左侧带引用竖线，源码里的每一行都保留 `>` 前缀。
        quote: usize,
    },
    /// 代码组：同一个代码区用 Tab 切换多种语言（如 Java / Python）。
    CodeGroup {
        items: Vec<CodeGroupItem>,
        source: SourceText,
        /// 引用层级：> 0 表示代码组写在引用内部（`> ````code-group`），
        /// 源码每一行都带 `>` 前缀。
        quote: usize,
    },
    Table {
        /// 可选表格标题（Pandoc table_captions 的 `: 标题` 行，固定位于表格上方）。
        /// 空串表示没有标题。
        caption: String,
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
        align: Vec<Align>,
        source: SourceText,
    },
    /// 动态数据块（活表）：标准 GFM 表格 + 紧随其后的 `^ live-table ...` 元数据行。
    ///
    /// 与普通 [`Block::Table`] 在 AST 层就分开：源码模式直接展示表格与 `^` 行，
    /// 即时渲染模式走活表管线并隐藏 `^` 行；用户删掉 `^` 行即自动降级为普通表格。
    /// `head` / `rows` / `align` 保留表格解析结果，供搜索统计与 HTML 导出降级展示。
    LiveTable {
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
        align: Vec<Align>,
        /// `^` 元数据行原文（已 trim）。
        meta: String,
        source: SourceText,
    },
    Rule {
        source: SourceText,
    },
    Math {
        tex: String,
        source: SourceText,
    },
    Diagram {
        kind: DiagramKind,
        code: String,
        source: SourceText,
    },
    FrontMatter {
        yaml: String,
        source: SourceText,
    },
    Footnote {
        id: String,
        content: Vec<Inline>,
        source: SourceText,
    },
    Toc {
        source: SourceText,
    },
    Blank {
        source: SourceText,
    },
}

impl Block {
    fn source_ref(&self) -> &SourceText {
        match self {
            Block::Heading { source, .. }
            | Block::Paragraph { source, .. }
            | Block::Div { source, .. }
            | Block::Quote { source, .. }
            | Block::List { source, .. }
            | Block::Code { source, .. }
            | Block::CodeGroup { source, .. }
            | Block::Table { source, .. }
            | Block::LiveTable { source, .. }
            | Block::Rule { source }
            | Block::Math { source, .. }
            | Block::Diagram { source, .. }
            | Block::FrontMatter { source, .. }
            | Block::Footnote { source, .. }
            | Block::Toc { source }
            | Block::Blank { source } => source,
        }
    }

    pub fn source(&self) -> &str {
        self.source_ref().as_str()
    }

    /// 共享源码的块还没建行内树；渲染前必须先补全。
    pub fn needs_inline(&self) -> bool {
        self.source_ref().is_shared()
            && matches!(
                self,
                Block::Heading { .. }
                    | Block::Paragraph { .. }
                    | Block::Div { .. }
                    | Block::Quote { .. }
                    | Block::Footnote { .. }
                    | Block::List { .. }
                    | Block::Table { .. }
                    | Block::LiveTable { .. }
            )
    }

    /// 整块替换源码（编辑器写回用）。写回后源码变成独占，不再共享原文。
    pub fn set_source(&mut self, new_src: String) {
        match self {
            Block::Heading { source, .. }
            | Block::Paragraph { source, .. }
            | Block::Div { source, .. }
            | Block::Quote { source, .. }
            | Block::List { source, .. }
            | Block::Code { source, .. }
            | Block::CodeGroup { source, .. }
            | Block::Table { source, .. }
            | Block::LiveTable { source, .. }
            | Block::Rule { source }
            | Block::Math { source, .. }
            | Block::Diagram { source, .. }
            | Block::FrontMatter { source, .. }
            | Block::Footnote { source, .. }
            | Block::Toc { source }
            | Block::Blank { source } => *source = SourceText::Owned(new_src),
        }
    }

    /// 多行块在编辑器里使用多行 TextEdit，Enter 用于块内换行。
    pub fn is_multiline(&self) -> bool {
        matches!(
            self,
            Block::Code { .. }
                | Block::CodeGroup { .. }
                | Block::Table { .. }
                | Block::LiveTable { .. }
                | Block::Diagram { .. }
                | Block::Math { .. }
                | Block::FrontMatter { .. }
                | Block::Div { .. }
        )
    }

    pub fn heading(&self) -> Option<(u8, String)> {
        match self {
            Block::Heading { level, content, .. } => {
                let title = if self.needs_inline() {
                    let body = heading(self.source().trim_end())
                        .map(|(_, b)| b)
                        .unwrap_or("");
                    let mut out = String::new();
                    plain_inline(body, &mut out);
                    out
                } else {
                    inline_plain(content)
                };
                Some((*level, title))
            }
            _ => None,
        }
    }

    pub fn plain(&self) -> String {
        if self.needs_inline() {
            return self.plain_from_source();
        }
        match self {
            Block::Div { tag, source, .. } if is_figure_tag(tag) => figure_info(source.as_str())
                .map(|f| figure_plain_text(&f))
                .unwrap_or_default(),
            Block::Heading { content, .. }
            | Block::Paragraph { content, .. }
            | Block::Div { content, .. }
            | Block::Quote { content, .. }
            | Block::Footnote { content, .. } => inline_plain(content),
            Block::List { items, .. } => items
                .iter()
                .map(|i| inline_plain(&i.content))
                .collect::<Vec<_>>()
                .join("\n"),
            Block::Code { code, .. } | Block::Diagram { code, .. } => code.clone(),
            Block::CodeGroup { items, .. } => items
                .iter()
                .map(|i| i.code.as_str())
                .collect::<Vec<_>>()
                .join("\n\n"),
            Block::Math { tex, .. } => tex.clone(),
            Block::Table {
                caption,
                head,
                rows,
                ..
            } => {
                let mut parts: Vec<String> = Vec::new();
                if !caption.is_empty() {
                    parts.push(caption.clone());
                }
                parts.extend(head.iter().map(|c| inline_plain(c)));
                for row in rows {
                    parts.extend(row.iter().map(|c| inline_plain(c)));
                }
                parts.join(" ")
            }
            Block::LiveTable { head, rows, .. } => {
                let mut parts: Vec<String> = head.iter().map(|c| inline_plain(c)).collect();
                for row in rows {
                    parts.extend(row.iter().map(|c| inline_plain(c)));
                }
                parts.join(" ")
            }
            _ => String::new(),
        }
    }

    /// 选区（纯文本字符区间 `a..z`）是否落在代码内容里：代码块、代码组、
    /// Front Matter、图表围栏，或者行内代码片段。用于抑制选区上方的快捷格式栏。
    pub fn selection_in_code(&self, a: usize, z: usize) -> bool {
        if a >= z {
            return false;
        }
        if matches!(
            self,
            Block::Code { .. }
                | Block::CodeGroup { .. }
                | Block::FrontMatter { .. }
                | Block::Diagram { .. }
        ) {
            return true;
        }
        let ranges = self.inline_code_ranges();
        ranges.iter().any(|(s, e)| a < *e && *s < z)
    }

    /// 整块是否只承载图片：单张 / 多张连续图片的段落，或 `<figure>` 图注块。
    /// 选中图片块时不弹「选中文字」行内格式快捷栏（图片没有行内文字格式可套）。
    pub fn is_image_only(&self) -> bool {
        let only_images = |c: &[Inline]| {
            c.iter().any(|i| matches!(i, Inline::Image { .. }))
                && c.iter()
                    .all(|i| matches!(i, Inline::Image { .. } | Inline::Break))
        };
        match self {
            Block::Paragraph {
                content, source, ..
            } => {
                if !content.is_empty() {
                    only_images(content)
                } else {
                    // 懒解析 / 刚编辑过的块 `content` 可能还是空的：按段落源码兜底解析一次。
                    only_images(&parse_inline(source.as_str()))
                }
            }
            Block::Div { tag, source, .. } => {
                is_figure_tag(tag) && figure_info(source.as_str()).is_some()
            }
            _ => false,
        }
    }

    /// 块内所有行内代码 `Inline::Code` 在 `plain()` 中的字符区间。
    pub fn inline_code_ranges(&self) -> Vec<(usize, usize)> {
        // 快开模式下块源码共享原文、行内树尚未构建：从源码剥离标记后按
        // 所见文本下标收集，不能直接拿源码字符位置充当 plain 下标（行首标记、
        // 加粗/链接等隐藏标记都会让后续位置整体偏移）。
        if self.needs_inline() {
            return self.inline_code_ranges_from_source();
        }
        let mut out = Vec::new();
        let mut cursor = 0usize;
        match self {
            Block::Heading { content, .. }
            | Block::Paragraph { content, .. }
            | Block::Div { content, .. }
            | Block::Quote { content, .. }
            | Block::Footnote { content, .. } => {
                inline_code_ranges_with(content, &mut cursor, &mut out)
            }
            Block::List { items, .. } => {
                for (n, item) in items.iter().enumerate() {
                    if n > 0 {
                        cursor += 1;
                    }
                    inline_code_ranges_with(&item.content, &mut cursor, &mut out);
                }
            }
            Block::Table {
                caption,
                head,
                rows,
                ..
            } => {
                if !caption.is_empty() {
                    cursor += caption.chars().count() + 1;
                }
                for cell in head {
                    inline_code_ranges_with(cell, &mut cursor, &mut out);
                    cursor += 1;
                }
                for row in rows {
                    for cell in row {
                        inline_code_ranges_with(cell, &mut cursor, &mut out);
                        cursor += 1;
                    }
                }
            }
            Block::LiveTable { head, rows, .. } => {
                for cell in head {
                    inline_code_ranges_with(cell, &mut cursor, &mut out);
                    cursor += 1;
                }
                for row in rows {
                    for cell in row {
                        inline_code_ranges_with(cell, &mut cursor, &mut out);
                        cursor += 1;
                    }
                }
            }
            _ => {}
        }
        out
    }

    /// 共享源码块的行内代码区间（按 `plain()` 字符下标）。
    fn inline_code_ranges_from_source(&self) -> Vec<(usize, usize)> {
        let src = self.source();
        let mut out = Vec::new();
        let mut cursor = 0usize;
        match self {
            Block::Heading { .. } => {
                if let Some((_, body)) = heading(src.trim_end()) {
                    inline_code_ranges_in_plain(body, &mut cursor, &mut out);
                }
            }
            Block::Paragraph { .. } => {
                inline_code_ranges_in_plain(src, &mut cursor, &mut out);
            }
            Block::Div { tag, .. } if callout_kind(tag).is_some() => {
                for (n, line) in src.lines().enumerate() {
                    let Some((_, body)) = quote_level(line) else {
                        continue;
                    };
                    if n == 0
                        && let Some((_, marker)) = callout_marker(body)
                    {
                        let rest = body.trim_start()[marker..].trim();
                        inline_code_ranges_in_plain(rest, &mut cursor, &mut out);
                    } else {
                        inline_code_ranges_in_plain(body, &mut cursor, &mut out);
                    }
                }
            }
            Block::Div { tag, .. } if is_figure_tag(tag) => {
                if let Some(info) = figure_info(src) {
                    cursor += info.alt.chars().count();
                    inline_code_ranges_in_plain(&info.caption, &mut cursor, &mut out);
                }
            }
            Block::Div { .. } => {
                if let Some(body) = div_body(src.trim_start()) {
                    inline_code_ranges_in_plain(body, &mut cursor, &mut out);
                }
            }
            Block::Quote { .. } => {
                if let Some((_, body)) = quote_level(src.trim_end()) {
                    inline_code_ranges_in_plain(body, &mut cursor, &mut out);
                }
            }
            Block::Footnote { .. } => {
                if let Some((_, body)) = footnote_def(src.trim_end()) {
                    inline_code_ranges_in_plain(body, &mut cursor, &mut out);
                }
            }
            Block::List { .. } => {
                for (n, line) in src.lines().enumerate() {
                    if n > 0 {
                        cursor += 1;
                    }
                    let body = quote_level_code(line).map(|(_, b)| b).unwrap_or(line);
                    if let Some((_, _, _, body)) = list_marker(body) {
                        inline_code_ranges_in_plain(body, &mut cursor, &mut out);
                    }
                }
            }
            Block::Table { caption, .. } => {
                let mut first = true;
                if !caption.is_empty() {
                    cursor += caption.chars().count();
                    first = false;
                }
                let mut lines = src.lines();
                while let Some(line) = lines.next() {
                    if line.contains('|') {
                        let mut emit =
                            |line: &str, cursor: &mut usize, out: &mut Vec<(usize, usize)>| {
                                for cell in split_cells(line) {
                                    if !first {
                                        *cursor += 1;
                                    }
                                    first = false;
                                    inline_code_ranges_in_plain(&cell, cursor, out);
                                }
                            };
                        emit(line, &mut cursor, &mut out);
                        for line in lines.skip(1) {
                            emit(line, &mut cursor, &mut out);
                        }
                        break;
                    }
                }
            }
            Block::LiveTable { .. } => {
                let mut first = true;
                let mut emit = |line: &str, cursor: &mut usize, out: &mut Vec<(usize, usize)>| {
                    if line.trim_start().starts_with('^') {
                        return;
                    }
                    for cell in split_cells(line) {
                        if !first {
                            *cursor += 1;
                        }
                        first = false;
                        inline_code_ranges_in_plain(&cell, cursor, out);
                    }
                };
                if let Some(head) = src.split('\n').next() {
                    emit(head, &mut cursor, &mut out);
                }
                for line in src.split('\n').skip(2) {
                    emit(line, &mut cursor, &mut out);
                }
            }
            _ => {}
        }
        out
    }

    /// 共享源码（行内树尚未构建）时，直接从源码剥离标记得到纯文本。
    /// 语义与上面走行内树的分支一致，供首次打开的统计与大纲使用。
    fn plain_from_source(&self) -> String {
        let mut out = String::new();
        self.plain_from_source_into(&mut out);
        out
    }

    /// 同上，但直接写入调用方提供的接收器，避免每个块分配一次 String。
    pub fn plain_from_source_into<S: PlainSink>(&self, out: &mut S) {
        let src = self.source();
        match self {
            Block::Heading { .. } => {
                if let Some((_, body)) = heading(src.trim_end()) {
                    plain_inline(body, out);
                }
            }
            Block::Paragraph { .. } => plain_inline(src, out),
            // 内嵌 div：剥掉成对标签，正文按行内规则剥离标记，与走行内树的分支同口径。
            // 提示框源码是 `> [!NOTE]` 等引用行，没有 `</div>`，单独按引用剥前缀。
            Block::Div { tag, .. } if callout_kind(tag).is_some() => {
                for (n, line) in src.lines().enumerate() {
                    let Some((_, body)) = quote_level(line) else {
                        continue;
                    };
                    if n == 0
                        && let Some((_, marker)) = callout_marker(body)
                    {
                        // 标记行只吃掉 `[!NOTE]` 等标记，后面若写了文字仍是正文。
                        let rest = body.trim_start()[marker..].trim();
                        plain_inline(rest, out);
                    } else {
                        plain_inline(body, out);
                    }
                }
            }
            Block::Div { tag, .. } if is_figure_tag(tag) => {
                if let Some(info) = figure_info(src) {
                    out.push_plain(&figure_plain_text(&info));
                }
            }
            Block::Div { .. } => {
                if let Some(body) = div_body(src.trim_start()) {
                    plain_inline(body, out);
                }
            }
            Block::Quote { .. } => {
                if let Some((_, body)) = quote_level(src.trim_end()) {
                    plain_inline(body, out);
                }
            }
            Block::Footnote { .. } => {
                if let Some((_, body)) = footnote_def(src.trim_end()) {
                    plain_inline(body, out);
                }
            }
            Block::List { .. } => {
                for (n, line) in src.lines().enumerate() {
                    if n > 0 {
                        out.push_plain("\n");
                    }
                    let body = quote_level_code(line).map(|(_, b)| b).unwrap_or(line);
                    if let Some((_, _, _, body)) = list_marker(body) {
                        plain_inline(body, out);
                    }
                }
            }
            Block::Table { caption, .. } => {
                let mut first = true;
                if !caption.is_empty() {
                    out.push_plain(caption);
                    first = false;
                }
                let mut lines = src.lines();
                while let Some(line) = lines.next() {
                    if line.contains('|') {
                        let mut emit = |line: &str, out: &mut S| {
                            for cell in split_cells(line) {
                                if !first {
                                    out.push_plain(" ");
                                }
                                first = false;
                                plain_inline(&cell, out);
                            }
                        };
                        emit(line, out);
                        for line in lines.skip(1) {
                            emit(line, out);
                        }
                        break;
                    }
                }
            }
            Block::LiveTable { .. } => {
                let mut first = true;
                let mut emit = |line: &str, out: &mut S| {
                    if line.trim_start().starts_with('^') {
                        return;
                    }
                    for cell in split_cells(line) {
                        if !first {
                            out.push_plain(" ");
                        }
                        first = false;
                        plain_inline(&cell, out);
                    }
                };
                if let Some(head) = src.split('\n').next() {
                    emit(head, out);
                }
                for line in src.split('\n').skip(2) {
                    emit(line, out);
                }
            }
            Block::Code { code, .. } | Block::Diagram { code, .. } => out.push_plain(code),
            Block::Math { tex, .. } => out.push_plain(tex),
            _ => {}
        }
    }
}

/// 在一段行内 Markdown 文本（块正文 / 编辑缓冲）里找出行内代码内容区间，
/// 下标是这段文本自身的字符下标（不是剥离标记后的 plain 下标）。
/// 选中文字快捷栏用它判断编辑态缓冲区里是否选中了行内代码。
pub fn inline_code_ranges_in_source(src: &str) -> Vec<(usize, usize)> {
    inline_code_spans_in_source(src)
        .into_iter()
        .map(|(start, end, _)| (start, end))
        .collect()
}

/// 编辑态缓冲区里每段行内代码（反引号或 `<code class="ic-chip">`）的完整区间：
/// `(外层起, 正文起, 正文止, 外层止, 样式)`；下标都是字符下标。
pub fn inline_code_full_spans_in_source(
    src: &str,
) -> Vec<(
    usize,
    usize,
    usize,
    usize,
    crate::inline_code::InlineCodeStyle,
)> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        // 与 `parse_inline` 同口径：反斜杠转义掉下一个字符，不能把 `\` 后面的
        // 反引号当成行内代码起点，否则编辑态高亮与渲染态不一致。
        if chars[i] == '\\' && i + 1 < chars.len() {
            i += 2;
            continue;
        }
        if chars[i] == '<'
            && let Some((style, inner, next)) = crate::inline_code::chip_tag_chars(&chars, i)
        {
            let open_end = i + chars[i..next]
                .iter()
                .position(|&c| c == '>')
                .map(|p| p + 1)
                .unwrap_or(0);
            let n = inner.chars().count();
            if n > 0 {
                out.push((i, open_end, open_end + n, next, style));
            }
            i = next;
            continue;
        }
        if chars[i] == '`' {
            let mut n = 1usize;
            while i + n < chars.len() && chars[i + n] == '`' {
                n += 1;
            }
            let mut j = i + n;
            let mut found = None;
            while j < chars.len() {
                if chars[j] == '`' {
                    let rs = j;
                    let mut k = j;
                    while k < chars.len() && chars[k] == '`' {
                        k += 1;
                    }
                    if k - rs == n {
                        found = Some((rs, k));
                        break;
                    }
                    j = k;
                } else {
                    j += 1;
                }
            }
            if let Some((rs, k)) = found {
                let mut inner_start = i + n;
                let mut inner_end = rs;
                if n > 1
                    && inner_end > inner_start + 1
                    && chars[inner_start] == ' '
                    && chars[inner_end - 1] == ' '
                    && chars[inner_start..inner_end].iter().any(|&x| x != ' ')
                {
                    inner_start += 1;
                    inner_end -= 1;
                }
                if inner_end > inner_start {
                    out.push((
                        i,
                        inner_start,
                        inner_end,
                        k,
                        crate::inline_code::InlineCodeStyle::Legacy,
                    ));
                }
                i = k;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// 编辑态缓冲区里每段行内代码（反引号或 `<code class="ic-chip">`）的
/// `(可见正文起始字符, 结束字符, 样式)`；字符下标基于传入的原始源码缓冲。
pub fn inline_code_spans_in_source(
    src: &str,
) -> Vec<(usize, usize, crate::inline_code::InlineCodeStyle)> {
    inline_code_full_spans_in_source(src)
        .into_iter()
        .map(|(_, a, b, _, style)| (a, b, style))
        .collect()
}

/// 编辑态 `inline_code_bg_shapes_styled` 用的样式列表：顺序与源码里出现的行内代码一致。
pub fn inline_code_styles_in_source(src: &str) -> Vec<crate::inline_code::InlineCodeStyle> {
    inline_code_spans_in_source(src)
        .into_iter()
        .map(|(_, _, style)| style)
        .collect()
}

/// 把一段行内 Markdown 的 plain 文本长度推进 `cursor`，并把其中行内代码的
/// 可见字符区间（累加 `cursor` 后）写入 `out`。
fn inline_code_ranges_in_plain(body: &str, cursor: &mut usize, out: &mut Vec<(usize, usize)>) {
    let (plain, offsets) = plain_inline_offsets(body);
    let bytes = body.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'`'
            && let Some((inner, inner_off, end)) = backtick_code_span(body, i)
        {
            if !inner.is_empty() {
                let start_b = i + inner_off;
                let end_b = start_b + inner.len();
                let start = offsets.iter().position(|&off| off >= start_b);
                let end = offsets.iter().rposition(|&off| off < end_b).map(|p| p + 1);
                if let (Some(s), Some(e)) = (start, end)
                    && e > s
                {
                    out.push((*cursor + s, *cursor + e));
                }
            }
            i = end;
            continue;
        }
        if bytes[i] == b'<'
            && let Some((_style, inner, next)) = crate::inline_code::chip_tag_bytes(body, i)
        {
            if !inner.is_empty() {
                let start = offsets.iter().position(|&off| off >= inner.start);
                let end = offsets
                    .iter()
                    .rposition(|&off| off < inner.end)
                    .map(|p| p + 1);
                if let (Some(s), Some(e)) = (start, end)
                    && e > s
                {
                    out.push((*cursor + s, *cursor + e));
                }
            }
            i = next;
            continue;
        }
        i += 1;
    }
    *cursor += plain.chars().count();
}

fn inline_code_ranges_with(inlines: &[Inline], cursor: &mut usize, out: &mut Vec<(usize, usize)>) {
    for inline in inlines {
        match inline {
            Inline::Text(t) | Inline::Math(t) => *cursor += t.chars().count(),
            Inline::Code(t) | Inline::CodeChip { text: t, .. } => {
                let n = t.chars().count();
                out.push((*cursor, *cursor + n));
                *cursor += n;
            }
            Inline::Wiki(t) => *cursor += 1 + wiki_content(t).chars().count(),
            Inline::Strong(v)
            | Inline::Emph(v)
            | Inline::Strike(v)
            | Inline::Highlight(v)
            | Inline::Sup(v)
            | Inline::Sub(v)
            | Inline::Link { label: v, .. }
            | Inline::Span { content: v, .. } => inline_code_ranges_with(v, cursor, out),
            Inline::Underline { content, .. } => inline_code_ranges_with(content, cursor, out),
            Inline::Image { alt, .. } => *cursor += alt.chars().count(),
            Inline::Footnote(id) => *cursor += id.chars().count(),
            Inline::Anchor(_) => {}
            Inline::Break => *cursor += 1,
        }
    }
}

/// 按遍历顺序收集行内树里每段行内代码的样式（与 `inline_code_ranges_with` 同序）。
pub fn inline_code_styles(inlines: &[Inline]) -> Vec<crate::inline_code::InlineCodeStyle> {
    fn walk(inlines: &[Inline], out: &mut Vec<crate::inline_code::InlineCodeStyle>) {
        for inline in inlines {
            match inline {
                Inline::Code(_) => out.push(crate::inline_code::InlineCodeStyle::default()),
                Inline::CodeChip { style, .. } => out.push(style.clone()),
                Inline::Strong(v)
                | Inline::Emph(v)
                | Inline::Strike(v)
                | Inline::Highlight(v)
                | Inline::Sup(v)
                | Inline::Sub(v)
                | Inline::Link { label: v, .. }
                | Inline::Span { content: v, .. } => walk(v, out),
                Inline::Underline { content, .. } => walk(content, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(inlines, &mut out);
    out
}

pub fn inline_plain(inlines: &[Inline]) -> String {
    inline_plain_with(inlines, " ", false)
}

/// 表格单元格草稿用的纯文本：与 `inline_plain` 有两处区别——硬换行写成 `<br>`，
/// `<span style=…>` 连标签一起留。单元格是单行文本框，若按 `inline_plain` 把换行摊成
/// 一个空格、把内嵌样式摊成裸文字，点进含换行或样式的单元格再写回，用户插的东西就丢了。
pub fn inline_cell_source(inlines: &[Inline]) -> String {
    inline_plain_with(inlines, "<br>", true)
}

/// 把行内代码正文还原成带反引号定界符的 Markdown 源码：正文自身含反引号时
/// 自动加长定界符（与写入端的 `inline_code_markers` 同一口径），首尾是反引号
/// 时在定界符内侧补空格，解析器会按 n>1 的规则把这对空格剥掉，保证往返不丢字。
fn inline_code_source(text: &str) -> String {
    if text.is_empty() {
        return "``".to_string();
    }
    let mut max_run = 0usize;
    let mut run = 0usize;
    for ch in text.chars() {
        if ch == '`' {
            run += 1;
            max_run = max_run.max(run);
        } else {
            run = 0;
        }
    }
    let delim = "`".repeat((max_run + 1).max(1));
    if text.starts_with('`') || text.ends_with('`') {
        format!("{delim} {text} {delim}")
    } else {
        format!("{delim}{text}{delim}")
    }
}

fn inline_plain_with(inlines: &[Inline], brk: &str, keep_span: bool) -> String {
    let mut s = String::new();
    for i in inlines {
        match i {
            Inline::Text(t) | Inline::CodeChip { text: t, .. } | Inline::Math(t) => s.push_str(t),
            // 行内代码必须把反引号带回编辑缓冲：标题 / 列表项 / 表格单元格在编辑态
            // 靠 inline_job 解析反引号来画代码芯片，也靠它判断「光标是否落在代码
            // 正文首字之前」进入部分源码模式；只留正文会让点进列表里的行内代码后
            // 芯片消失、反引号永远露不出来。
            Inline::Code(t) => {
                if keep_span {
                    s.push_str(&inline_code_source(t));
                } else {
                    s.push_str(t);
                }
            }
            Inline::Wiki(t) => {
                s.push('#');
                s.push_str(wiki_content(t));
            }
            Inline::Strong(v)
            | Inline::Emph(v)
            | Inline::Strike(v)
            | Inline::Highlight(v)
            | Inline::Link { label: v, .. } => {
                s.push_str(&inline_plain_with(v, brk, keep_span));
            }
            Inline::Sup(v) => {
                if keep_span {
                    s.push_str("<sup>");
                }
                s.push_str(&inline_plain_with(v, brk, keep_span));
                if keep_span {
                    s.push_str("</sup>");
                }
            }
            Inline::Sub(v) => {
                if keep_span {
                    s.push_str("<sub>");
                }
                s.push_str(&inline_plain_with(v, brk, keep_span));
                if keep_span {
                    s.push_str("</sub>");
                }
            }
            Inline::Underline { color, content } => {
                // 表格单元格 / 标题 / 列表的编辑缓冲要保住带颜色的 `<u …>` 标签，
                // 否则写回时颜色会丢；普通所见文本只留正文。
                if keep_span && color.is_some() {
                    s.push_str(&underline_open_html(color.as_deref()));
                    s.push_str(&inline_plain_with(content, brk, keep_span));
                    s.push_str("</u>");
                } else {
                    s.push_str(&inline_plain_with(content, brk, keep_span));
                }
            }
            Inline::Image { alt, .. } => s.push_str(alt),
            Inline::Footnote(id) => s.push_str(id),
            // 显式锚点不进所见文本：它就是给跳转用的落点。
            // 但标题 / 列表项 / 表格单元格的编辑缓冲（keep_span）必须保留
            // 标签原文，否则点进去编辑一下就会把锚点丢掉。
            Inline::Anchor(tag) => {
                if keep_span {
                    s.push_str(tag);
                }
            }
            Inline::Break => s.push_str(brk),
            Inline::Span { tag, content } => {
                if keep_span {
                    s.push_str(tag);
                }
                s.push_str(&inline_plain_with(content, brk, keep_span));
                if keep_span {
                    s.push_str("</span>");
                }
            }
        }
    }
    s
}

fn utf8_end(b: &[u8], i: usize) -> usize {
    match b[i] {
        0..=0x7f => i + 1,
        0xc0..=0xdf => (i + 2).min(b.len()),
        0xe0..=0xef => (i + 3).min(b.len()),
        _ => (i + 4).min(b.len()),
    }
}

/// 规整十六进制颜色：`#RGB` / `#RRGGBB`（`#` 可省，大小写不敏感）→ 小写 `#rrggbb`。
pub fn normalize_hex_color(raw: &str) -> Option<String> {
    let s = raw.trim().trim_matches(|c| c == '"' || c == '\'');
    let hex = s.strip_prefix('#').unwrap_or(s);
    if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        3 => {
            let mut out = String::from("#");
            for c in hex.chars() {
                let c = c.to_ascii_lowercase();
                out.push(c);
                out.push(c);
            }
            Some(out)
        }
        6 => Some(format!("#{}", hex.to_ascii_lowercase())),
        _ => None,
    }
}

/// 标签（双链）背景色的 9 个预设 id，顺序与参考页 `.md-tag` / 弹窗色块一致。
pub const WIKI_COLOR_PRESETS: [&str; 9] = [
    "violet", "blue", "teal", "green", "amber", "orange", "rose", "pink", "slate",
];

/// `|` 后面的片段是否是合法的标签颜色写法：预设 id / `none` / `#rgb` 或 `#rrggbb`。
pub fn is_wiki_color_spec(spec: &str) -> bool {
    let s = spec.trim();
    if s == "none" || WIKI_COLOR_PRESETS.contains(&s) {
        return true;
    }
    if !s.starts_with('#') {
        return false;
    }
    let hex = &s[1..];
    (hex.len() == 3 || hex.len() == 6) && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

/// 拆标签原文 `内容{violet}`：返回（内容, 颜色写法）。
/// 颜色写在末尾的 `{…}` 里（与参考页标签配色对应）；没有合法颜色后缀时整个都是内容。
pub fn wiki_parts(inner: &str) -> (&str, Option<&str>) {
    if inner.ends_with('}')
        && let Some(pos) = inner.rfind('{')
    {
        let spec = inner[pos + 1..inner.len() - 1].trim();
        if is_wiki_color_spec(spec) {
            return (&inner[..pos], Some(spec));
        }
    }
    (inner, None)
}

/// 解析双括号块引用内部：`文档#目标` 或 `文档#目标|别名`。
/// 返回 `(文档, 目标, 可选别名)`；不含 `#`、空文档/空目标或含换行/括号都判无效。
pub fn block_ref_parts(inner: &str) -> Option<(&str, &str, Option<&str>)> {
    let (addr, alias) = match inner.split_once('|') {
        Some((a, b)) => (a, Some(b.trim()).filter(|x| !x.is_empty())),
        None => (inner, None),
    };
    let (doc, target) = addr.split_once('#')?;
    let doc = doc.trim();
    let target = target.trim();
    if doc.is_empty()
        || target.is_empty()
        || doc.contains(['[', ']', '\n', '\r', '#'])
        || target.contains(['[', ']', '\n', '\r', '#'])
    {
        return None;
    }
    Some((doc, target, alias))
}

/// 块引用在正文里的默认显示文字：有别名用别名，否则显示 `文档#目标`。
pub fn block_ref_display(inner: &str) -> String {
    if let Some((_doc, _target, alias)) = block_ref_parts(inner)
        && let Some(a) = alias
    {
        return a.to_string();
    }
    inner.split('|').next().unwrap_or(inner).trim().to_string()
}

/// 源码里的一个双括号块引用 `[[文档#目标]]`（字符下标）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockRefSpan {
    /// 开头的 `[[` 起始下标。
    pub open: usize,
    /// 引用正文起点（`open + 2`）。
    pub inner_start: usize,
    /// 引用正文终点（闭合 `]]` 之前）。
    pub inner_end: usize,
    /// 闭合 `]]` 的起始下标。
    pub close_start: usize,
    /// 整段引用之后的下标（含闭合 `]]`）。
    pub end: usize,
}

/// 扫描源码字符里的双括号块引用；跳过行内代码反引号段，普通 `[[文字]]`
/// （内部不含 `#`）不算块引用。
pub fn block_ref_spans(chars: &[char]) -> Vec<BlockRefSpan> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '`' {
            let run = chars[i..]
                .iter()
                .take_while(|&&ch| ch == '`')
                .count()
                .max(1);
            // 找同长度闭合反引号段，跳过其中的内容。
            let mut j = i + run;
            let mut closed = None;
            while j < chars.len() {
                if chars[j] == '`' {
                    let n = chars[j..]
                        .iter()
                        .take_while(|&&ch| ch == '`')
                        .count()
                        .max(1);
                    if n == run {
                        closed = Some(j + n);
                        break;
                    }
                    j += n;
                    continue;
                }
                j += 1;
            }
            i = closed.unwrap_or(i + run);
            continue;
        }
        if chars[i] == '[' && chars.get(i + 1) == Some(&'[') {
            let mut close = None;
            let mut k = i + 2;
            while k + 1 < chars.len() {
                if matches!(chars[k], '\n' | '\r') {
                    break;
                }
                if chars[k] == ']' && chars[k + 1] == ']' {
                    close = Some(k);
                    break;
                }
                k += 1;
            }
            if let Some(close_start) = close {
                let inner: String = chars[i + 2..close_start].iter().collect();
                if block_ref_parts(&inner).is_some() {
                    out.push(BlockRefSpan {
                        open: i,
                        inner_start: i + 2,
                        inner_end: close_start,
                        close_start,
                        end: close_start + 2,
                    });
                    i = close_start + 2;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

/// 标签在所见文本里的内容：`内容{violet}` → `内容`。
pub fn wiki_content(inner: &str) -> &str {
    wiki_parts(inner).0
}

/// 标签在所见文本里的字符数：`#` + 内容（颜色后缀不显示）。
pub fn wiki_visible_len(inner: &str) -> usize {
    1 + wiki_content(inner).chars().count()
}

/// 井号标签前的字符必须是行首 / 空白 / 开括号 / 常见中英文标点，
/// 避免把 `C#`、`http://a#b` 这类文字误认成标签。
fn tag_allowed_before(prev: Option<char>) -> bool {
    match prev {
        None => true,
        Some(c) => {
            // 中文 / 全角等非 ASCII 字符后可以直接跟标签（工具栏包裹句中文字时
            // 源码就是 `你#重点{blue}界`）；ASCII 字母数字后的 `C#`、URL 锚点不认。
            !c.is_ascii()
                || c.is_whitespace()
                || matches!(
                    c,
                    '(' | '[' | '{' | '<' | '>' | ',' | ';' | ':' | '"' | '\'' | '=' | '|'
                )
        }
    }
}

/// 标签正文的终止字符（空白、标点、括号、Markdown 结构性字符、颜色后缀的 `{`）。
fn is_tag_body_stop(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '#' | '，'
                | '。'
                | '；'
                | ';'
                | ':'
                | '：'
                | '、'
                | '('
                | ')'
                | '（'
                | '）'
                | '['
                | ']'
                | '【'
                | '】'
                | '<'
                | '>'
                | '{'
                | '}'
                | '"'
                | '\''
                | '!'
                | '！'
                | '?'
                | '？'
                | '.'
                | ','
                | '|'
                | '*'
                | '`'
                | '$'
                | '~'
                | '='
        )
}

/// 把一段任意文字净化成可放进 `#标签` 的正文：去首尾空白与开头 `#`，
/// 空白 / 标点 / Markdown 结构字符折成 `-`，最多 40 个字符（对齐参考页 `tagBodyClean`）。
pub fn sanitize_tag_body(input: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in input.trim().trim_start_matches('#').chars() {
        if ch.is_whitespace() || is_tag_body_stop(ch) || ch.is_control() {
            if !out.is_empty() && !last_dash {
                out.push('-');
                last_dash = true;
            }
        } else {
            out.push(ch);
            last_dash = ch == '-';
        }
    }
    let trimmed = out.trim_matches('-');
    trimmed.chars().take(40).collect()
}

/// 源码缓冲区里的一个井号标签 `#内容{颜色}`（字符下标）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WikiSpan {
    /// `#` 的位置。
    pub open: usize,
    /// 内容起点（`open + 1`）。
    pub content_start: usize,
    /// 内容终点（颜色后缀 `{…}` 之前）。
    pub content_end: usize,
    /// 颜色后缀之前的位置（与 `content_end` 相同，保留旧字段名方便调用）。
    pub close: usize,
    /// 整枚标签之后的位置（含颜色后缀）。
    pub end: usize,
}

/// 在字符缓冲区 `i` 处尝试解析一枚井号标签，返回 `(content_end, end)`。
/// 要求 `#` 前是行首/空白/标点；正文 1~40 个字符；可带 `{颜色}` 后缀。
/// 正文为空的 `#{颜色}` 也接受，用于刚插入、还没输入文字的彩色标签。
pub fn tag_at_chars(chars: &[char], i: usize) -> Option<(usize, usize)> {
    tag_at_chars_impl(chars, i, false)
}

/// `allow_empty_bare`：孤立 `#`（后面没有正文也没有颜色后缀）也当成空标签。
/// 只供编辑器的标签弹窗 / 配色改写使用——默认紫罗兰标签刚插入时就是孤立 `#`，
/// 用户还没输入文字，弹窗不能因为它暂时不构成完整标签就自动关掉。
fn tag_at_chars_impl(
    chars: &[char],
    i: usize,
    allow_empty_bare: bool,
) -> Option<(usize, usize)> {
    if chars.get(i) != Some(&'#') {
        return None;
    }
    if !tag_allowed_before(i.checked_sub(1).and_then(|k| chars.get(k)).copied()) {
        return None;
    }
    let mut j = i + 1;
    let mut count = 0usize;
    while j < chars.len() && !is_tag_body_stop(chars[j]) {
        count += 1;
        if count > 40 {
            return None;
        }
        j += 1;
    }
    let content_end = j;
    let mut end = content_end;
    if chars.get(j) == Some(&'{') {
        let limit = (j + 24).min(chars.len());
        if let Some(k) = (j + 1..limit).find(|&k| chars[k] == '}') {
            let spec: String = chars[j + 1..k].iter().collect();
            if is_wiki_color_spec(&spec) {
                end = k + 1;
            }
        }
    }
    if count == 0 && end == content_end {
        if allow_empty_bare && end == i + 1 {
            return Some((content_end, end));
        }
        return None;
    }
    Some((content_end, end))
}

/// 字节版井号标签解析（供不构建行内树的 `plain_inline_at` 复用），返回 `(content_end, end)`。
fn tag_at_bytes(s: &str, i: usize) -> Option<(usize, usize)> {
    if s.as_bytes().get(i) != Some(&b'#') {
        return None;
    }
    let prev = s[..i].chars().next_back();
    if !tag_allowed_before(prev) {
        return None;
    }
    let mut content_end = i + 1;
    let mut count = 0usize;
    for (off, ch) in s[i + 1..].char_indices() {
        if is_tag_body_stop(ch) {
            break;
        }
        count += 1;
        if count > 40 {
            return None;
        }
        content_end = i + 1 + off + ch.len_utf8();
    }
    let mut end = content_end;
    if s.as_bytes().get(content_end) == Some(&b'{') {
        let limit = (content_end + 24).min(s.len());
        let tail = &s[content_end + 1..limit];
        if let Some(rel) = tail.find('}') {
            let spec = &tail[..rel];
            if is_wiki_color_spec(spec) {
                end = content_end + 1 + rel + 1;
            }
        }
    }
    if count == 0 && end == content_end {
        return None;
    }
    Some((content_end, end))
}

/// 按从左到右顺序找出字符缓冲区里所有井号标签 `#内容{颜色}`。
pub fn wiki_spans(chars: &[char]) -> Vec<WikiSpan> {
    wiki_spans_impl(chars, false)
}

/// 与 [`wiki_spans`] 相同，但把孤立的 `#` 也视作一枚空的默认色标签。
/// 仅用于编辑态标签弹窗：工具栏插入的默认紫罗兰标签是裸 `#`，等用户输入正文后
/// 才会被正式解析成标签；在此之前弹窗必须能认出它，不能一闪就自动关闭。
pub fn wiki_spans_allow_empty(chars: &[char]) -> Vec<WikiSpan> {
    wiki_spans_impl(chars, true)
}

fn wiki_spans_impl(chars: &[char], allow_empty_bare: bool) -> Vec<WikiSpan> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '#'
            && let Some((content_end, end)) = tag_at_chars_impl(chars, i, allow_empty_bare)
        {
            out.push(WikiSpan {
                open: i,
                content_start: i + 1,
                content_end,
                close: content_end,
                end,
            });
            i = end;
            continue;
        }
        i += 1;
    }
    out
}

/// 把 `#rrggbb` / `#rgb` 解析成 RGB；不是合法 hex 颜色返回 `None`。
pub fn parse_hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let n = normalize_hex_color(hex)?;
    let b = n.as_bytes();
    let ch = |i: usize| {
        std::str::from_utf8(&b[i..i + 2])
            .ok()
            .and_then(|s| u8::from_str_radix(s, 16).ok())
    };
    Some([ch(1)?, ch(3)?, ch(5)?])
}

/// 下划线开始标签的 HTML 原文：有颜色写 `<u style="text-decoration-color:#rrggbb">`，
/// 无颜色写 `<u>`（与参考页 Markdown 序列化一致）。
pub fn underline_open_html(color: Option<&str>) -> String {
    match color.and_then(normalize_hex_color) {
        Some(c) => format!("<u style=\"text-decoration-color:{c}\">"),
        None => "<u>".to_string(),
    }
}

/// 若 `tag` 是下划线开始标签（`<u>` 或 `<u style="…">`），返回其颜色：
/// `Some(None)` = 无颜色的 `<u>`；`Some(Some("#rrggbb"))` = 带 `text-decoration-color`。
/// 不是下划线开始标签（如 `<ul>`）返回 `None`。
pub fn underline_open_tag(tag: &str) -> Option<Option<String>> {
    let t = tag.trim();
    let low = t.to_ascii_lowercase();
    let rest = low.strip_prefix("<u")?.strip_suffix('>')?;
    if !(rest.is_empty() || rest.starts_with(char::is_whitespace)) {
        return None;
    }
    let Some(pos) = rest.find("text-decoration-color") else {
        return Some(None);
    };
    let after = rest[pos + "text-decoration-color".len()..].trim_start();
    let val = after.strip_prefix(':')?.trim_start();
    let raw: String = val
        .chars()
        .take_while(|c| !matches!(c, ';' | '"' | '\'' | ' ' | '\t' | '\n' | '}' | ')'))
        .collect();
    Some(normalize_hex_color(&raw))
}

/// 字符切片版：`cs[i..]` 若是下划线开始标签，返回 `(颜色, 标签之后的字符下标)`。
fn underline_open_chars(cs: &[char], i: usize) -> Option<(Option<String>, usize)> {
    if cs.get(i) != Some(&'<') || !matches!(cs.get(i + 1), Some('u') | Some('U')) {
        return None;
    }
    let limit = (i + 96).min(cs.len());
    let gt = (i + 2..limit).find(|&k| cs[k] == '>')?;
    let tag: String = cs[i..=gt].iter().collect();
    let color = underline_open_tag(&tag)?;
    Some((color, gt + 1))
}

/// 字节版：`s[i..]` 若是下划线开始标签，返回标签之后的字节下标。
fn underline_open_bytes(s: &str, i: usize) -> Option<usize> {
    let rest = s.get(i..)?;
    let b = rest.as_bytes();
    if b.first() != Some(&b'<') || !matches!(b.get(1), Some(b'u') | Some(b'U')) {
        return None;
    }
    let limit = 96.min(rest.len());
    let gt = b[2..limit].iter().position(|&c| c == b'>')? + 2;
    let tag = &rest[..=gt];
    underline_open_tag(tag)?;
    Some(i + gt + 1)
}

fn find_byte(b: &[u8], from: usize, target: u8) -> Option<usize> {
    b[from..]
        .iter()
        .position(|&c| c == target)
        .map(|p| from + p)
}

fn find_bytes(b: &[u8], from: usize, pat: &[u8]) -> Option<usize> {
    if pat.is_empty() || from + pat.len() > b.len() {
        return None;
    }
    b[from..]
        .windows(pat.len())
        .position(|w| w == pat)
        .map(|p| from + p)
}

/// 行内代码：`start` 处是一段连续反引号，找**同长度**的闭合反引号串。
/// 返回（正文切片、正文相对 `start` 的字节偏移、闭合串之后的位置）。
/// 多反引号包裹时按 CommonMark 去掉正文首尾各一个空格（正文非全空白时），
/// 这样选中文本自身带反引号时可以用 `` … `` 包起来。
fn backtick_code_span<'a>(s: &'a str, start: usize) -> Option<(&'a str, usize, usize)> {
    let b = s.as_bytes();
    if b.get(start) != Some(&b'`') {
        return None;
    }
    let mut n = 0usize;
    while start + n < b.len() && b[start + n] == b'`' {
        n += 1;
    }
    let mut j = start + n;
    while j < b.len() {
        if b[j] == b'`' {
            let run_start = j;
            let mut k = j;
            while k < b.len() && b[k] == b'`' {
                k += 1;
            }
            if k - run_start == n {
                let mut inner_start = start + n;
                let mut inner_end = run_start;
                if n > 1
                    && inner_end > inner_start + 1
                    && b[inner_start] == b' '
                    && b[inner_end - 1] == b' '
                    && s[inner_start..inner_end].trim().len() > 0
                {
                    inner_start += 1;
                    inner_end -= 1;
                }
                return Some((&s[inner_start..inner_end], inner_start - start, k));
            }
            j = k;
        } else {
            j += 1;
        }
    }
    None
}

/// `[label](url)` / `![alt](url)` 的标签区间与 ')' 之后的位置。
fn link_span(b: &[u8], open: usize) -> Option<(usize, usize, usize)> {
    let close = find_byte(b, open + 1, b']')?;
    if b.get(close + 1) != Some(&b'(') {
        return None;
    }
    let end = find_byte(b, close + 2, b')')?;
    Some((open + 1, close, end + 1))
}

/// 从 Markdown 源码直接得到纯文本，语义等价于 `inline_plain(parse_inline(s))`，
/// 但不构建行内树、不做 `Vec<char>` 分配。共享源码模式靠它给出正确统计。
pub trait PlainSink {
    fn push_plain(&mut self, s: &str);
    /// 带「源码里的字节起点」的推送。默认忽略偏移；下标映射的接收器靠它记录
    /// 每个所见字符对应源码中的位置（`plain_inline_offsets`）。
    fn push_plain_at(&mut self, s: &str, _byte_off: usize) {
        self.push_plain(s);
    }
}

impl PlainSink for String {
    fn push_plain(&mut self, s: &str) {
        self.push_str(s);
    }
}

/// 所见纯文本 + 每个字符在源码里的字节起点。`text` 与 `plain_inline(src)`
/// 完全一致；`offsets[k]` 是第 k 个所见字符对应的源码字节偏移。
pub fn plain_inline_offsets(src: &str) -> (String, Vec<usize>) {
    struct Mapped {
        text: String,
        offsets: Vec<usize>,
    }
    impl PlainSink for Mapped {
        fn push_plain(&mut self, s: &str) {
            self.push_plain_at(s, 0);
        }
        fn push_plain_at(&mut self, s: &str, mut byte_off: usize) {
            for ch in s.chars() {
                self.text.push(ch);
                self.offsets.push(byte_off);
                byte_off += ch.len_utf8();
            }
        }
    }
    let mut out = Mapped {
        text: String::new(),
        offsets: Vec::new(),
    };
    plain_inline_at(src, 0, &mut out);
    (out.text, out.offsets)
}

pub fn plain_inline<S: PlainSink>(s: &str, out: &mut S) {
    plain_inline_at(s, 0, out);
}

fn plain_inline_at<S: PlainSink>(s: &str, base: usize, out: &mut S) {
    let b = s.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        let c = b[i];
        if c == b'\\' && i + 1 < b.len() {
            // AI 常用的 `\(...\)` / `\[...\]` 定界符：与 parse_inline 同口径按公式跳过。
            if matches!(b[i + 1], b'(' | b'[')
                && let Some(m) = markd_core_math::scan_inline_math_bytes(s, i)
            {
                out.push_plain_at(&m.tex, base + m.content_start);
                i = m.end;
                continue;
            }
            let e = utf8_end(b, i + 1);
            out.push_plain_at(&s[i + 1..e], base + i + 1);
            i = e;
            continue;
        }
        if c == b'\n' {
            out.push_plain_at(" ", base + i);
            i += 1;
            continue;
        }
        if c == b'`' {
            if let Some((inner, inner_off, end)) = backtick_code_span(s, i) {
                out.push_plain_at(inner, base + i + inner_off);
                i = end;
                continue;
            }
        }
        if c == b'!' && b.get(i + 1) == Some(&b'[') {
            if let Some((a, z, mut end)) = link_span(b, i + 1) {
                out.push_plain_at(&s[a..z], base + a);
                // 图片后的 {width=300} 属性整块吃掉，与 image_width_attr 一致。
                if b.get(end) == Some(&b'{') {
                    if let Some(close) = find_byte(b, end + 1, b'}') {
                        end = close + 1;
                    }
                }
                i = end;
                continue;
            }
        }
        if c == b'#' {
            if let Some((content_end, end)) = tag_at_bytes(s, i) {
                // 所见文本保留 `#` 与内容，颜色后缀 `{…}` 不算正文，与行内树同口径。
                out.push_plain_at("#", base + i);
                if content_end > i + 1 {
                    out.push_plain_at(&s[i + 1..content_end], base + i + 1);
                }
                i = end;
                continue;
            }
        }
        if c == b'[' {
            // 双括号块引用 `[[文档#目标]]` / `[[文档#目标|别名]]`：与 parse_inline
            // 同口径，所见只保留 `block_ref_display` 的部分（有别名显示别名，
            // 否则显示 `文档#目标`）。不认这一支时 plain_inline_offsets 会把
            // `[[...]]` 原样计入，与 `Block::plain()` 对不上，套色选区只能退回
            // 按文本内容搜索，重复词会包错位置、或把 span 包进块引用标记内部。
            if b.get(i + 1) == Some(&b'[') {
                let mut close = None;
                let mut k = i + 2;
                while k + 1 < b.len() {
                    if matches!(b[k], b'\n' | b'\r') {
                        break;
                    }
                    if b[k] == b']' && b[k + 1] == b']' {
                        close = Some(k);
                        break;
                    }
                    k += 1;
                }
                if let Some(close) = close {
                    let inner = &s[i + 2..close];
                    if let Some((_, _, alias)) = block_ref_parts(inner) {
                        let (display, rel) = if let Some(alias) = alias {
                            let pipe = inner.find('|').unwrap_or(0);
                            let after = &inner[pipe + 1..];
                            let lead = after.len() - after.trim_start().len();
                            (alias, pipe + 1 + lead)
                        } else {
                            let addr = inner.split('|').next().unwrap_or(inner);
                            let lead = addr.len() - addr.trim_start().len();
                            (addr.trim(), lead)
                        };
                        out.push_plain_at(display, base + i + 2 + rel);
                        i = close + 2;
                        continue;
                    }
                }
            }
            if b.get(i + 1) == Some(&b'^') {
                if let Some(end) = find_byte(b, i + 2, b']') {
                    out.push_plain_at(&s[i + 2..end], base + i + 2);
                    i = end + 1;
                    continue;
                }
            }
            if let Some((a, z, end)) = link_span(b, i) {
                plain_inline_at(&s[a..z], base + a, out);
                i = end;
                continue;
            }
        }
        if c == b'$' || c == b'^' {
            if let Some(m) = markd_core_math::scan_inline_math_bytes(s, i) {
                out.push_plain_at(&m.tex, base + m.content_start);
                i = m.end;
                continue;
            }
        }
        if (c == b'*' || c == b'_') && b.get(i + 1) == Some(&c) {
            if let Some(end) = find_bytes(b, i + 2, &[c, c]) {
                plain_inline_at(&s[i + 2..end], base + i + 2, out);
                i = end + 2;
                continue;
            }
        }
        if c == b'<' {
            // 硬换行标签吃掉，与 parse_inline 同口径：`inline_plain` 里 Break 是一个空格。
            if let Some(n) = break_tag_bytes(b, i) {
                out.push_plain_at(" ", base + i);
                i += n;
                continue;
            }
            // 显式锚点整段（含闭合标签）都不进所见文本，与 Inline::Anchor 同口径。
            if let Some(next) = anchor_tag_bytes(s, i) {
                i = next;
                continue;
            }
            // <code class="ic-chip" …>…</code>：标签不进纯文本，正文原样保留。
            if let Some((_style, inner, next)) = crate::inline_code::chip_tag_bytes(s, i) {
                let start = inner.start;
                out.push_plain_at(&s[inner], base + i + start);
                i = next;
                continue;
            }
            // <span style=…>…</span>：标签不进纯文本，正文继续按行内规则剥离。
            if let Some((_tag, inner, next)) = span_tag_bytes(s, i) {
                let start = inner.start;
                plain_inline_at(&s[inner], base + i + start, out);
                i = next;
                continue;
            }
            // HTML 图片标签：所见文本只保留 alt，与 Inline::Image 同口径。
            if let Some((alt, _url, _w, next)) = html_img_tag_bytes(s, i) {
                if !alt.is_empty() {
                    out.push_plain_at(&alt, base + i);
                }
                i = next;
                continue;
            }
            // <u>…</u> 与带颜色的 <u style="text-decoration-color:#ef4444">…</u>
            if let Some(after) = underline_open_bytes(s, i) {
                if let Some(end) = find_bytes(b, after, b"</u>") {
                    plain_inline_at(&s[after..end], base + after, out);
                    i = end + 4;
                    continue;
                }
            }
            // <em>…</em>
            if b.get(i + 1..i + 4) == Some(b"em>") {
                if let Some(end) = find_bytes(b, i + 4, b"</em>") {
                    plain_inline_at(&s[i + 4..end], base + i + 4, out);
                    i = end + 5;
                    continue;
                }
            }
            // <strong>…</strong>
            if b.get(i + 1..i + 8) == Some(b"strong>") {
                if let Some(end) = find_bytes(b, i + 8, b"</strong>") {
                    plain_inline_at(&s[i + 8..end], base + i + 8, out);
                    i = end + 9;
                    continue;
                }
            }
            // <sup>…</sup> / <sub>…</sub>
            if b.get(i + 1..i + 5) == Some(b"sup>") {
                if let Some(end) = find_bytes(b, i + 5, b"</sup>") {
                    plain_inline_at(&s[i + 5..end], base + i + 5, out);
                    i = end + 6;
                    continue;
                }
            }
            if b.get(i + 1..i + 5) == Some(b"sub>") {
                if let Some(end) = find_bytes(b, i + 5, b"</sub>") {
                    plain_inline_at(&s[i + 5..end], base + i + 5, out);
                    i = end + 6;
                    continue;
                }
            }
        }
        if c == b'~' && b.get(i + 1) == Some(&b'~') {
            if let Some(end) = find_bytes(b, i + 2, b"~~") {
                plain_inline_at(&s[i + 2..end], base + i + 2, out);
                i = end + 2;
                continue;
            }
        }
        if c == b'=' && b.get(i + 1) == Some(&b'=') {
            if let Some(end) = find_bytes(b, i + 2, b"==") {
                plain_inline_at(&s[i + 2..end], base + i + 2, out);
                i = end + 2;
                continue;
            }
        }
        if c == b'*' || c == b'_' {
            if let Some(end) = find_byte(b, i + 1, c) {
                if end > i + 1 {
                    plain_inline_at(&s[i + 1..end], base + i + 1, out);
                    i = end + 1;
                    continue;
                }
            }
        }
        if c == b'<' {
            if let Some(end) = find_byte(b, i + 1, b'>') {
                let inside = &s[i + 1..end];
                if inside.starts_with("http://") || inside.starts_with("https://") {
                    plain_inline_at(inside, base + i + 1, out);
                    i = end + 1;
                    continue;
                }
            }
        }
        let e = utf8_end(b, i);
        out.push_plain_at(&s[i..e], base + i);
        i = e;
    }
}

pub fn collect_wiki(inlines: &[Inline], out: &mut Vec<String>) {
    for i in inlines {
        match i {
            Inline::Wiki(name) => out.push(name.clone()),
            Inline::Strong(v)
            | Inline::Emph(v)
            | Inline::Strike(v)
            | Inline::Highlight(v)
            | Inline::Sup(v)
            | Inline::Sub(v)
            | Inline::Link { label: v, .. } => {
                collect_wiki(v, out);
            }
            Inline::Underline { content, .. } => collect_wiki(content, out),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- 行内解析

/// 解析图片后面的可选属性块 `{width=300}`（也接受 `{ width=300 }`）。
/// 其它属性忽略但整块吃掉，避免属性泄漏成正文。
fn image_width_attr(c: &[char], i: usize) -> (Option<u32>, usize) {
    if c.get(i) != Some(&'{') {
        return (None, i);
    }
    let Some(close) = find_seq(c, i + 1, &['}']) else {
        return (None, i);
    };
    let inner: String = c[i + 1..close].iter().collect();
    let mut width = None;
    for part in inner.split([' ', ',']) {
        if let Some(v) = part.strip_prefix("width=") {
            if let Ok(n) = v.trim().trim_end_matches("px").parse::<u32>() {
                width = Some(n.clamp(16, 8000));
            }
        }
    }
    (width, close + 1)
}

fn find_seq(c: &[char], from: usize, pat: &[char]) -> Option<usize> {
    if pat.is_empty() {
        return Some(from);
    }
    let mut i = from;
    while i + pat.len() <= c.len() {
        if (0..pat.len()).all(|k| c[i + k] == pat[k]) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// `open` 指向 `[`，返回 (标签, 目标, ')' 之后的索引)。
fn parse_link(c: &[char], open: usize) -> Option<(String, String, usize)> {
    let mut j = open + 1;
    while j < c.len() && c[j] != ']' {
        j += 1;
    }
    if j + 1 >= c.len() || c[j + 1] != '(' {
        return None;
    }
    let label: String = c[open + 1..j].iter().collect();
    let mut k = j + 2;
    while k < c.len() && c[k] != ')' {
        k += 1;
    }
    if k >= c.len() {
        return None;
    }
    let raw: String = c[j + 2..k].iter().collect();
    let url = raw
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(|ch| ch == '"' || ch == '\'')
        .to_string();
    Some((label, url, k + 1))
}

/// 行内语法的「触发字符」：主循环只在这些字符上尝试构造语法，其余一律当作文字。
const INLINE_TRIGGERS: [u8; 13] = [
    b'\\', b'\n', b'`', b'!', b'[', b'$', b'*', b'_', b'<', b'~', b'=', b'#', b'^',
];

/// 256 格查找表，`TRIG[b]` 表示字节 `b` 是否是行内触发字符。
/// 多字节汉字的每个字节都 >= 0x80，永远落在这张表的 false 侧，所以按字节扫是安全的。
const fn trigger_table() -> [bool; 256] {
    let mut t = [false; 256];
    let mut i = 0usize;
    while i < INLINE_TRIGGERS.len() {
        t[INLINE_TRIGGERS[i] as usize] = true;
        i += 1;
    }
    t
}
static TRIG: [bool; 256] = trigger_table();

/// 文本里是否可能出现行内语法。
fn has_trigger(s: &str) -> bool {
    s.as_bytes().iter().any(|b| TRIG[*b as usize])
}

/// 硬换行标签：`<br />` / `<br/>` / `</br>` / `<br>`，大小写都认，返回标签占的字符数。
/// 四种写法互不为前缀（`<br>` 的第 4 个字符是 `>`，对不上 `<br />` 的空格），
/// 所以任何顺序都判得对；仍按长度降序写，将来加 `<br >` 这类前缀形式时长标签必须在前
/// ——`find_map` 取第一个命中，短的排前面会把长的截成标签 + 残字。
const BREAK_TAGS: [&str; 4] = ["<br />", "<br/>", "</br>", "<br>"];

/// 字符序列版（给逐字符的主循环用）。
fn break_tag_len(cs: &[char]) -> Option<usize> {
    BREAK_TAGS.iter().find_map(|t| {
        let tc: Vec<char> = t.chars().collect();
        let hit = cs.len() >= tc.len()
            && cs[..tc.len()]
                .iter()
                .zip(&tc)
                .all(|(a, b)| a.eq_ignore_ascii_case(b));
        hit.then_some(tc.len())
    })
}

/// 字节版（给 `plain_inline` 的快路径用，口径必须与 [`break_tag_len`] 一致）。
fn break_tag_bytes(b: &[u8], i: usize) -> Option<usize> {
    BREAK_TAGS.iter().find_map(|t| {
        let hit = i + t.len() <= b.len() && b[i..i + t.len()].eq_ignore_ascii_case(t.as_bytes());
        hit.then_some(t.len())
    })
}

// ------------------------------------------------------------ 内嵌 HTML 标签
//
// Markdown 允许正文里直接写 HTML 标签，本编辑器把它们认成自己的语法：
// `<span style="color:red; font-size:18px">` 是带样式的行内文字，
// `<div style="background:#eee; padding:10px">` 是带样式的块，`<hr>` 等价于 `---`。
// 标签原文一律保留在树里，导出与源码回写都不改写用户写的东西，别的渲染器照常识别。

/// 整行就是一枚分割线标签时等价于 `---`：`<hr />` / `<hr/>` / `</hr>` / `<hr>`。
/// 与 [`BREAK_TAGS`] 同理按长度降序排（将来加 `<hr  />` 这类前缀形式时长标签必须在前）。
const HR_TAGS: [&str; 4] = ["<hr />", "<hr/>", "</hr>", "<hr>"];

fn is_hr_tag(line: &str) -> bool {
    let t = line.trim();
    HR_TAGS.iter().any(|h| t.eq_ignore_ascii_case(h))
}

/// 大小写不敏感地从 `from` 起找 `pat`（标签名是纯 ASCII，按字节比不会切开汉字）。
fn find_ci(text: &str, from: usize, pat: &str) -> Option<usize> {
    let b = text.as_bytes();
    let p = pat.as_bytes();
    if p.is_empty() || from + p.len() > b.len() {
        return None;
    }
    (from..=b.len() - p.len()).find(|&k| b[k..k + p.len()].eq_ignore_ascii_case(p))
}

/// `text` 从 0 起是不是 `<name …>`：返回 (标签原文, 标签之后的字节下标)。
/// 名字后必须是空白或 `>`，所以 `<div>` / `<div style=…>` 算、`<divider>` 不算。
/// 属性值里出现 `>`（`data-x="a>b"`）属极端写法，按第一个 `>` 收尾。
fn open_tag_at<'a>(text: &'a str, name: &str) -> Option<(&'a str, usize)> {
    let b = text.as_bytes();
    if b.first() != Some(&b'<') || b.len() <= 1 + name.len() {
        return None;
    }
    let end = 1 + name.len();
    if !b[1..end].eq_ignore_ascii_case(name.as_bytes()) {
        return None;
    }
    if !(b[end].is_ascii_whitespace() || b[end] == b'>') {
        return None;
    }
    let gt = find_byte(b, end, b'>')?;
    Some((&text[..=gt], gt + 1))
}

/// 字符版 [`open_tag_at`]（逐字符主循环按下标走 `Vec<char>`，口径必须一致）。
fn open_tag_at_chars(cs: &[char], i: usize, name: &str) -> Option<(String, usize)> {
    if cs.get(i) != Some(&'<') || cs.len() <= i + 1 + name.len() {
        return None;
    }
    let start = i + 1;
    let end = start + name.len();
    if !cs[start..end]
        .iter()
        .zip(name.chars())
        .all(|(c, n)| c.eq_ignore_ascii_case(&n))
    {
        return None;
    }
    if !(cs[end].is_whitespace() || cs[end] == '>') {
        return None;
    }
    let gt = (end..cs.len()).find(|&k| cs[k] == '>')?;
    let tag: String = cs[i..=gt].iter().collect();
    Some((tag, gt + 1))
}

/// 找与 `from` 前那个 `<span>` 配对的 `</span>`：同深度嵌套要数配对，
/// 不能取第一个闭合标签。字体颜色功能会给已着色的文字再套一层 span
/// （例如在红字里把几个字改蓝），取第一个 `</span>` 会把内层标签露成正文
/// ——所见文本和源码就对不上了。
fn span_close_chars(cs: &[char], from: usize) -> Option<usize> {
    let close: Vec<char> = "</span>".chars().collect();
    let mut depth = 1usize;
    let mut k = from;
    while k < cs.len() {
        if k + close.len() <= cs.len()
            && cs[k..k + close.len()]
                .iter()
                .zip(&close)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
        {
            depth -= 1;
            if depth == 0 {
                return Some(k);
            }
            k += close.len();
            continue;
        }
        if cs[k] == '<'
            && let Some((_, after)) = open_tag_at_chars(cs, k, "span")
        {
            depth += 1;
            k = after;
            continue;
        }
        k += 1;
    }
    None
}

/// 字节版 [`span_close_chars`]，只在 ASCII `<` 处调用 `open_tag_at`，
/// 不会切进 UTF-8 多字节字符中间。
fn span_close_bytes(text: &str, from: usize) -> Option<usize> {
    let b = text.as_bytes();
    let close = b"</span>";
    let mut depth = 1usize;
    let mut k = from;
    while k < b.len() {
        if k + close.len() <= b.len() && b[k..k + close.len()].eq_ignore_ascii_case(close) {
            depth -= 1;
            if depth == 0 {
                return Some(k);
            }
            k += close.len();
            continue;
        }
        if b[k] == b'<'
            && let Some((_, after)) = open_tag_at(&text[k..], "span")
        {
            depth += 1;
            k += after;
            continue;
        }
        k += 1;
    }
    None
}

/// 从 `cs[i]` 起是不是 `<span …>…</span>`：返回 (标签原文, 内部文本, 之后的下标)。
/// 必须成对，只写半边就当普通文字，与 `<u>` / `<em>` 的规则一致。
fn span_tag_chars(cs: &[char], i: usize) -> Option<(String, String, usize)> {
    let (tag, after) = open_tag_at_chars(cs, i, "span")?;
    let close = span_close_chars(cs, after)?;
    let inner: String = cs[after..close].iter().collect();
    Some((tag, inner, close + "</span>".chars().count()))
}

/// 字节版 [`span_tag_chars`]，交出内部文本的字节区间（`plain_inline` 零拷贝用）。
fn span_tag_bytes(text: &str, i: usize) -> Option<(String, std::ops::Range<usize>, usize)> {
    let (tag, after) = open_tag_at(&text[i..], "span")?;
    let after = i + after;
    let close = span_close_bytes(text, after)?;
    Some((tag.to_string(), after..close, close + "</span>".len()))
}

/// 从开始标签原文里取标签名（小写），用于拼 `</name>`。
fn html_tag_name(tag: &str) -> Option<String> {
    let rest = tag.strip_prefix('<')?.trim_start();
    let n = rest
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(rest.len());
    (n > 0).then(|| rest[..n].to_ascii_lowercase())
}

/// 从 `cs[i]` 起是不是一个「空内容的显式锚点」：`<a id="x"></a>`、
/// `<a name='x'></a>`、`<span id=x></span>`、`<div id="x"></div>` …
///
/// 只认带 `id` / `name` 属性、且开始标签后面紧跟对应闭合标签的写法；
/// `<a href="…">文字</a>`、`<span id=x>文字</span>` 仍按普通行内 HTML 处理，
/// 免得把正文一起藏掉。返回 (整段原文, 之后的下标)。
fn anchor_tag_chars(cs: &[char], i: usize) -> Option<(String, usize)> {
    let gt = find_seq(cs, i + 1, &['>'])?;
    let tag: String = cs[i..=gt].iter().collect();
    if crate::anchor::explicit_ids(&tag).is_empty() {
        return None;
    }
    let name = html_tag_name(&tag)?;
    let close: Vec<char> = format!("</{name}>").chars().collect();
    let after = gt + 1;
    if cs.len() < after + close.len()
        || !cs[after..after + close.len()]
            .iter()
            .zip(&close)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    {
        return None;
    }
    let next = after + close.len();
    Some((cs[i..next].iter().collect(), next))
}

/// 字节版 [`anchor_tag_chars`]：返回锚点整段之后的字节下标（`plain_inline` 零拷贝用）。
fn anchor_tag_bytes(text: &str, i: usize) -> Option<usize> {
    let gt = i + text[i..].find('>')?;
    let tag = &text[i..=gt];
    if crate::anchor::explicit_ids(tag).is_empty() {
        return None;
    }
    let close = format!("</{}>", html_tag_name(tag)?);
    let after = gt + 1;
    let slice = text[after..].get(..close.len())?;
    if !slice.eq_ignore_ascii_case(&close) {
        return None;
    }
    Some(after + close.len())
}

/// 解析 HTML 图片标签 `<img src="…" alt="…" width="…" />`。
/// 返回 (alt, src, 可选宽度)。没有 src 或不是 img 标签时返回 None。
fn html_img_tag_chars(cs: &[char], i: usize) -> Option<(String, String, Option<u32>, usize)> {
    let gt = find_seq(cs, i + 1, &['>'])?;
    // 图片标签不会太长；避免把整段 HTML 当标签扫。
    if gt - i > 2048 {
        return None;
    }
    let tag: String = cs[i..=gt].iter().collect();
    let (alt, url, width) = parse_html_img_tag(&tag)?;
    Some((alt, url, width, gt + 1))
}

/// 字节版 [`html_img_tag_chars`]：返回 (alt, src, 宽度, 标签之后的字节下标)。
fn html_img_tag_bytes(text: &str, i: usize) -> Option<(String, String, Option<u32>, usize)> {
    let gt = i + text.get(i..)?.find('>')?;
    if gt - i > 2048 {
        return None;
    }
    let (alt, url, width) = parse_html_img_tag(&text[i..=gt])?;
    Some((alt, url, width, gt + 1))
}

fn parse_html_img_tag(tag: &str) -> Option<(String, String, Option<u32>)> {
    let inner = tag.strip_prefix('<')?.strip_suffix('>')?.trim();
    let inner = inner.strip_suffix('/').unwrap_or(inner).trim_end();
    let bytes = inner.as_bytes();
    if bytes.len() < 4 || !bytes[..3].eq_ignore_ascii_case(b"img") {
        return None;
    }
    // `<img` 后面必须是空白，避免把 `<image>` 之类误认成 img。
    if !bytes.get(3).is_some_and(|b| b.is_ascii_whitespace()) {
        return None;
    }
    let mut rest = inner[3..].trim_start();
    let mut alt = String::new();
    let mut src = String::new();
    let mut width: Option<u32> = None;
    while !rest.is_empty() {
        // 属名
        let name_end = rest
            .find(|c: char| c.is_whitespace() || c == '=')
            .unwrap_or(rest.len());
        let name = rest[..name_end].to_string();
        if name.is_empty() {
            rest = rest.trim_start();
            if let Some(r) = rest.strip_prefix('/') {
                rest = r.trim_start();
                continue;
            }
            break;
        }
        rest = rest[name_end..].trim_start();
        let mut value = String::new();
        if let Some(r) = rest.strip_prefix('=') {
            rest = r.trim_start();
            let mut chars = rest.chars();
            if let Some(q @ ('"' | '\'')) = chars.next() {
                let after = &rest[q.len_utf8()..];
                if let Some(end) = after.find(q) {
                    value = after[..end].to_string();
                    rest = &after[end + q.len_utf8()..];
                } else {
                    rest = &after;
                }
            } else {
                let end = rest.find(|c: char| c.is_whitespace()).unwrap_or(rest.len());
                value = rest[..end].to_string();
                rest = &rest[end..];
            }
        }
        rest = rest.trim_start();
        if rest.starts_with('/') {
            rest = rest[1..].trim_start();
        }
        match name.to_ascii_lowercase().as_str() {
            "src" => src = value,
            "alt" => alt = value,
            "width" => {
                let v = value
                    .trim()
                    .trim_end_matches("px")
                    .trim()
                    .trim_matches(|c: char| c == '"' || c == '\'');
                if let Ok(w) = v.parse::<u32>() {
                    if w > 0 {
                        width = Some(w);
                    }
                }
            }
            _ => {}
        }
    }
    if src.trim().is_empty() {
        return None;
    }
    Some((alt, src, width))
}

/// 内嵌 div 的正文：剥掉 `<div …>` 与 `</div>`，供共享源码路径按行内规则继续剥离标记。
fn div_body(text: &str) -> Option<&str> {
    let (_, after) = open_tag_at(text, "div")?;
    let close = find_ci(text, after, "</div>")?;
    Some(text[after..close].trim())
}

/// 从 `lines[i]` 起收一整段 `<div …>…</div>`：返回 (开始标签, 内部文本, 结束行下标（不含）)。
///
/// 只在同一段连续非空行里配对——跨空行的 div 会让「按空行切片并行解析」与整篇串行
/// 不一致（`safe_split_points` 只在围栏外的空行切片），所以找不到闭合就退回普通段落。
fn div_block(lines: &[&str], i: usize) -> Option<(String, String, usize)> {
    let head = lines.get(i)?.trim_start();
    let (tag, after) = open_tag_at(head, "div")?;
    let mut body: Vec<&str> = Vec::new();
    let mut rest = head[after..].trim_start();
    let mut j = i;
    loop {
        if let Some(close) = find_ci(rest, 0, "</div>") {
            body.push(rest[..close].trim_end());
            return Some((tag.to_string(), body.join("\n").trim().to_string(), j + 1));
        }
        if !rest.is_empty() {
            body.push(rest);
        }
        j += 1;
        rest = lines.get(j)?.trim_start();
        if rest.is_empty() {
            return None;
        }
    }
}

/// 从 `lines[i]` 起收一整段 `<figure …>…</figure>`：返回 (开始标签, 内部文本, 结束行下标)。
/// 与 [`div_block`] 同口径，只在连续非空行里配对，保证按空行切片并行解析与串行一致。
fn figure_block(lines: &[&str], i: usize) -> Option<(String, String, usize)> {
    let head = lines.get(i)?.trim_start();
    let (tag, after) = open_tag_at(head, "figure")?;
    let mut body: Vec<&str> = Vec::new();
    let mut rest = head[after..].trim_start();
    let mut j = i;
    loop {
        if let Some(close) = find_ci(rest, 0, "</figure>") {
            body.push(rest[..close].trim_end());
            return Some((tag.to_string(), body.join("\n").trim().to_string(), j + 1));
        }
        if !rest.is_empty() {
            body.push(rest);
        }
        j += 1;
        rest = lines.get(j)?.trim_start();
        if rest.is_empty() {
            return None;
        }
    }
}

pub fn parse_inline(s: &str) -> Vec<Inline> {
    // 一个触发字符都没有 ⇒ 主循环只会把每个字符原样塞进 buf，结果必是单个 Text。
    // 提前返回省掉「整段转 Vec<char>」这次大分配：1000 万字里它占了解析时间的大头。
    if !has_trigger(s) {
        return if s.is_empty() {
            Vec::new()
        } else {
            vec![Inline::Text(s.to_string())]
        };
    }
    parse_inline_slow(s)
}

/// 逐字符的主循环。留在 `parse_inline_slow` 里不只是为了分层：
/// 测试用它作为参考实现，校验上面那条快路径逐字符等价。
fn parse_inline_slow(s: &str) -> Vec<Inline> {
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut i = 0usize;

    macro_rules! flush {
        () => {
            if !buf.is_empty() {
                out.push(Inline::Text(std::mem::take(&mut buf)));
            }
        };
    }

    while i < c.len() {
        let ch = c[i];

        // 数学公式：`$...$`、`` $`...`$ ``、`^...^`、`\(...\)`、`\[...\]`、`$$...$$`。
        // 必须早于通用反斜杠转义：`\(` 不能被当成「转义左括号」吞掉反斜杠。
        if (ch == '$' || ch == '^' || (ch == '\\' && matches!(c.get(i + 1), Some('(') | Some('['))))
            && let Some(m) = markd_core_math::scan_inline_math_chars(&c, i)
        {
            flush!();
            out.push(Inline::Math(m.tex));
            i = m.end;
            continue;
        }
        if ch == '\\' && i + 1 < c.len() {
            buf.push(c[i + 1]);
            i += 2;
            continue;
        }
        if ch == '\n' {
            flush!();
            out.push(Inline::Break);
            i += 1;
            continue;
        }
        if ch == '`' {
            // 连续 n 个反引号开启行内代码，必须用同样长度的反引号串闭合；
            // 选中的文字自己带反引号时，写入端会用双反引号包起来。
            let mut n = 1usize;
            while i + n < c.len() && c[i + n] == '`' {
                n += 1;
            }
            let mut j = i + n;
            let mut found = None;
            while j < c.len() {
                if c[j] == '`' {
                    let rs = j;
                    let mut k = j;
                    while k < c.len() && c[k] == '`' {
                        k += 1;
                    }
                    if k - rs == n {
                        found = Some((rs, k));
                        break;
                    }
                    j = k;
                } else {
                    j += 1;
                }
            }
            if let Some((rs, k)) = found {
                let mut inner_start = i + n;
                let mut inner_end = rs;
                if n > 1
                    && inner_end > inner_start + 1
                    && c[inner_start] == ' '
                    && c[inner_end - 1] == ' '
                    && c[inner_start..inner_end].iter().any(|&x| x != ' ')
                {
                    inner_start += 1;
                    inner_end -= 1;
                }
                let inner: String = c[inner_start..inner_end].iter().collect();
                flush!();
                out.push(Inline::Code(inner));
                i = k;
                continue;
            }
        }
        // 带样式的行内代码芯片（行内代码轻弹窗写入的 `<code class="ic-chip" …>`）。
        // 必须早于通用 `<span>` / 强调解析，正文按纯文本原样保留（与网页 textContent 一致）。
        if ch == '<'
            && let Some((style, inner, next)) = crate::inline_code::chip_tag_chars(&c, i)
        {
            flush!();
            out.push(Inline::CodeChip { text: inner, style });
            i = next;
            continue;
        }
        if ch == '!' && i + 1 < c.len() && c[i + 1] == '[' {
            if let Some((alt, url, end)) = parse_link(&c, i + 1) {
                flush!();
                // 图片后可跟 `{width=300}` 属性（拖动缩放写回），解析后保留。
                let (width, end) = image_width_attr(&c, end);
                out.push(Inline::Image { alt, url, width });
                i = end;
                continue;
            }
        }
        // 井号标签 `#内容` / `#内容{blue}`：颜色后缀藏在源码里，所见只显示 `#内容`。
        if ch == '#'
            && let Some((_, end)) = tag_at_chars(&c, i)
        {
            let inner: String = c[i + 1..end].iter().collect();
            flush!();
            out.push(Inline::Wiki(inner));
            i = end;
            continue;
        }
        if ch == '[' {
            // 双括号块引用：`[[文档#^块ID]]` / `[[文档#标题|别名]]`。
            // 内部必须含 `#`；普通 `[[文字]]` 保持原样，不当成引用。
            if i + 1 < c.len() && c[i + 1] == '[' {
                let mut close = None;
                let mut k = i + 2;
                while k + 1 < c.len() {
                    if c[k] == '\n' || c[k] == '\r' {
                        break;
                    }
                    if c[k] == ']' && c[k + 1] == ']' {
                        close = Some(k);
                        break;
                    }
                    k += 1;
                }
                if let Some(end) = close {
                    let inner: String = c[i + 2..end].iter().collect();
                    if let Some((doc, target, _)) = block_ref_parts(&inner) {
                        flush!();
                        let display = block_ref_display(&inner);
                        out.push(Inline::Link {
                            label: vec![Inline::Text(display)],
                            url: format!("markd-blockref://{doc}#{target}"),
                        });
                        i = end + 2;
                        continue;
                    }
                }
            }
            if i + 1 < c.len() && c[i + 1] == '^' {
                if let Some(end) = find_seq(&c, i + 2, &[b']' as char]) {
                    let id: String = c[i + 2..end].iter().collect();
                    flush!();
                    out.push(Inline::Footnote(id));
                    i = end + 1;
                    continue;
                }
            }
            if let Some((label, url, end)) = parse_link(&c, i) {
                flush!();
                out.push(Inline::Link {
                    label: parse_inline(&label),
                    url,
                });
                i = end;
                continue;
            }
        }
        if (ch == '*' || ch == '_') && i + 1 < c.len() && c[i + 1] == ch {
            if let Some(end) = find_seq(&c, i + 2, &[ch, ch]) {
                let inner: String = c[i + 2..end].iter().collect();
                flush!();
                out.push(Inline::Strong(parse_inline(&inner)));
                i = end + 2;
                continue;
            }
        }
        if ch == '<' {
            // 硬换行标签先于 <u>/<em>/<strong> 判：它没有闭合对，吃掉整段标签直接产 Break。
            if let Some(n) = break_tag_len(&c[i..]) {
                flush!();
                out.push(Inline::Break);
                i += n;
                continue;
            }
            // 显式锚点：整段标签存进 Inline::Anchor，既不显示在所见文本里，
            // 导出 HTML 时又原样写回。必须早于 <span> 判，否则空的 <span id=x> 会被
            // 当成带样式的 span 留下标签。
            if let Some((tag, next)) = anchor_tag_chars(&c, i) {
                flush!();
                out.push(Inline::Anchor(tag));
                i = next;
                continue;
            }
            // 内嵌 HTML：<span style="color:red">正文</span> 留着标签，渲染层按样式上色。
            if let Some((tag, inner, next)) = span_tag_chars(&c, i) {
                flush!();
                out.push(Inline::Span {
                    tag,
                    content: parse_inline(&inner),
                });
                i = next;
                continue;
            }
            // HTML 图片语法 `<img src="…" alt="…" />`：图片右键菜单「转换图片语法」写入，
            // 解析成普通 Image，渲染 / 缩放 / 导出与 Markdown 图片同一条路。
            if let Some((alt, url, width, next)) = html_img_tag_chars(&c, i) {
                flush!();
                out.push(Inline::Image { alt, url, width });
                i = next;
                continue;
            }
        }
        if ch == '<' {
            if let Some((color, next)) = underline_open_chars(&c, i) {
                if let Some(end) = find_seq(&c, next, &['<', '/', 'u', '>']) {
                    let inner: String = c[next..end].iter().collect();
                    flush!();
                    out.push(Inline::Underline {
                        color,
                        content: parse_inline(&inner),
                    });
                    i = end + 4;
                    continue;
                }
            }
        }
        // 内联 HTML：<em>正文</em> 视为斜体（斜体按钮用的就是这套标记）
        if ch == '<' && i + 4 <= c.len() && c[i + 1..i + 4].iter().collect::<String>() == "em>" {
            if let Some(end) = find_seq(&c, i + 4, &['<', '/', 'e', 'm', '>']) {
                let inner: String = c[i + 4..end].iter().collect();
                flush!();
                out.push(Inline::Emph(parse_inline(&inner)));
                i = end + 5;
                continue;
            }
        }
        // 内联 HTML：<strong>正文</strong> 视为加粗（加粗按钮用的就是这套标记）
        if ch == '<' && i + 8 <= c.len() && c[i + 1..i + 8].iter().collect::<String>() == "strong>"
        {
            if let Some(end) = find_seq(&c, i + 8, &['<', '/', 's', 't', 'r', 'o', 'n', 'g', '>']) {
                let inner: String = c[i + 8..end].iter().collect();
                flush!();
                out.push(Inline::Strong(parse_inline(&inner)));
                i = end + 9;
                continue;
            }
        }
        // 行内 HTML：<sup>正文</sup> / <sub>正文</sub>（选区快捷栏上下标按钮写入）。
        if ch == '<'
            && i + 5 <= c.len()
            && (c[i + 1..i + 5].iter().collect::<String>() == "sup>"
                || c[i + 1..i + 5].iter().collect::<String>() == "sub>")
        {
            let (is_sup, close, tag_len, close_len) = if c[i + 1..i + 5] == ['s', 'u', 'p', '>'] {
                (true, ['<', '/', 's', 'u', 'p', '>'], 5usize, 6usize)
            } else {
                (false, ['<', '/', 's', 'u', 'b', '>'], 5usize, 6usize)
            };
            if let Some(end) = find_seq(&c, i + tag_len, &close) {
                let inner: String = c[i + tag_len..end].iter().collect();
                flush!();
                let parsed = parse_inline(&inner);
                if is_sup {
                    out.push(Inline::Sup(parsed));
                } else {
                    out.push(Inline::Sub(parsed));
                }
                i = end + close_len;
                continue;
            }
        }
        if ch == '~' && i + 1 < c.len() && c[i + 1] == '~' {
            if let Some(end) = find_seq(&c, i + 2, &['~', '~']) {
                let inner: String = c[i + 2..end].iter().collect();
                flush!();
                out.push(Inline::Strike(parse_inline(&inner)));
                i = end + 2;
                continue;
            }
        }
        // 高亮 ==文字==：与删除线同理，成对才生效，落单的等号按普通文字处理。
        if ch == '=' && i + 1 < c.len() && c[i + 1] == '=' {
            if let Some(end) = find_seq(&c, i + 2, &['=', '=']) {
                let inner: String = c[i + 2..end].iter().collect();
                flush!();
                out.push(Inline::Highlight(parse_inline(&inner)));
                i = end + 2;
                continue;
            }
        }
        if ch == '*' || ch == '_' {
            if let Some(end) = find_seq(&c, i + 1, &[ch]) {
                if end > i + 1 {
                    let inner: String = c[i + 1..end].iter().collect();
                    flush!();
                    out.push(Inline::Emph(parse_inline(&inner)));
                    i = end + 1;
                    continue;
                }
            }
        }
        if ch == '<' {
            if let Some(end) = find_seq(&c, i + 1, &[b'>' as char]) {
                let inside: String = c[i + 1..end].iter().collect();
                if inside.starts_with("http://") || inside.starts_with("https://") {
                    flush!();
                    out.push(Inline::Link {
                        label: parse_inline(&inside),
                        url: inside,
                    });
                    i = end + 1;
                    continue;
                }
            }
        }
        buf.push(ch);
        i += 1;
    }
    flush!();
    out
}

// ---------------------------------------------------------------- 选区清除行内格式

/// 选区「清除格式」在行内源码上的一次带区间解析结果。
///
/// 只需要区分「保留原样」「可剥掉的受支持格式包裹」「可剥掉的行内代码/公式」
/// 与「本次不支持的格式」；行内代码/公式即使只选中一部分也整体退化成正文。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClearSpanKind {
    Text,
    Break,
    Wrapper,
    Code,
    CodeChip,
    Math,
    Unsupported,
}

#[derive(Clone, Debug)]
struct ClearSpan {
    /// 源码字符下标（`src.chars()` 下标），闭开区间 `[start, end)`。
    start: usize,
    end: usize,
    kind: ClearSpanKind,
    /// 包裹节点内部的子节点；叶子为空。坐标同样是整段源码的字符下标。
    children: Vec<ClearSpan>,
    /// 节点在所见文本（plain）里的字符数。
    plain_len: usize,
    /// 行内代码 / 公式退化后的字面正文。
    unwrapped: Option<String>,
}

fn clear_text_plain_len(cs: &[char]) -> usize {
    let mut i = 0usize;
    let mut n = 0usize;
    while i < cs.len() {
        if cs[i] == '\\' && i + 1 < cs.len() {
            i += 2;
        } else {
            i += 1;
        }
        n += 1;
    }
    n
}

fn clear_plain_len_of(cs: &[char]) -> usize {
    let s: String = cs.iter().collect();
    let mut out = String::new();
    plain_inline(&s, &mut out);
    out.chars().count()
}

/// 只允许字体颜色 / 高亮（`color`、`background`、`background-color`）的 `<span>`。
/// 带 `data-note`、`class`、`font-size` 等其他属性/样式的 span 属于「其他格式」，
/// 清除格式时必须整体拒绝，不能只剥掉一半标签。
fn clearable_span_tag(tag: &str) -> bool {
    let t = tag.trim().to_ascii_lowercase();
    let Some(inner) = t.strip_prefix('<').and_then(|x| x.strip_suffix('>')) else {
        return false;
    };
    let inner = inner.trim_end_matches('/').trim();
    let Some(rest) = inner.strip_prefix("span") else {
        return false;
    };
    if !(rest.is_empty() || rest.starts_with(char::is_whitespace)) {
        return false;
    }
    let b = rest.as_bytes();
    let mut i = 0usize;
    let mut saw_style = false;
    while i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let ks = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' {
            i += 1;
        }
        let key = &rest[ks..i];
        if key.is_empty() {
            return false;
        }
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if b.get(i) != Some(&b'=') {
            return false;
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let quote = match b.get(i) {
            Some(b'"') => {
                i += 1;
                Some(b'"')
            }
            Some(b'\'') => {
                i += 1;
                Some(b'\'')
            }
            _ => None,
        };
        let vs = i;
        if let Some(q) = quote {
            while i < b.len() && b[i] != q {
                i += 1;
            }
            if i >= b.len() {
                return false;
            }
            let value = &rest[vs..i];
            i += 1;
            if !key.eq_ignore_ascii_case("style") {
                return false;
            }
            saw_style = true;
            for decl in value.split(';') {
                let decl = decl.trim();
                if decl.is_empty() {
                    continue;
                }
                let Some((prop, val)) = decl.split_once(':') else {
                    return false;
                };
                let prop = prop.trim();
                let val = val.trim();
                if val.is_empty()
                    || !(prop.eq_ignore_ascii_case("color")
                        || prop.eq_ignore_ascii_case("background")
                        || prop.eq_ignore_ascii_case("background-color"))
                {
                    return false;
                }
            }
        } else {
            while i < b.len() && !b[i].is_ascii_whitespace() {
                i += 1;
            }
            if !key.eq_ignore_ascii_case("style") {
                return false;
            }
            let value = &rest[vs..i];
            saw_style = true;
            for decl in value.split(';') {
                let decl = decl.trim();
                if decl.is_empty() {
                    continue;
                }
                let Some((prop, val)) = decl.split_once(':') else {
                    return false;
                };
                let prop = prop.trim();
                let val = val.trim();
                if val.is_empty()
                    || !(prop.eq_ignore_ascii_case("color")
                        || prop.eq_ignore_ascii_case("background")
                        || prop.eq_ignore_ascii_case("background-color"))
                {
                    return false;
                }
            }
        }
    }
    saw_style
}

fn parse_clear_spans(cs: &[char], base: usize) -> Vec<ClearSpan> {
    let mut out: Vec<ClearSpan> = Vec::new();
    let mut text_start = 0usize;
    let mut i = 0usize;
    macro_rules! flush_text {
        () => {
            if text_start < i {
                out.push(ClearSpan {
                    start: base + text_start,
                    end: base + i,
                    kind: ClearSpanKind::Text,
                    children: Vec::new(),
                    plain_len: clear_text_plain_len(&cs[text_start..i]),
                    unwrapped: None,
                });
            }
        };
    }
    macro_rules! push_wrapper {
        ($start:expr, $inner_start:expr, $inner_end:expr, $end:expr) => {{
            let children = parse_clear_spans(&cs[$inner_start..$inner_end], base + $inner_start);
            let plain_len = children.iter().map(|c| c.plain_len).sum();
            out.push(ClearSpan {
                start: base + $start,
                end: base + $end,
                kind: ClearSpanKind::Wrapper,
                children,
                plain_len,
                unwrapped: None,
            });
        }};
    }
    macro_rules! push_leaf {
        ($start:expr, $end:expr, $kind:expr, $plain_len:expr) => {{
            out.push(ClearSpan {
                start: base + $start,
                end: base + $end,
                kind: $kind,
                children: Vec::new(),
                plain_len: $plain_len,
                unwrapped: None,
            });
        }};
    }
    macro_rules! push_unsupported {
        ($start:expr, $end:expr, $plain_len:expr) => {{
            out.push(ClearSpan {
                start: base + $start,
                end: base + $end,
                kind: ClearSpanKind::Unsupported,
                children: Vec::new(),
                plain_len: $plain_len,
                unwrapped: None,
            });
        }};
    }

    while i < cs.len() {
        let ch = cs[i];
        // 数学公式：优先于反斜杠转义，与 parse_inline_slow 同序。
        if (ch == '$'
            || ch == '^'
            || (ch == '\\' && matches!(cs.get(i + 1), Some('(') | Some('['))))
            && let Some(m) = markd_core_math::scan_inline_math_chars(cs, i)
        {
            flush_text!();
            let tex = m.tex.clone();
            let len = tex.chars().count();
            out.push(ClearSpan {
                start: base + i,
                end: base + m.end,
                kind: ClearSpanKind::Math,
                children: Vec::new(),
                plain_len: len,
                unwrapped: Some(tex),
            });
            i = m.end;
            text_start = i;
            continue;
        }
        if ch == '\\' && i + 1 < cs.len() {
            i += 2;
            continue;
        }
        if ch == '\n' {
            flush_text!();
            push_leaf!(i, i + 1, ClearSpanKind::Break, 1);
            i += 1;
            text_start = i;
            continue;
        }
        if ch == '`' {
            let mut n = 1usize;
            while i + n < cs.len() && cs[i + n] == '`' {
                n += 1;
            }
            let mut j = i + n;
            let mut found = None;
            while j < cs.len() {
                if cs[j] == '`' {
                    let rs = j;
                    let mut k = j;
                    while k < cs.len() && cs[k] == '`' {
                        k += 1;
                    }
                    if k - rs == n {
                        found = Some((rs, k));
                        break;
                    }
                    j = k;
                } else {
                    j += 1;
                }
            }
            if let Some((rs, k)) = found {
                let mut inner_start = i + n;
                let mut inner_end = rs;
                if n > 1
                    && inner_end > inner_start + 1
                    && cs[inner_start] == ' '
                    && cs[inner_end - 1] == ' '
                    && cs[inner_start..inner_end].iter().any(|&x| x != ' ')
                {
                    inner_start += 1;
                    inner_end -= 1;
                }
                let inner: String = cs[inner_start..inner_end].iter().collect();
                flush_text!();
                let len = inner.chars().count();
                out.push(ClearSpan {
                    start: base + i,
                    end: base + k,
                    kind: ClearSpanKind::Code,
                    children: Vec::new(),
                    plain_len: len,
                    unwrapped: Some(inner),
                });
                i = k;
                text_start = i;
                continue;
            }
        }
        if ch == '<'
            && let Some((_style, inner, next)) = crate::inline_code::chip_tag_chars(cs, i)
        {
            flush_text!();
            let len = inner.chars().count();
            out.push(ClearSpan {
                start: base + i,
                end: base + next,
                kind: ClearSpanKind::CodeChip,
                children: Vec::new(),
                plain_len: len,
                unwrapped: Some(inner),
            });
            i = next;
            text_start = i;
            continue;
        }
        if ch == '!' && i + 1 < cs.len() && cs[i + 1] == '[' {
            if let Some((alt, _url, end)) = parse_link(cs, i + 1) {
                let (width, end) = image_width_attr(cs, end);
                let _ = width;
                flush_text!();
                let len = alt.chars().count();
                push_unsupported!(i, end, len);
                i = end;
                text_start = i;
                continue;
            }
        }
        if ch == '#'
            && let Some((_, end)) = tag_at_chars(cs, i)
        {
            let inner: String = cs[i + 1..end].iter().collect();
            flush_text!();
            let len = wiki_visible_len(&inner);
            push_unsupported!(i, end, len);
            i = end;
            text_start = i;
            continue;
        }
        if ch == '[' {
            if i + 1 < cs.len() && cs[i + 1] == '[' {
                let mut close = None;
                let mut k = i + 2;
                while k + 1 < cs.len() {
                    if cs[k] == '\n' || cs[k] == '\r' {
                        break;
                    }
                    if cs[k] == ']' && cs[k + 1] == ']' {
                        close = Some(k);
                        break;
                    }
                    k += 1;
                }
                if let Some(end) = close {
                    let inner: String = cs[i + 2..end].iter().collect();
                    if let Some((_doc, _target, _)) = block_ref_parts(&inner) {
                        flush_text!();
                        let len = block_ref_display(&inner).chars().count();
                        push_unsupported!(i, end + 2, len);
                        i = end + 2;
                        text_start = i;
                        continue;
                    }
                }
            }
            if i + 1 < cs.len() && cs[i + 1] == '^' {
                if let Some(end) = find_seq(cs, i + 2, &[']']) {
                    let id: String = cs[i + 2..end].iter().collect();
                    flush_text!();
                    let len = id.chars().count();
                    push_unsupported!(i, end + 1, len);
                    i = end + 1;
                    text_start = i;
                    continue;
                }
            }
            if let Some((label, _url, end)) = parse_link(cs, i) {
                flush_text!();
                let len = {
                    let mut s = String::new();
                    plain_inline(&label, &mut s);
                    s.chars().count()
                };
                push_unsupported!(i, end, len);
                i = end;
                text_start = i;
                continue;
            }
        }
        if (ch == '*' || ch == '_') && i + 1 < cs.len() && cs[i + 1] == ch {
            if let Some(end) = find_seq(cs, i + 2, &[ch, ch]) {
                flush_text!();
                push_wrapper!(i, i + 2, end, end + 2);
                i = end + 2;
                text_start = i;
                continue;
            }
        }
        if ch == '<' {
            if let Some(n) = break_tag_len(&cs[i..]) {
                flush_text!();
                push_leaf!(i, i + n, ClearSpanKind::Break, 1);
                i += n;
                text_start = i;
                continue;
            }
            if let Some((_tag, next)) = anchor_tag_chars(cs, i) {
                flush_text!();
                push_unsupported!(i, next, 0);
                i = next;
                text_start = i;
                continue;
            }
            if let Some((tag, after)) = open_tag_at_chars(cs, i, "span") {
                if let Some(close) = span_close_chars(cs, after) {
                    flush_text!();
                    if clearable_span_tag(&tag) {
                        push_wrapper!(i, after, close, close + 7);
                    } else {
                        let plen = clear_plain_len_of(&cs[after..close]);
                        push_unsupported!(i, close + 7, plen);
                    }
                    i = close + 7;
                    text_start = i;
                    continue;
                }
            }
            if let Some((alt, _url, _width, next)) = html_img_tag_chars(cs, i) {
                flush_text!();
                let len = alt.chars().count();
                push_unsupported!(i, next, len);
                i = next;
                text_start = i;
                continue;
            }
        }
        if ch == '<' {
            if let Some((_color, next)) = underline_open_chars(cs, i) {
                if let Some(end) = find_seq(cs, next, &['<', '/', 'u', '>']) {
                    flush_text!();
                    push_wrapper!(i, next, end, end + 4);
                    i = end + 4;
                    text_start = i;
                    continue;
                }
            }
        }
        if ch == '<' && i + 4 <= cs.len() && cs[i + 1..i + 4].iter().collect::<String>() == "em>" {
            if let Some(end) = find_seq(cs, i + 4, &['<', '/', 'e', 'm', '>']) {
                flush_text!();
                push_wrapper!(i, i + 4, end, end + 5);
                i = end + 5;
                text_start = i;
                continue;
            }
        }
        if ch == '<'
            && i + 8 <= cs.len()
            && cs[i + 1..i + 8].iter().collect::<String>() == "strong>"
        {
            if let Some(end) = find_seq(cs, i + 8, &['<', '/', 's', 't', 'r', 'o', 'n', 'g', '>']) {
                flush_text!();
                push_wrapper!(i, i + 8, end, end + 9);
                i = end + 9;
                text_start = i;
                continue;
            }
        }
        if ch == '<'
            && i + 5 <= cs.len()
            && (cs[i + 1..i + 5].iter().collect::<String>() == "sup>"
                || cs[i + 1..i + 5].iter().collect::<String>() == "sub>")
        {
            let (close, tag_len, close_len) = if cs[i + 1..i + 5] == ['s', 'u', 'p', '>'] {
                (['<', '/', 's', 'u', 'p', '>'], 5usize, 6usize)
            } else {
                (['<', '/', 's', 'u', 'b', '>'], 5usize, 6usize)
            };
            if let Some(end) = find_seq(cs, i + tag_len, &close) {
                flush_text!();
                let plen = clear_plain_len_of(&cs[i + tag_len..end]);
                push_unsupported!(i, end + close_len, plen);
                i = end + close_len;
                text_start = i;
                continue;
            }
        }
        if ch == '~' && i + 1 < cs.len() && cs[i + 1] == '~' {
            if let Some(end) = find_seq(cs, i + 2, &['~', '~']) {
                flush_text!();
                push_wrapper!(i, i + 2, end, end + 2);
                i = end + 2;
                text_start = i;
                continue;
            }
        }
        if ch == '=' && i + 1 < cs.len() && cs[i + 1] == '=' {
            if let Some(end) = find_seq(cs, i + 2, &['=', '=']) {
                flush_text!();
                push_wrapper!(i, i + 2, end, end + 2);
                i = end + 2;
                text_start = i;
                continue;
            }
        }
        if ch == '*' || ch == '_' {
            if let Some(end) = find_seq(cs, i + 1, &[ch]) {
                if end > i + 1 {
                    flush_text!();
                    push_wrapper!(i, i + 1, end, end + 1);
                    i = end + 1;
                    text_start = i;
                    continue;
                }
            }
        }
        if ch == '<' {
            if let Some(end) = find_seq(cs, i + 1, &['>']) {
                let inside: String = cs[i + 1..end].iter().collect();
                if inside.starts_with("http://") || inside.starts_with("https://") {
                    flush_text!();
                    let mut plain = String::new();
                    plain_inline(&inside, &mut plain);
                    let len = plain.chars().count();
                    push_unsupported!(i, end + 1, len);
                    i = end + 1;
                    text_start = i;
                    continue;
                }
            }
        }
        i += 1;
    }
    flush_text!();
    out
}

fn clear_rewrite_node(
    node: &ClearSpan,
    src: &str,
    char_byte: &[usize],
    lo: usize,
    hi: usize,
) -> Result<String, ()> {
    let original = || src[char_byte[node.start]..char_byte[node.end]].to_string();
    if lo >= hi || node.plain_len == 0 {
        return Ok(original());
    }
    match node.kind {
        ClearSpanKind::Text | ClearSpanKind::Break => Ok(original()),
        ClearSpanKind::Unsupported => Err(()),
        ClearSpanKind::Code | ClearSpanKind::CodeChip | ClearSpanKind::Math => {
            Ok(node.unwrapped.clone().unwrap_or_else(|| original()))
        }
        ClearSpanKind::Wrapper => {
            let mut out = String::new();
            let mut p = 0usize;
            let mut overlapped = false;
            for child in &node.children {
                let c0 = p;
                let c1 = p + child.plain_len;
                p = c1;
                if c0 < hi && lo < c1 {
                    let l = lo.saturating_sub(c0);
                    let h = (hi - c0).min(child.plain_len);
                    out.push_str(&clear_rewrite_node(child, src, char_byte, l, h)?);
                    overlapped = true;
                } else {
                    out.push_str(&src[char_byte[child.start]..char_byte[child.end]]);
                }
            }
            if !overlapped {
                return Err(());
            }
            Ok(out)
        }
    }
}

/// 清除 `src` 里 plain 字符区间 `[lo, hi)` 上的受支持行内格式：加粗、斜体、
/// 下划线、删除线、高亮、字体颜色/高亮 span、行内代码、行内公式。
///
/// 选区覆盖到的受支持包裹节点整体退化成正文，选区之外的内容（包括链接、上下标、
/// 批注 span 等未受支持格式）按原源码字节原样保留。若选区碰到任何未受支持的
/// 行内格式，返回 `Err(())`，调用方必须保持原文不动并提示「暂不支持」。
pub fn clear_inline_format_range(src: &str, lo: usize, hi: usize) -> Result<String, ()> {
    if lo >= hi {
        return Ok(src.to_string());
    }
    let chars: Vec<char> = src.chars().collect();
    let mut char_byte = Vec::with_capacity(chars.len() + 1);
    char_byte.extend(src.char_indices().map(|(b, _)| b));
    char_byte.push(src.len());
    let nodes = parse_clear_spans(&chars, 0);
    let mut out = String::with_capacity(src.len());
    let mut p = 0usize;
    for node in &nodes {
        let p0 = p;
        let p1 = p + node.plain_len;
        p = p1;
        if p0 < hi && lo < p1 {
            let l = lo.saturating_sub(p0);
            let h = (hi - p0).min(node.plain_len);
            out.push_str(&clear_rewrite_node(node, src, &char_byte, l, h)?);
        } else {
            out.push_str(&src[char_byte[node.start]..char_byte[node.end]]);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- 块级解析

fn heading(line: &str) -> Option<(u8, &str)> {
    let bytes = line.as_bytes();
    let mut n = 0usize;
    while n < bytes.len() && bytes[n] == b'#' {
        n += 1;
    }
    if (1..=6).contains(&n) && bytes.get(n) == Some(&b' ') {
        Some((n as u8, &line[n + 1..]))
    } else {
        None
    }
}

/// 判断分隔线。原实现是 `chars().filter(...).collect::<String>()` 后连扫三遍，
/// 而它被块扫描与段落合并对**每一行**各调一次：1000 万字约 66 万行就要分配
/// 66 万次中间 String，2 亿字 1248 万行更是直接把解析拖到十几秒。
///
/// 这里改成一次字节遍历：绝大多数行是纯 ASCII，走快路径零分配；只有出现
/// 非 ASCII 字节（如 U+3000 全角空格）才回退到原来的 char 实现，语义完全一致。
/// 单行源码是否就是分割线语法（`---` / `***` / `___` / `<hr>` 等）。
/// 编辑区用它在用户敲完 `---` 但尚未回车时暂存为普通文本，回车后再提交成块。
pub fn is_rule_source(src: &str) -> bool {
    is_rule(src.trim_end())
}

fn is_rule(line: &str) -> bool {
    // 内嵌 HTML 的 `<hr>`：整行就是一枚标签时等价于 `---`。
    // 先用长度短路——`is_rule` 对每一行都要调，段落行普遍比这枚标签长。
    if line.len() <= 16 && is_hr_tag(line) {
        return true;
    }
    let bytes = line.as_bytes();
    if bytes.is_ascii() {
        let mut marker = 0u8;
        let mut n = 0usize;
        for &b in bytes {
            if b.is_ascii_whitespace() {
                continue;
            }
            if !matches!(b, b'-' | b'*' | b'_') {
                return false;
            }
            if marker == 0 {
                marker = b;
            } else if marker != b {
                return false;
            }
            n += 1;
        }
        return n >= 3;
    }
    let t: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3
        && (t.chars().all(|c| c == '-')
            || t.chars().all(|c| c == '*')
            || t.chars().all(|c| c == '_'))
}

/// 拆掉行首连续的 `>` 与紧随的空格，返回 (引用层级, 去掉前缀的正文)。
fn quote_level(line: &str) -> Option<(usize, &str)> {
    let t = line.trim_end();
    let rest = t.trim_start_matches('>');
    let level = t.len() - rest.len();
    if level == 0 {
        return None;
    }
    Some((level, rest.trim_start_matches(' ')))
}

/// 与 `quote_level` 相同，但只剥掉 `>` 后紧跟的一个空格，保留代码正文的缩进
/// （引用里的代码块 / 代码组每行都带 `> `，不能把代码自身的空格一起吃掉）。
fn quote_level_code(line: &str) -> Option<(usize, &str)> {
    let rest = line.trim_start_matches('>');
    let level = line.len() - rest.len();
    if level == 0 {
        return None;
    }
    Some((level, rest.strip_prefix(' ').unwrap_or(rest)))
}

/// 引用行是否是提示框标记，返回语义与标记占用的字节数。
/// 大小写不敏感，标记后可以有空格。
fn callout_marker(body: &str) -> Option<(CalloutKind, usize)> {
    let b = body.trim_start().as_bytes();
    for kind in CalloutKind::ALL {
        let marker = kind.marker().as_bytes();
        if b.len() >= marker.len() && b[..marker.len()].eq_ignore_ascii_case(marker) {
            return Some((kind, marker.len()));
        }
    }
    None
}

/// 从 `lines[i]` 起收一整段 `> [!NOTE]` / `> [!TIP]` 等提示框：
/// 返回 (tag, 正文, 结束行下标（不含）)。
///
/// 同一引用层级的连续行都算框内内容；`>` 空行也保留在源码里，只在构行内树时
/// 把末尾空行裁掉。源码原样交回 `block_source`，所以 Hybrid View 无损往返。
fn callout_block(lines: &[&str], i: usize) -> Option<(String, String, usize)> {
    let (level, first) = quote_level(lines[i])?;
    let (kind, marker) = callout_marker(first)?;
    let rest = first.trim_start()[marker..].trim();
    let mut body = if rest.is_empty() {
        Vec::new()
    } else {
        vec![rest.to_string()]
    };
    let mut j = i + 1;
    while let Some((lv, text)) = lines.get(j).and_then(|l| quote_level(l)) {
        if lv != level {
            break;
        }
        body.push(text.to_string());
        j += 1;
    }
    while body.last().is_some_and(|s| s.trim().is_empty()) {
        body.pop();
    }
    Some((kind.tag().to_string(), body.join("\n"), j))
}

/// 引用里的围栏代码块起始行：`> ```lang` / `>> ~~~`。
fn quote_fence(line: &str) -> Option<(usize, &str)> {
    let (level, body) = quote_level(line)?;
    if body.starts_with("```") || body.starts_with("~~~") {
        Some((level, body))
    } else {
        None
    }
}

fn footnote_def(line: &str) -> Option<(&str, &str)> {
    if !line.starts_with("[^") {
        return None;
    }
    let end = line.find("]:")?;
    Some((&line[2..end], line[end + 2..].trim()))
}

/// 列表 preset 样式后缀的长度：`s` 必须以 `:` 开头，后接 1 个以上
/// `[a-z0-9-]` 字符。返回包含冒号在内的字节长度（如 `:square` → 7）。
/// 解析器只认这个格式，样式 ID 的语义由渲染/编辑层解释。
pub fn list_style_suffix_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    if b.first() != Some(&b':') {
        return None;
    }
    let mut i = 1usize;
    while i < b.len() && (b[i].is_ascii_lowercase() || b[i].is_ascii_digit() || b[i] == b'-') {
        i += 1;
    }
    (i > 1).then_some(i)
}

/// 列表标记里携带的样式 ID（`-:square` → `square`、`1.:cn` → `cn`、
/// `- [ ]:star` → `star`）；传统 `-` / `1.` / `- [ ]` 返回 `None`。
pub fn marker_style(marker: &str) -> Option<&str> {
    marker.split_once(':').map(|(_, style)| style)
}

/// 是否为有序列表标记（`1.` / `1)` / `1.:cn` / `3):circled`）。
pub fn is_ordered_marker(marker: &str) -> bool {
    let b = marker.as_bytes();
    let mut i = 0usize;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    i > 0 && matches!(b.get(i), Some(b'.' | b')'))
}

/// 返回 (缩进, 标记, 是否任务项及勾选状态, 正文)。
///
/// 除了传统标记 `-` / `1.` / `- [ ]`，还支持携带列表预设样式 ID：
/// 无序 `-:square`、任务 `- [ ]:star` / `- [x]:star`、有序 `1.:cn` /
/// `1.:multi-cn`。样式 ID 只在 `:` 后、空格（或行尾）前，保持 Markdown
/// 原有源码无损往返。空项（行尾无空格）同样可解析，方便回车退出列表。
fn list_marker(line: &str) -> Option<(usize, String, Option<bool>, &str)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let rest = &line[indent..];
    let b = rest.as_bytes();
    if b.is_empty() {
        return None;
    }

    // 无序 / 任务：`-` `*` `+` 后接空格（或单独一个标记 / 样式后缀）。
    if matches!(b[0], b'-' | b'*' | b'+') {
        // 无序预设：`-:square`
        if b.get(1) == Some(&b':') {
            let len = list_style_suffix_len(&rest[1..])?;
            let end = 1 + len;
            if end < b.len() && b[end] != b' ' {
                return None;
            }
            let marker = rest[..end].to_string();
            return Some((indent, marker, None, rest[end..].trim_start_matches(' ')));
        }
        // 孤立一个 `-` / `*` / `+` 仍是普通文本：只有标记后跟空格（或任务项 /
        // 预设样式后缀）才认成列表，避免用户刚敲下横杠就冒出列表圆点。
        if b.len() < 2 || b[1] != b' ' {
            return None;
        }
        let after = &rest[2..];
        // 任务项：`- [ ]` / `- [x]`，可再接 `:<style>`；空项行尾允许无空格。
        if after.len() >= 3
            && after.as_bytes()[0] == b'['
            && after.as_bytes()[2] == b']'
            && matches!(after.as_bytes()[1], b' ' | b'x' | b'X')
        {
            let mut end = 2 + 3; // "- [ ]"
            if b.get(end) == Some(&b':') {
                let len = list_style_suffix_len(&rest[end..])?;
                end += len;
                if end < b.len() && b[end] != b' ' {
                    return None;
                }
            } else if end < b.len() && b[end] != b' ' {
                // 类似 "- [ ]abc" 不是任务项，退回普通无序项（正文从 "[ ]abc" 开始）。
                let marker = rest[..1].to_string();
                return Some((indent, marker, None, after.trim_start_matches(' ')));
            }
            let checked = after.as_bytes()[1] != b' ';
            let marker = rest[..end].to_string();
            return Some((
                indent,
                marker,
                Some(checked),
                rest[end..].trim_start_matches(' '),
            ));
        }
        let marker = rest[..1].to_string();
        let body = after.trim_start_matches(' ');
        return Some((indent, marker, None, body));
    }

    // 有序标记：数字 + `.`/`)` + 可选 `:<style>`，后面必须跟空格才算列表。
    // 只有标记本身（如 `1.` / `1)` / `1.:cn`）时保持普通文字，否则用户刚敲下
    // `1.` 想继续输入 `1.1` 就会被立刻吞成有序列表；显式插入的有序列表
    // 始终写作 `1. `（带空格），不受影响。
    let mut k = 0usize;
    while k < b.len() && b[k].is_ascii_digit() {
        k += 1;
    }
    if k == 0 || k >= b.len() || (b[k] != b'.' && b[k] != b')') {
        return None;
    }
    let mut end = k + 1;
    if b.get(end) == Some(&b':') {
        let len = list_style_suffix_len(&rest[end..])?;
        end += len;
    }
    if b.get(end) != Some(&b' ') {
        return None;
    }
    let marker = rest[..end].to_string();
    Some((indent, marker, None, rest[end..].trim_start_matches(' ')))
}

fn split_cells(line: &str) -> Vec<String> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    // 按未转义的 `|` 切分；`\|` 留在单元格里，交给行内解析器还原成字面竖线，
    // 这样从 TSV / CSV 导入含 `|` 的单元格后重建源码也不会把列劈开。
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut escaped = false;
    for ch in t.chars() {
        if escaped {
            cur.push('\\');
            cur.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '|' {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    if escaped {
        cur.push('\\');
    }
    cells.push(cur.trim().to_string());
    cells
}

/// 代码组外层围栏：4 个及以上反引号 + `code-group`。
fn code_group_open(t: &str) -> Option<usize> {
    let n = t.chars().take_while(|c| *c == '`').count();
    if n < 4 {
        return None;
    }
    let info = t[n..].trim();
    (info.eq_ignore_ascii_case("code-group") || info.eq_ignore_ascii_case("codegroup")).then_some(n)
}

/// 纯围栏闭合行：反引号数量 >= n，后面没有 info 文字。
fn is_fence_close(line: &str, n: usize) -> bool {
    let t = line.trim();
    let m = t.chars().take_while(|c| *c == '`').count();
    m >= n && t[m..].trim().is_empty()
}

/// CommonMark 允许围栏开闭行带 0–3 个前导空格（4 个及以上算缩进代码块）。
/// 返回 `(前导空格数, 围栏字符, info 字符串)`。
fn fence_open(line: &str) -> Option<(usize, &'static str, &str)> {
    let indent = line.bytes().take_while(|b| *b == b' ').count();
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    if rest.starts_with("```") {
        Some((indent, "```", &rest[3..]))
    } else if rest.starts_with("~~~") {
        Some((indent, "~~~", &rest[3..]))
    } else {
        None
    }
}

/// 与 `fence_open` 配套的闭合行判定：最多 3 空格缩进，同类围栏字符 >= n，余下只有空白。
fn fence_close(line: &str, fence: &str, n: usize) -> bool {
    let indent = line.bytes().take_while(|b| *b == b' ').count();
    if indent > 3 {
        return false;
    }
    let t = line[indent..].trim_end();
    let ch = fence.chars().next().unwrap_or('`');
    let m = t.chars().take_while(|c| *c == ch).count();
    m >= n && t[m..].trim().is_empty()
}

/// 解析代码组内部的 ```lang 段落；每个段落是一组「打开围栏 → 代码 → 关闭围栏」。
fn parse_code_group_items(body: &[String]) -> Vec<CodeGroupItem> {
    let mut items = Vec::new();
    let mut i = 0usize;
    while i < body.len() {
        let line = body[i].trim_start();
        let n = line.chars().take_while(|c| *c == '`').count();
        if n < 3 {
            i += 1;
            continue;
        }
        let lang = line[n..].trim().to_string();
        let mut code: Vec<String> = Vec::new();
        let mut j = i + 1;
        while j < body.len()
            && body[j]
                .trim_start()
                .chars()
                .take_while(|c| *c == '`')
                .count()
                < 3
        {
            code.push(body[j].clone());
            j += 1;
        }
        items.push(CodeGroupItem {
            lang,
            code: code.join("\n"),
        });
        i = if j < body.len() { j + 1 } else { j };
    }
    items
}

/// 由标签列表生成规范化的代码组源码（编辑器写回、插入模板共用）。
pub fn code_group_source(items: &[CodeGroupItem]) -> String {
    code_group_source_quoted(items, 0)
}

/// 代码组源码，可指定引用层级：`quote > 0` 时每一行都加 `>` 前缀
/// （引用内的代码组必须逐行带前缀，否则写回后会「跑出」引用）。
pub fn code_group_source_quoted(items: &[CodeGroupItem], quote: usize) -> String {
    let mut out = String::from("````code-group\n");
    for it in items {
        out.push_str("```");
        out.push_str(&it.lang);
        out.push('\n');
        out.push_str(&it.code);
        out.push_str("\n```\n");
    }
    out.push_str("````");
    if quote == 0 {
        return out;
    }
    let p = ">".repeat(quote);
    out.split('\n')
        .map(|line| {
            if line.is_empty() {
                p.clone()
            } else {
                format!("{p} {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 识别动态数据块的 `^ live-table ...` 元数据行：`^` 后紧跟 `live-table` 标记。
fn is_live_table_meta_line(line: &str) -> bool {
    let Some(rest) = line.trim_start().strip_prefix('^') else {
        return false;
    };
    let rest = rest.trim_start();
    match rest.strip_prefix("live-table") {
        Some(after) => after.is_empty() || after.starts_with(char::is_whitespace),
        None => false,
    }
}

/// 规范化表格标题：折叠连续空白并去掉首尾空白。
pub fn normalize_table_caption(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 从表格源码的分隔行（`| :--- | ---: |`）反推用户拖拽保存的列宽权重。
///
/// 分隔行里每 8px 写一个 `-`（见 `table_source_with_widths`），这里按同一比例
/// 还原成像素口径的权重：默认等宽表格每列都是 3 个 `-`，或者手写源码里各列
/// 连字符数相同，都返回 `None`，继续走「智能列宽」；只有用户真正拖拽过列宽
/// （各列连字符数不同）时才返回权重，渲染/编辑两态都按同一组比例分配可用宽度，
/// 源码也保持纯 Markdown、可读可往返。
pub fn table_width_weights(source: &str) -> Option<Vec<f32>> {
    let sep = source.lines().find(|line| {
        let t = line.trim();
        t.contains('|')
            && t.contains('-')
            && t.chars()
                .all(|c| c == '|' || c == '-' || c == ':' || c.is_whitespace())
    })?;
    let dashes: Vec<f32> = split_cells(sep)
        .iter()
        .map(|c| c.chars().filter(|ch| *ch == '-').count() as f32 * 8.0)
        .collect();
    if dashes.len() < 2 || dashes.iter().any(|d| *d <= 0.0) {
        return None;
    }
    let first = dashes[0];
    if dashes.iter().all(|d| (*d - first).abs() < 0.01) {
        return None;
    }
    Some(dashes)
}

/// 识别 Pandoc table_captions 标题行：`:` 或 `Table:` 后跟空白与标题文字。
/// 返回规范化后的标题；不是标题行或标题为空时返回 None。
pub fn table_caption_line(line: &str) -> Option<String> {
    let t = line.trim_start();
    let rest = if let Some(r) = t.strip_prefix(':') {
        r
    } else if t.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("table:")) {
        &t[6..]
    } else {
        return None;
    };
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let cap = normalize_table_caption(rest);
    if cap.is_empty() { None } else { Some(cap) }
}

/// `lines[i]` 是一行合法的 Pandoc 表格标题，且其后（允许隔空行）紧跟一张
/// 非活表时，返回 `(标题, 表格起始行)`。段落合并循环也靠它及时断开，
/// 否则「上一段」会直接把标题行吞进段落，重新打开文档后标题就失效了。
fn table_caption_target(lines: &[&str], i: usize) -> Option<(String, usize)> {
    let cap = table_caption_line(lines.get(i)?.trim_end())?;
    let mut tj = i + 1;
    while tj < lines.len() && lines[tj].trim().is_empty() {
        tj += 1;
    }
    if tj + 1 >= lines.len() || !is_table_start(lines, tj) {
        return None;
    }
    let mut te = tj + 2;
    while te < lines.len() && !lines[te].trim().is_empty() && lines[te].contains('|') {
        te += 1;
    }
    let is_live = lines.get(te).is_some_and(|l| is_live_table_meta_line(l));
    if is_live { None } else { Some((cap, tj)) }
}

fn is_table_start(lines: &[&str], i: usize) -> bool {
    if i + 1 >= lines.len() || !lines[i].contains('|') {
        return false;
    }
    let sep = lines[i + 1].trim();
    sep.contains('|')
        && sep.contains('-')
        && sep
            .chars()
            .all(|c| c == '|' || c == '-' || c == ':' || c.is_whitespace())
}

fn parse_align(line: &str) -> Vec<Align> {
    split_cells(line)
        .iter()
        .map(|c| {
            let t = c.trim();
            let center = t.starts_with(':') && t.ends_with(':');
            let right = !center && t.ends_with(':');
            if center {
                Align::Center
            } else if right {
                Align::Right
            } else {
                Align::Left
            }
        })
        .collect()
}

/// 公式定界符识别与 LaTeX 抽取统一由 `markd-core-math` 负责，这里保留旧路径的
/// `markd_core_ast::ast::{inline_math_tex, display_math_tex}` 兼容导出。
pub use markd_core_math::{display_math_tex, inline_math_tex};

/// 一条待解析的行内文本。能借用原文的一律借用（标题/引用/列表项/脚注/单行段落
/// 都是 `src` 的切片），只有需要拼行或切格子的才 own 一份，避免多一次全文拷贝。
enum JobText<'a> {
    Borrowed(&'a str),
    Owned(String),
}

impl JobText<'_> {
    fn as_str(&self) -> &str {
        match self {
            JobText::Borrowed(s) => s,
            JobText::Owned(s) => s,
        }
    }
}

/// 表格各单元格的输入下标，形状与 `Block::Table` 的 `head` / `rows` 一致。
struct TableShape {
    head: Vec<usize>,
    rows: Vec<Vec<usize>>,
}

/// 块扫描登记、扫描结束后统一执行的行内解析任务。
///
/// 为什么要摊开：`parse_inline` 是纯函数（同输入必同输出，且与块结构无关），
/// 而它连同其内部的 `Vec<char>`／`Vec<Inline>` 分配占到大文档解析时间的一半以上。
/// 摊平之后可以分片给多核，块结构、块源码、块下标仍由单线程扫描器原样决定，
/// 并行只影响「谁来算这份行内树」，不影响任何结构语义。
struct InlineJobs<'a> {
    inputs: Vec<JobText<'a>>,
    /// `(块下标, 输入下标)`：段落/标题/引用/列表项/脚注，一块一条。
    singles: Vec<(usize, usize)>,
    lists: Vec<(usize, Vec<usize>)>,
    tables: Vec<(usize, TableShape)>,
    /// 大文档快开模式：不登记任务、不构建行内树，渲染时按需补。
    skip: bool,
}

impl<'a> InlineJobs<'a> {
    fn new(skip: bool) -> Self {
        Self {
            inputs: Vec::new(),
            singles: Vec::new(),
            lists: Vec::new(),
            tables: Vec::new(),
            skip,
        }
    }

    fn add(&mut self, text: JobText<'a>) -> usize {
        if self.skip {
            return 0;
        }
        self.inputs.push(text);
        self.inputs.len() - 1
    }

    fn borrow(&mut self, s: &'a str) -> usize {
        self.add(JobText::Borrowed(s))
    }

    fn owned(&mut self, s: String) -> usize {
        self.add(JobText::Owned(s))
    }

    fn single(&mut self, block: usize, input: usize) {
        if self.skip {
            return;
        }
        self.singles.push((block, input));
    }

    fn list(&mut self, block: usize, items: Vec<usize>) {
        if self.skip {
            return;
        }
        self.lists.push((block, items));
    }

    fn table(&mut self, block: usize, head: Vec<usize>, rows: Vec<Vec<usize>>) {
        if self.skip {
            return;
        }
        self.tables.push((block, TableShape { head, rows }));
    }

    /// 跑完所有行内解析并写回。写回是「搬走」而不是复制：每个输入下标只被用一次。
    fn fill(self, blocks: &mut [Block], threads: usize) {
        if self.skip {
            return;
        }
        let mut results = parse_inlines(&self.inputs, threads);
        for (b, n) in &self.singles {
            set_content(&mut blocks[*b], std::mem::take(&mut results[*n]));
        }
        for (b, items) in &self.lists {
            if let Block::List { items: dst, .. } = &mut blocks[*b] {
                for (item, n) in dst.iter_mut().zip(items) {
                    item.content = std::mem::take(&mut results[*n]);
                }
            }
        }
        for (b, shape) in &self.tables {
            let head: Vec<Vec<Inline>> = shape
                .head
                .iter()
                .map(|n| std::mem::take(&mut results[*n]))
                .collect();
            let rows: Vec<Vec<Vec<Inline>>> = shape
                .rows
                .iter()
                .map(|r| r.iter().map(|n| std::mem::take(&mut results[*n])).collect())
                .collect();
            match &mut blocks[*b] {
                Block::Table {
                    head: h, rows: w, ..
                }
                | Block::LiveTable {
                    head: h, rows: w, ..
                } => {
                    *h = head;
                    *w = rows;
                }
                other => panic!("表格的行内结果写到了非表格块：{other:?}"),
            }
        }
    }
}

/// 行内分片用的线程数：大文档解析/快开时直接吃满可用核心。
/// 小文档在 `parse_inlines` 里另走串行，不会为了几百字节起线程。
fn inline_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
}

/// 把一批行内文本解析成行内树：量少串行（起线程比解析本身贵），量大分片到多核。
fn parse_inlines(inputs: &[JobText], threads: usize) -> Vec<Vec<Inline>> {
    let serial = || inputs.iter().map(|t| parse_inline(t.as_str())).collect();
    if inputs.len() < 512 || threads < 2 {
        return serial();
    }
    let mut out = vec![Vec::<Inline>::new(); inputs.len()];
    let chunk = inputs.len().div_ceil(threads);
    std::thread::scope(|s| {
        for (dst, src) in out.chunks_mut(chunk).zip(inputs.chunks(chunk)) {
            s.spawn(move || {
                for (d, t) in dst.iter_mut().zip(src) {
                    *d = parse_inline(t.as_str());
                }
            });
        }
    });
    out
}

/// 把行内树写回它所属的块。只支持「带行内内容」的那几种块，
/// 写错类型说明扫描器与任务登记表脱节了——那是内部不变量被破坏，直接崩比丢内容好。
fn set_content(b: &mut Block, content: Vec<Inline>) {
    match b {
        Block::Heading { content: c, .. }
        | Block::Paragraph { content: c, .. }
        | Block::Div { content: c, .. }
        | Block::Quote { content: c, .. }
        | Block::Footnote { content: c, .. } => *c = content,
        other => panic!("行内结果写到了不支持行内的块：{other:?}"),
    }
}

/// 块级解析入口：结构与行内内容都算好。
pub fn parse(src: &str) -> Vec<Block> {
    parse_with(src, inline_threads())
}

/// 自动选择解析路径：小文档走串行（起线程比解析本身贵），
/// 大文档走按空行切片的并行解析。阈值按实测定：1000 万字（24MB）串行约 0.55s，
/// 此时并行收益已能盖过切分与起线程成本。
pub fn parse_auto(src: &str) -> Vec<Block> {
    if src.len() < 4 * 1024 * 1024 {
        parse(src)
    } else {
        // 大文档：源码由所有块共享，块不再各拷一份；行内树渲染时按需补。
        let shared = std::sync::Arc::new(SharedText::from_string(src.to_string()));
        parse_parallel_inner(shared.as_str(), Some(&shared), None)
    }
}

/// 找可以安全切片的空行下标。
///
/// Markdown 的块（段落、表格、列表、标题、引用）都不会跨空行延续，唯一例外是
/// 围栏代码块/数学块/front matter——它们的正文里可以有空行。这里用一遍轻量
/// 状态机跳过围栏内部，只在「围栏外的空行」上切片，保证每一片独立解析出的块
/// 序列拼起来，与整篇解析逐块一致。
fn safe_split_points(lines: &[&str]) -> Vec<usize> {
    let mut pts = Vec::new();
    let mut i = 0usize;
    // front matter 只出现在开头，且内部可以有空行：整段跳过。
    if lines.first().map(|l| l.trim()) == Some("---") {
        let mut j = 1;
        while j < lines.len() && lines[j].trim() != "---" {
            j += 1;
        }
        if j < lines.len() {
            i = j + 1;
        }
    }
    while i < lines.len() {
        let line = lines[i];
        let t = line.trim_end();
        // 围栏：用与块扫描器相同的判定，找到闭合行整体跳过。
        if let Some((_, fence, _)) = fence_open(t) {
            i += 1;
            while i < lines.len() && !fence_close(lines[i], fence, 3) {
                i += 1;
            }
            i += 1; // 闭合行（未闭合时 i 已越界，下面循环自然结束）
            continue;
        }
        if let Some(n) = code_group_open(t) {
            i += 1;
            while i < lines.len() && !is_fence_close(lines[i], n) {
                i += 1;
            }
            i += 1;
            continue;
        }
        if t.starts_with("$$") {
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with("$$") {
                i += 1;
            }
            i += 1;
            continue;
        }
        if quote_fence(t).is_some() {
            i += 1;
            while i < lines.len() && quote_level(lines[i]).is_some() {
                i += 1;
            }
            continue;
        }
        // 标题与表格之间允许隔空行：这条空行不能作为切片边界，否则
        // 左片只剩孤立的标题行会被当成段落，标题丢失。
        let caption_gap = i > 0 && table_caption_target(lines, i - 1).is_some_and(|(_, tj)| tj > i);
        if t.is_empty() && !caption_gap {
            pts.push(i);
        }
        i += 1;
    }
    pts
}

/// `parse_auto` 的零拷贝入口：调用方把已读到的整篇字符串交出来，
/// 大文档直接装进 Arc 供所有块共享，不再复制一遍全文。
pub fn parse_auto_owned(text: String) -> Vec<Block> {
    if text.len() < 4 * 1024 * 1024 {
        return parse(&text);
    }
    let shared = std::sync::Arc::new(SharedText::from_string(text));
    parse_parallel_inner(shared.as_str(), Some(&shared), None)
}

/// 从 mmap 文件建块：文本不复制，块源码共享同一段映射。
pub fn parse_mmap(shared: std::sync::Arc<SharedText>) -> Vec<Block> {
    let src = shared.as_str();
    if src.len() < 4 * 1024 * 1024 {
        return parse(src);
    }
    parse_parallel_inner(src, Some(&shared), None)
}

/// 与 [`parse_mmap`] 相同，但按进度回调（0.0..=1.0）汇报解析进展。
/// 大文件打开时的加载进度条用它在界面线程外平滑推进。
pub fn parse_mmap_with_progress(
    shared: std::sync::Arc<SharedText>,
    progress: &(dyn Fn(f32) + Send + Sync),
) -> Vec<Block> {
    let src = shared.as_str();
    if src.len() < 4 * 1024 * 1024 {
        progress(0.25);
        let blocks = parse(src);
        progress(1.0);
        return blocks;
    }
    parse_parallel_inner(src, Some(&shared), Some(progress))
}

/// 把大文档切成若干片并行解析，结果按原顺序拼接。
///
/// 切片只落在围栏外的空行上：前一片包含那条空行（解析成 `Block::Blank`），
/// 后一片从下一行开始。各片的 `source()` 用 `\n` 拼回去正好是原文，
/// 这是 Hybrid View 无损往返的前提，由 `parallel_parse_matches_serial` 守护。
pub fn parse_parallel(src: &str) -> Vec<Block> {
    parse_parallel_inner(src, None, None)
}

/// `parse_parallel` 的实现体，`shared` 非空时块源码走零拷贝共享模式。
/// `progress` 非空时把解析完成比例（0.0..=1.0）以单调递增的方式回调出去。
fn parse_parallel_inner(
    src: &str,
    shared: Option<&std::sync::Arc<SharedText>>,
    progress: Option<&(dyn Fn(f32) + Send + Sync)>,
) -> Vec<Block> {
    let report = |f: f32| {
        if let Some(cb) = progress {
            cb(f.clamp(0.0, 1.0));
        }
    };
    report(0.0);
    let lines: Vec<&str> = src.split('\n').collect();
    let threads = inline_threads();
    if threads < 2 || lines.len() < 4096 {
        report(0.12);
        let out = parse_with_inner(src, inline_threads(), true, shared);
        report(1.0);
        return out;
    }
    let pts = safe_split_points(&lines);
    report(0.08);
    if pts.is_empty() {
        report(0.12);
        let out = parse_with_inner(src, threads, true, shared);
        report(1.0);
        return out;
    }
    // 尽量均分：第 k 个切片点取 pts[k * len / threads]。
    let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(threads);
    let mut start = 0usize;
    for k in 1..threads {
        let p = pts[k * pts.len() / threads];
        if p + 1 > start {
            ranges.push((start, p + 1));
            start = p + 1;
        }
    }
    ranges.push((start, lines.len()));
    if ranges.len() < 2 {
        report(0.12);
        let out = parse_with_inner(src, threads, true, shared);
        report(1.0);
        return out;
    }

    let ranges_ref = &ranges;
    let lines_ref = &lines;
    let chunk_count = ranges.len();
    let mut chunks: Vec<Vec<Block>> = vec![Vec::new(); chunk_count];
    let completed = std::sync::atomic::AtomicUsize::new(0);
    let completed_ref = &completed;
    std::thread::scope(|s| {
        for (idx, dst) in chunks.iter_mut().enumerate() {
            s.spawn(move || {
                // front matter 只在整篇开头认一次，后续切片按普通行处理。
                let (s0, e0) = ranges_ref[idx];
                *dst = parse_with_lines(&lines_ref[s0..e0], 1, idx == 0, shared);
                let done = completed_ref.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                if let Some(cb) = progress {
                    cb((0.08 + 0.90 * (done as f32 / chunk_count as f32)).clamp(0.0, 1.0));
                }
            });
        }
    });
    let total: usize = chunks.iter().map(|c| c.len()).sum();
    let mut out = Vec::with_capacity(total);
    for c in chunks {
        out.extend(c);
    }
    report(1.0);
    out
}

/// 从原文的一段行区间生成块源码：快开模式零拷贝（只存 Arc + 字节区间），
/// 普通模式才调用 `owned` 生成独占 String。
fn block_source(
    lines: &[&str],
    a: usize,
    b: usize,
    shared: Option<&std::sync::Arc<SharedText>>,
    owned: impl FnOnce() -> String,
) -> SourceText {
    match shared {
        Some(arc) if a < b && b <= lines.len() => {
            let base = arc.as_str().as_ptr() as usize;
            let start = lines[a].as_ptr() as usize - base;
            let end = lines[b - 1].as_ptr() as usize - base + lines[b - 1].len();
            SourceText::Shared {
                text: arc.clone(),
                start,
                end,
            }
        }
        _ => SourceText::Owned(owned()),
    }
}

/// `parse` 的实现，但行内阶段固定用 `threads` 个分片。
/// 暴露给测试：并行与串行的结果必须逐块相同，这是「并行不改语义」的证明。
/// 解析文档中的一段片段：与 `parse` 相同，但可指定是否把开头的 `---` 当作
/// Front Matter（`i0 > 0` 的局部片段必须关掉，否则一段 `---` 分隔线会被误认成
/// Front Matter）。供源码模式按块区间做增量替换，避免全文重解析。
pub fn parse_fragment(src: &str, allow_front_matter: bool) -> Vec<Block> {
    let lines: Vec<&str> = src.split('\n').collect();
    parse_with_lines(&lines, inline_threads(), allow_front_matter, None)
}

pub(crate) fn parse_with(src: &str, threads: usize) -> Vec<Block> {
    parse_with_inner(src, threads, true, None)
}

/// `parse_with` 的实现体，多一个「本片是否允许认 front matter」的开关。
fn parse_with_inner(
    src: &str,
    threads: usize,
    allow_front_matter: bool,
    shared: Option<&std::sync::Arc<SharedText>>,
) -> Vec<Block> {
    let lines: Vec<&str> = src.split('\n').collect();
    parse_with_lines(&lines, threads, allow_front_matter, shared)
}

/// 与 `parse_with_inner` 等价，但复用调用方已经拆好的行表。
fn parse_with_lines(
    lines: &[&str],
    threads: usize,
    allow_front_matter: bool,
    shared: Option<&std::sync::Arc<SharedText>>,
) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::with_capacity(lines.len() * 7 / 10);
    let mut jobs = InlineJobs::new(shared.is_some());
    let mut i = 0usize;

    // YAML Front Matter（仅文档开头）
    if allow_front_matter && lines.first().map(|l| l.trim()) == Some("---") {
        let mut j = i + 1;
        while j < lines.len() && lines[j].trim() != "---" {
            j += 1;
        }
        if j < lines.len() {
            let yaml = lines[i + 1..j].join("\n");
            let source = block_source(&lines, i, j + 1, shared, || lines[i..=j].join("\n"));
            out.push(Block::FrontMatter { yaml, source });
            i = j + 1;
        }
    }

    while i < lines.len() {
        let line = lines[i];
        let t = line.trim_end();

        if t.is_empty() {
            out.push(Block::Blank {
                source: String::new().into(),
            });
            i += 1;
            continue;
        }
        if is_rule(t) {
            out.push(Block::Rule {
                source: block_source(&lines, i, i + 1, shared, || line.to_string()),
            });
            i += 1;
            continue;
        }

        // 带图注 / 对齐的图片容器 `<figure>…</figure>`：和 div 一样复用 Block::Div 承载，
        // 由 tag（<figure …>）区分。必须排在 div 与段落之前，否则整段 HTML 会被当普通文字。
        if let Some((tag, _body, end)) = figure_block(lines, i) {
            out.push(Block::Div {
                tag,
                content: Vec::new(),
                source: block_source(lines, i, end, shared, || lines[i..end].join("\n")),
            });
            i = end;
            continue;
        }

        // 内嵌 HTML 块：<div style="background:#eee; padding:10px">提示框</div>（见 div_block）。
        // 必须排在段落合并之前：段落会把整段标签当成一行普通文字吞掉。
        // 非 `<div` 开头的行在 `open_tag_at` 第一字节就返回，不会多扫。
        if let Some((tag, body, end)) = div_block(lines, i) {
            let job = if shared.is_none() {
                jobs.owned(body)
            } else {
                0
            };
            out.push(Block::Div {
                tag,
                content: Vec::new(),
                source: block_source(lines, i, end, shared, || lines[i..end].join("\n")),
            });
            jobs.single(out.len() - 1, job);
            i = end;
            continue;
        }

        // 提示框：`> [!NOTE]` / `> [!TIP]` 等标记起的连续引用行收成一个块。必须排在
        // 普通引用之前，否则标记行和正文会被拆成两个 Quote，各自画成一条引用。
        if let Some((tag, body, end)) = callout_block(lines, i) {
            let job = if shared.is_none() {
                jobs.owned(body)
            } else {
                0
            };
            out.push(Block::Div {
                tag,
                content: Vec::new(),
                source: block_source(lines, i, end, shared, || lines[i..end].join("\n")),
            });
            jobs.single(out.len() - 1, job);
            i = end;
            continue;
        }

        // 引用里的列表项：`> - 项` / `> 1. 项` / `> - [ ] 任务`。
        // 必须排在普通引用行之前，否则会被当成一行带字面 `-` 的引用文字。
        if let Some((qlevel, body)) = quote_level_code(line)
            && list_marker(body).is_some()
        {
            let start = i;
            let mut items = Vec::new();
            let mut tasks = Vec::new();
            while i < lines.len() {
                let Some((lv, body)) = quote_level_code(lines[i]) else {
                    break;
                };
                if lv != qlevel {
                    break;
                }
                let Some((indent, marker, checked, content)) = list_marker(body) else {
                    break;
                };
                tasks.push(jobs.borrow(content));
                items.push(ListItem {
                    indent,
                    marker,
                    checked,
                    content: Vec::new(),
                    line: lines[i].to_string(),
                    quote: qlevel,
                });
                i += 1;
            }
            let source = block_source(&lines, start, i, shared, || lines[start..i].join("\n"));
            out.push(Block::List { items, source });
            jobs.list(out.len() - 1, tasks);
            continue;
        }

        // 引用里的代码组：`> ````code-group` … `> `````。
        // 同样必须排在 quote_fence 之前：普通引用围栏会把四反引号当成
        // 语言名 ``code-group`` 的代码块，整组被拆散。
        if let Some((qlevel, body)) = quote_level(line)
            && let Some(n) = code_group_open(body)
        {
            let p = ">".repeat(qlevel);
            let mut raw_lines: Vec<String> = Vec::new();
            let mut parts = vec![line.to_string()];
            let mut j = i + 1;
            let mut closed = false;
            while j < lines.len() {
                let Some((lv, text)) = quote_level_code(lines[j]) else {
                    break;
                };
                if lv != qlevel {
                    break;
                }
                parts.push(lines[j].to_string());
                if is_fence_close(text, n) {
                    closed = true;
                    j += 1;
                    break;
                }
                raw_lines.push(text.to_string());
                j += 1;
            }
            if !closed {
                parts.push(format!("{p} {}", "`".repeat(n)));
            }
            let mut items = parse_code_group_items(&raw_lines);
            if items.is_empty() {
                items.push(CodeGroupItem {
                    lang: String::new(),
                    code: raw_lines.join("\n"),
                });
            }
            let source = if closed {
                block_source(&lines, i, j, shared, || parts.join("\n"))
            } else {
                SourceText::Owned(parts.join("\n"))
            };
            out.push(Block::CodeGroup {
                items,
                source,
                quote: qlevel,
            });
            i = j;
            continue;
        }

        // 引用里的围栏代码块：`> ```lang` … `> ````
        // 必须排在普通围栏和引用段落之前，否则会被当成一行带反引号的引用文字。
        if let Some((qlevel, body)) = quote_fence(t) {
            let fence3 = &body[..3];
            let info = body[3..].trim().to_string();
            let p = ">".repeat(qlevel);
            let mut raw: Vec<String> = Vec::new();
            let mut parts = vec![line.to_string()];
            let mut j = i + 1;
            let mut closed = false;
            while j < lines.len() {
                let Some((lv, text)) = quote_level(lines[j]) else {
                    break;
                };
                if lv != qlevel {
                    break;
                }
                if text.trim_start().starts_with(fence3) {
                    parts.push(lines[j].to_string());
                    j += 1;
                    closed = true;
                    break;
                }
                raw.push(text.to_string());
                parts.push(lines[j].to_string());
                j += 1;
            }
            if !closed {
                // 未闭合时按引用结束处收尾：补一行闭合围栏，写回仍是合法代码块。
                parts.push(format!("{p} {fence3}"));
            }
            let source = if closed {
                block_source(&lines, i, j, shared, || parts.join("\n"))
            } else {
                SourceText::Owned(parts.join("\n"))
            };
            out.push(Block::Code {
                lang: info,
                code: raw.join("\n"),
                source,
                quote: qlevel,
            });
            i = j;
            continue;
        }

        // 代码组：````code-group 外层围栏，内部是多个 ```lang 代码块。
        // 必须排在普通围栏之前：普通围栏会把 4 个反引号当成「以 3 个反引号开头」。
        if let Some(n) = code_group_open(t) {
            let fence = "`".repeat(n);
            let mut body: Vec<String> = Vec::new();
            let mut j = i + 1;
            let mut closed = false;
            while j < lines.len() {
                if is_fence_close(lines[j], n) {
                    closed = true;
                    j += 1;
                    break;
                }
                body.push(lines[j].to_string());
                j += 1;
            }
            let mut parts = vec![line.to_string()];
            parts.extend(body.iter().cloned());
            if closed {
                parts.push(lines[j - 1].to_string());
            } else {
                // 未闭合：补一行闭合围栏，写回仍是合法代码组。
                parts.push(fence);
            }
            let mut items = parse_code_group_items(&body);
            if items.is_empty() {
                items.push(CodeGroupItem {
                    lang: String::new(),
                    code: body.join("\n"),
                });
            }
            let source = if closed {
                block_source(&lines, i, j, shared, || parts.join("\n"))
            } else {
                SourceText::Owned(parts.join("\n"))
            };
            out.push(Block::CodeGroup {
                items,
                source,
                quote: 0,
            });
            i = j;
            continue;
        }

        // 围栏代码块 / 图表 / 数学块（允许 0–3 空格前导缩进）
        if let Some((indent, fence3, info_raw)) = fence_open(t) {
            let info = info_raw.trim().to_string();
            let mut j = i + 1;
            let mut body: Vec<String> = Vec::new();
            while j < lines.len() && !fence_close(lines[j], fence3, 3) {
                body.push(lines[j].to_string());
                j += 1;
            }
            let closing = lines
                .get(j)
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("{}{}", " ".repeat(indent), fence3));
            let mut parts = vec![line.to_string()];
            parts.extend(body.iter().cloned());
            parts.push(closing);
            let source = if j < lines.len() {
                block_source(&lines, i, j + 1, shared, || parts.join("\n"))
            } else {
                SourceText::Owned(parts.join("\n"))
            };
            let code = body.join("\n");
            let lang = info.to_lowercase();
            let block = if lang.starts_with("mermaid") {
                Block::Diagram {
                    kind: DiagramKind::Mermaid,
                    code,
                    source,
                }
            } else if lang == "flow" || lang == "flowchart" {
                Block::Diagram {
                    kind: DiagramKind::Flow,
                    code,
                    source,
                }
            } else if lang == "sequence" || lang == "seq" {
                Block::Diagram {
                    kind: DiagramKind::Sequence,
                    code,
                    source,
                }
            } else if lang == "gantt" {
                Block::Diagram {
                    kind: DiagramKind::Gantt,
                    code,
                    source,
                }
            } else if lang == "mindmap" {
                Block::Diagram {
                    kind: DiagramKind::MindMap,
                    code,
                    source,
                }
            } else if lang == "gitgraph" {
                Block::Diagram {
                    kind: DiagramKind::GitGraph,
                    code,
                    source,
                }
            } else if lang == "livetable" || lang == "live-table" {
                // 旧版 JSON 围栏仍按活表块接管，渲染层会兼容读取并在下次编辑时
                // 升级为「GFM 表格 + ^ live-table」的可读源码形态。
                Block::LiveTable {
                    head: Vec::new(),
                    rows: Vec::new(),
                    align: Vec::new(),
                    meta: String::new(),
                    source,
                }
            } else if lang == "architecture" || lang == "arch" {
                Block::Diagram {
                    kind: DiagramKind::Architecture,
                    code,
                    source,
                }
            } else {
                Block::Code {
                    lang: info,
                    code,
                    source,
                    quote: 0,
                }
            };
            out.push(block);
            i = if j < lines.len() { j + 1 } else { j };
            continue;
        }
        if t.starts_with("$$") || t.starts_with("\\[") {
            if let Some(block) = markd_core_math::parse_display_math_block(&lines, i) {
                let end_line = block.end;
                let tex = block.tex.clone();
                let owned = block.source;
                let source = block_source(&lines, i, end_line, shared, || owned);
                out.push(Block::Math { tex, source });
                i = end_line;
                continue;
            }
        }
        if t.eq_ignore_ascii_case("[toc]") {
            out.push(Block::Toc {
                source: block_source(&lines, i, i + 1, shared, || line.to_string()),
            });
            i += 1;
            continue;
        }
        if let Some((level, rest)) = heading(t) {
            let job = jobs.borrow(rest);
            out.push(Block::Heading {
                level,
                content: Vec::new(),
                source: block_source(&lines, i, i + 1, shared, || line.to_string()),
            });
            jobs.single(out.len() - 1, job);
            i += 1;
            continue;
        }
        if t.starts_with('>') {
            let raw = t.trim_start_matches('>');
            let level = t.len() - t.trim_start_matches('>').len();
            let body = raw.trim_start_matches(' ');
            let job = jobs.borrow(body);
            out.push(Block::Quote {
                level,
                content: Vec::new(),
                source: block_source(&lines, i, i + 1, shared, || line.to_string()),
            });
            jobs.single(out.len() - 1, job);
            i += 1;
            continue;
        }
        // Pandoc table_captions：表格上方紧跟（允许隔空行）的 `: 标题` / `Table: 标题`
        // 行作为这张表格的标题，和表格合为一个块，源码原样保留用于无损往返。
        let mut caption: Option<String> = None;
        let mut table_at = i;
        if let Some((cap, tj)) = table_caption_target(&lines, i) {
            caption = Some(cap);
            table_at = tj;
        }
        if is_table_start(&lines, table_at) {
            let head_cells = split_cells(lines[table_at]);
            let align = parse_align(lines[table_at + 1]);
            let mut row_cells: Vec<Vec<String>> = Vec::new();
            let mut j = table_at + 2;
            while j < lines.len() && !lines[j].trim().is_empty() && lines[j].contains('|') {
                row_cells.push(split_cells(lines[j]));
                j += 1;
            }
            // 标准 GFM 表格后若紧贴 `^ live-table ...`（中间无空行），整块升级为活表。
            let live_meta = if lines.get(j).is_some_and(|l| is_live_table_meta_line(l)) {
                let m = lines[j].trim().to_string();
                j += 1;
                Some(m)
            } else {
                None
            };
            let source: SourceText = block_source(&lines, i, j, shared, || lines[i..j].join("\n"));
            let head: Vec<usize> = head_cells.into_iter().map(|c| jobs.owned(c)).collect();
            let rows: Vec<Vec<usize>> = row_cells
                .into_iter()
                .map(|r| r.into_iter().map(|c| jobs.owned(c)).collect())
                .collect();
            let block_idx = out.len();
            if let Some(meta) = live_meta {
                out.push(Block::LiveTable {
                    head: Vec::new(),
                    rows: Vec::new(),
                    align,
                    meta,
                    source,
                });
            } else {
                out.push(Block::Table {
                    caption: caption.unwrap_or_default(),
                    head: Vec::new(),
                    rows: Vec::new(),
                    align,
                    source,
                });
            }
            jobs.table(block_idx, head, rows);
            i = j;
            continue;
        }
        if list_marker(line).is_some() {
            let start = i;
            let mut items = Vec::new();
            let mut tasks = Vec::new();
            while i < lines.len() {
                if quote_level_code(lines[i]).is_some() {
                    break;
                }
                let Some((indent, marker, checked, body)) = list_marker(lines[i]) else {
                    break;
                };
                tasks.push(jobs.borrow(body));
                items.push(ListItem {
                    indent,
                    marker,
                    checked,
                    content: Vec::new(),
                    line: lines[i].to_string(),
                    quote: 0,
                });
                i += 1;
            }
            let source = block_source(&lines, start, i, shared, || lines[start..i].join("\n"));
            out.push(Block::List { items, source });
            jobs.list(out.len() - 1, tasks);
            continue;
        }
        if let Some((id, body)) = footnote_def(t) {
            let job = jobs.borrow(body);
            out.push(Block::Footnote {
                id: id.to_string(),
                content: Vec::new(),
                source: block_source(&lines, i, i + 1, shared, || line.to_string()),
            });
            jobs.single(out.len() - 1, job);
            i += 1;
            continue;
        }

        // 普通段落：合并连续的非特殊行
        let start = i;
        while i < lines.len() {
            let l = lines[i];
            let tt = l.trim_end();
            if tt.is_empty()
                || is_rule(tt)
                || fence_open(tt).is_some()
                || tt.starts_with("$$")
                || heading(tt).is_some()
                || tt.starts_with('>')
                || list_marker(l).is_some()
                || is_table_start(&lines, i)
                || table_caption_target(&lines, i).is_some()
                || tt.eq_ignore_ascii_case("[toc]")
                || footnote_def(tt).is_some()
            {
                break;
            }
            i += 1;
        }
        // 只有一行时源码就是那一行本身，任务直接借用原始文本，不再拷一份。
        // 共享模式连这份拼接都不做，整块源码直接指向原文区间。
        let job = if i == start + 1 {
            jobs.borrow(lines[start])
        } else if shared.is_none() {
            jobs.owned(lines[start..i].join("\n"))
        } else {
            0
        };
        out.push(Block::Paragraph {
            content: Vec::new(),
            source: block_source(&lines, start, i, shared, || lines[start..i].join("\n")),
        });
        jobs.single(out.len() - 1, job);
    }

    if out.is_empty() {
        out.push(Block::Blank {
            source: SourceText::Owned(String::new()),
        });
    }
    jobs.fill(&mut out, threads);
    out
}

#[cfg(test)]
mod tests;
