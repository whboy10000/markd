//! 行内 `LayoutJob` 构建：样式 span、选区高亮与公式美化。

use super::*;

/// 渲染态书签槽位用的透明占位字符（私用区，宽 24px）。
/// 选单个字符是为了让整个槽位在折行时保持一个不可拆分的单元。
pub const BOOKMARK_SLOT_CHAR: char = '\u{E3F1}';
/// 书签槽位在行内占的宽度（px）：18px 标记 + 左右各 3px 呼吸位。
pub const BOOKMARK_SLOT_WIDTH: f32 = 24.0;
/// 0.1px 透明占位字在有真实字体时的推进量（约 0.05px，按 0 处理）。
/// 注意：没有可用字体时 epaint 会把缺失字形的推进量取整到 2px，若据此写死 2.0，
/// 在真实字体下负字距会过度补偿约 2px/字，整段 30 字符的标签槽位会被压成负宽。
/// 工作区已统一开启 `egui/default_fonts`，测试与应用使用同一套字形度量。
const BOOKMARK_TINY_ADVANCE: f32 = 0.0;
/// 段首书签前垫一个透明零宽字，让书签占位段不是整段第一个字形——
/// epaint 不会给段落首字形加 `extra_letter_spacing`，否则段首书签只剩 2px 宽。
const BOOKMARK_SLOT_PAD_CHAR: char = '\u{200B}';

/// 渲染态书签槽位格式：0.1px 透明字 + 字距，占位段总宽 = 24px。
/// 字号极小所以不会撑高行距（与公式占位同一口径）。
pub fn bookmark_slot_placeholder_format() -> TextFormat {
    TextFormat {
        font_id: FontId::new(0.1, FontFamily::Proportional),
        color: Color32::TRANSPARENT,
        extra_letter_spacing: (BOOKMARK_SLOT_WIDTH - BOOKMARK_TINY_ADVANCE).max(0.0),
        ..Default::default()
    }
}

fn bookmark_slot_pad_format() -> TextFormat {
    TextFormat {
        font_id: FontId::new(0.1, FontFamily::Proportional),
        color: Color32::TRANSPARENT,
        ..Default::default()
    }
}

/// 编辑态书签标签的格式：**保留原始标签字符**（TextEdit 的光标下标必须和
/// 缓冲区一一对应），用 0.1px 透明字 + 负/正字距把整段标签压成 24px；
/// `glyph_flags` / `plain_char_index` 按字号 ≤ 0.5 认它为隐藏标记。
pub fn bookmark_slot_tag_format(tag: &str) -> TextFormat {
    let n = tag.chars().count().max(1) as f32;
    let mut f = TextFormat {
        font_id: FontId::new(0.1, FontFamily::Proportional),
        color: Color32::TRANSPARENT,
        ..Default::default()
    };
    // 每个 0.1px 透明字的推进量接近 0（有字体时约 0.05px），
    // 用字距把整段标签撑到 24px：n·(tiny_advance + spacing) = BOOKMARK_SLOT_WIDTH。
    f.extra_letter_spacing = BOOKMARK_SLOT_WIDTH / n - BOOKMARK_TINY_ADVANCE;
    f
}

/// 编辑态扫描：`chars[i..]` 以书签 `<a id="markd-bookmark-…"></a>` 开头时
/// 返回整段标签的字符数（含开闭标签）。
fn bookmark_anchor_len(chars: &[char], i: usize) -> Option<usize> {
    if chars.get(i) != Some(&'<') || i + 3 >= chars.len() {
        return None;
    }
    // 标签最多也就几十个字符（id 是递增数字），截一段足够判断。
    let max = (chars.len() - i).min(128);
    let window: String = chars[i..i + max].iter().collect();
    if !window.starts_with("<a") {
        return None;
    }
    let gt = window.find('>')?;
    let open = &window[..=gt];
    if !crate::anchor::explicit_ids(open)
        .iter()
        .any(|id| crate::anchor::is_bookmark_id(id))
    {
        return None;
    }
    let close = window[gt + 1..].find("</a>")?;
    let end_byte = gt + 1 + close + "</a>".len();
    Some(window[..end_byte].chars().count())
}

#[allow(clippy::too_many_arguments)]
pub fn append_inline(
    job: &mut LayoutJob,
    inl: &Inline,
    theme: &Theme,
    size: f32,
    color: Color32,
    bold: bool,
    italic: bool,
    strike: bool,
    // 下划线颜色：`None` 无下划线；`Some(c)` 用颜色 `c` 画下划线而文字颜色不变。
    underline: Option<Color32>,
    highlight: bool,
    linked: bool,
    mut math: Option<&mut MathBuild<'_>>,
) {
    match inl {
        Inline::Text(t) => {
            let mut f = if bold {
                theme.bold_fmt(size, color)
            } else {
                theme.fmt(size)
            };
            // 高亮底色由用户自定义，亮底沿用正文色、暗底切近白；
            // 这里优先于链接色，否则高亮里的链接会在深底色上变成深蓝。
            f.color = if highlight {
                theme.highlight_fg()
            } else if linked {
                theme.link
            } else {
                color
            };
            f.italics = italic;
            if strike {
                f.strikethrough = Stroke::new(1.0, f.color);
            }
            if let Some(uc) = underline {
                f.underline = Stroke::new(1.0, uc);
            }
            if highlight {
                f.background = theme.highlight_bg();
            }
            if linked {
                f.underline = Stroke::new(1.0, theme.link);
            }
            job.append(t, 0.0, f);
        }
        Inline::Strong(v) => {
            // 继承当前正文色，用 markd-bold 真粗体字族——与编辑态 inline_job 一致。
            // 之前换成 bold_color() 强调色 + wght 伪粗，导致鼠标离开加粗文字
            // （从编辑态切到渲染态）时突然变色、且变细。
            for x in v {
                append_inline(
                    job,
                    x,
                    theme,
                    size,
                    color,
                    true,
                    italic,
                    strike,
                    underline,
                    highlight,
                    linked,
                    math.as_deref_mut(),
                );
            }
        }
        Inline::Underline {
            color: ucolor,
            content,
        } => {
            // 带颜色的下划线只改线的颜色、不改字色；无颜色（普通 `<u>`）跟随正文色。
            let uc = ucolor
                .as_deref()
                .and_then(crate::ast::parse_hex_rgb)
                .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                .unwrap_or(color);
            for x in content {
                append_inline(
                    job,
                    x,
                    theme,
                    size,
                    color,
                    bold,
                    italic,
                    strike,
                    Some(uc),
                    highlight,
                    linked,
                    math.as_deref_mut(),
                );
            }
        }
        Inline::Emph(v) => {
            for x in v {
                append_inline(
                    job,
                    x,
                    theme,
                    size,
                    color,
                    bold,
                    true,
                    strike,
                    underline,
                    highlight,
                    linked,
                    math.as_deref_mut(),
                );
            }
        }
        Inline::Strike(v) => {
            for x in v {
                append_inline(
                    job,
                    x,
                    theme,
                    size,
                    color,
                    bold,
                    italic,
                    true,
                    underline,
                    highlight,
                    linked,
                    math.as_deref_mut(),
                );
            }
        }
        Inline::Highlight(v) => {
            // 传下去的文字色按高亮底色自适应，深底色也能看清。
            let fg = theme.highlight_fg();
            for x in v {
                append_inline(
                    job,
                    x,
                    theme,
                    size,
                    fg,
                    bold,
                    italic,
                    strike,
                    underline,
                    true,
                    linked,
                    math.as_deref_mut(),
                );
            }
        }
        Inline::Sup(v) | Inline::Sub(v) => {
            // 上下标：缩到正文的 72%，上标贴行顶、下标贴行底，借助 epaint 的
            // TextFormat.valign 获得真正的基线抬升 / 下沉。
            let start = job.sections.len();
            for x in v {
                append_inline(
                    job,
                    x,
                    theme,
                    size * 0.72,
                    color,
                    bold,
                    italic,
                    strike,
                    underline,
                    highlight,
                    linked,
                    math.as_deref_mut(),
                );
            }
            let valign = if matches!(inl, Inline::Sup(_)) {
                egui::Align::TOP
            } else {
                egui::Align::BOTTOM
            };
            let end = start.min(job.sections.len());
            for sec in &mut job.sections[start..end] {
                sec.format.valign = valign;
            }
        }
        Inline::Code(t) => {
            // 行内代码样式对齐方案 B / C：字号缩到 0.88，圆角代码片由
            // inline_code_bg_shapes 单独绘制（TextFormat 的背景画不了圆角）。
            job.append(t, 0.0, inline_code_format(theme, size));
        }
        Inline::CodeChip { text, style } => {
            // 轻弹窗插入的带样式芯片：颜色/字重按预设或自定义样式解析，
            // 圆角底、渐变、边框、阴影同样由 inline_code_bg_shapes_styled 绘制。
            job.append(text, 0.0, chip_text_format(theme, size, style));
        }
        Inline::Link { label, url } => {
            if url.starts_with("markd-blockref://") {
                // 块引用 `[[文档#目标]]`：强调色文字，圆角芯片底由
                // `block_ref_bg_shapes_from_inlines` 在文字下层叠画（TextFormat
                // 的背景只能画直角矩形，视觉上像普通高亮，和主题不搭）。
                // 不加链接下划线，具体点击跳转 / 悬浮预览在 widget 里处理。
                let start = job.sections.len();
                for x in label {
                    append_inline(
                        job,
                        x,
                        theme,
                        size,
                        theme.accent,
                        bold,
                        italic,
                        strike,
                        underline,
                        highlight,
                        false,
                        math.as_deref_mut(),
                    );
                }
                let sec_start = start.min(job.sections.len());
                let ink = crate::render::block_ref_ink(theme);
                for sec in &mut job.sections[sec_start..] {
                    sec.format.color = ink;
                    sec.format.background = Color32::TRANSPARENT;
                    sec.format.underline = Stroke::NONE;
                }
            } else {
                for x in label {
                    append_inline(
                        job,
                        x,
                        theme,
                        size,
                        color,
                        bold,
                        italic,
                        strike,
                        underline,
                        highlight,
                        true,
                        math.as_deref_mut(),
                    );
                }
            }
        }
        Inline::Image { alt, url, .. } => {
            let txt = if alt.is_empty() { url } else { alt };
            let mut f = theme.fmt(size * 0.88);
            f.color = theme.dim;
            job.append(&format!("[图片: {}]", txt), 0.0, f);
        }
        Inline::Math(t) => {
            if let Some(m) = math.as_mut() {
                m.push(t, job, theme, size);
            } else {
                let mut f = theme.mono_fmt();
                f.color = theme.heading;
                job.append(&math_pretty(t), 0.0, f);
            }
        }
        Inline::Wiki(raw) => {
            // 井号标签：显示 `#` + 内容（颜色后缀藏起来），圆角底色由
            // `tag_bg_shapes` 按 section 标记叠画在文字下层。
            let (content, spec) = crate::ast::wiki_parts(raw);
            let hf = tag_hash_format(theme, size, color, spec);
            job.append("#", 0.0, hf);
            let f = tag_text_format(theme, size, color, spec);
            job.append(content, 0.0, f);
        }
        Inline::Footnote(id) => {
            let mut f = theme.fmt(size * 0.75);
            f.color = theme.accent;
            job.append(&format!("[{}]", id), 0.0, f);
        }
        Inline::Span { tag, content } => {
            // 内嵌 HTML：`<span style="color:red; background:#fde68a; font-size:18px">`
            // 就地换颜色、背景与字号，认不出的属性沿用外层样式（读取是纯函数，
            // 定值测过）。标签本身不占字符位，与 `collect_link_ranges` 的计数口径一致。
            let st = crate::html_style::style_of(tag, size);
            let size = st.font_size_px.unwrap_or(size);
            let color = st
                .color
                .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                .unwrap_or(color);
            let bg = st.background.map(|[r, g, b]| Color32::from_rgb(r, g, b));
            let sec_start = job.sections.len();
            for x in content {
                append_inline(
                    job,
                    x,
                    theme,
                    size,
                    color,
                    bold,
                    italic,
                    strike,
                    underline,
                    highlight,
                    linked,
                    math.as_deref_mut(),
                );
            }
            if let Some(bg) = bg {
                let lum = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
                let fg = if lum < 140.0 {
                    Color32::from_rgb(0xf8, 0xfa, 0xfc)
                } else {
                    Color32::from_rgb(0x1f, 0x29, 0x37)
                };
                let start = sec_start.min(job.sections.len());
                for sec in &mut job.sections[start..] {
                    sec.format.background = bg;
                    sec.format.color = fg;
                }
            }
        }
        // 显式锚点只是跳转落点：导出时原样写回源码，渲染态不占字符位。
        // 书签例外：留一个 24px 透明槽位，后面由 draw_bookmark_markers 叠画主题强调色标记。
        Inline::Anchor(tag) => {
            if crate::anchor::explicit_ids(tag)
                .iter()
                .any(|id| crate::anchor::is_bookmark_id(id))
            {
                if job.text.is_empty() || job.text.ends_with('\n') {
                    job.append(
                        &BOOKMARK_SLOT_PAD_CHAR.to_string(),
                        0.0,
                        bookmark_slot_pad_format(),
                    );
                }
                job.append(
                    &BOOKMARK_SLOT_CHAR.to_string(),
                    0.0,
                    bookmark_slot_placeholder_format(),
                );
            }
        }
        Inline::Break => job.append("\n", 0.0, theme.fmt(size)),
    }
}

pub fn build_layout(
    inlines: &[Inline],
    theme: &Theme,
    size: f32,
    color: Color32,
    bold: bool,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    // 长 URL / 无空格的中文也要按宽度折断，避免溢出窗口被裁掉。
    job.wrap.break_anywhere = true;
    for i in inlines {
        append_inline(
            &mut job, i, theme, size, color, bold, false, false, None, false, false, None,
        );
    }
    if inlines.is_empty() {
        job.append(" ", 0.0, theme.fmt(size));
    }
    reserve_inline_code_padding(&mut job);
    job
}

/// 与 [`build_layout`] 相同，但行内公式会以 RaTeX 图片占位并记录位置。
pub fn build_layout_with_math(
    inlines: &[Inline],
    theme: &Theme,
    size: f32,
    color: Color32,
    bold: bool,
    math: &mut MathBuild<'_>,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.break_anywhere = true;
    for i in inlines {
        append_inline(
            &mut job,
            i,
            theme,
            size,
            color,
            bold,
            false,
            false,
            None,
            false,
            false,
            Some(&mut *math),
        );
    }
    if inlines.is_empty() {
        job.append(" ", 0.0, theme.fmt(size));
    }
    reserve_inline_code_padding(&mut job);
    job
}

/// `<span ...>` 开标签在 `i` 处的字符长度（大小写不敏感；最多向后找 160 个字符的 `>`）。
pub(super) fn span_open_tag_at(chars: &[char], i: usize) -> Option<usize> {
    if chars.get(i) != Some(&'<') || i + 5 >= chars.len() {
        return None;
    }
    let name = ['s', 'p', 'a', 'n'];
    for (k, want) in name.iter().enumerate() {
        if chars[i + 1 + k].to_ascii_lowercase() != *want {
            return None;
        }
    }
    let after = chars[i + 5];
    if !(after == '>' || after == '/' || after.is_whitespace()) {
        return None;
    }
    let limit = (i + 160).min(chars.len());
    let gt = (i + 5..limit).find(|&k| chars[k] == '>')?;
    Some(gt + 1 - i)
}

/// `</span>` 闭标签在 `i` 处的字符长度（大小写不敏感）。
pub(super) fn span_close_tag_at(chars: &[char], i: usize) -> Option<usize> {
    let want = ['<', '/', 's', 'p', 'a', 'n', '>'];
    if i + want.len() > chars.len() {
        return None;
    }
    let ok = chars[i..i + want.len()]
        .iter()
        .zip(want.iter())
        .all(|(a, b)| a.to_ascii_lowercase() == *b);
    ok.then_some(want.len())
}

/// 成对的 `<span ...>…</span>` 在缓冲区里的位置。
#[derive(Clone, Copy)]
struct HtmlSpanPair {
    open: usize,
    open_len: usize,
    close: usize,
    close_len: usize,
}

/// 顺序配对一对同名标签（如 `<sup>` / `</sup>`），返回 (开标签位置, 闭标签位置)。
fn pair_tags(chars: &[char], open: &str, close: &str) -> Vec<(usize, usize)> {
    let open: Vec<char> = open.chars().collect();
    let close: Vec<char> = close.chars().collect();
    let mut stack: Vec<usize> = Vec::new();
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut j = 0usize;
    while j < chars.len() {
        if chars[j] != '<' {
            j += 1;
            continue;
        }
        if j + open.len() <= chars.len() && chars[j..j + open.len()] == open[..] {
            stack.push(j);
            j += open.len();
            continue;
        }
        if j + close.len() <= chars.len() && chars[j..j + close.len()] == close[..] {
            if let Some(a) = stack.pop() {
                out.push((a, j));
            }
            j += close.len();
            continue;
        }
        j += 1;
    }
    out.sort_by_key(|p| p.0);
    out
}

/// 编辑态的行内排版：**缓冲区仍然是原始 Markdown**（保证光标/字节偏移正确），
/// 但把 `**`、`*`、`~~`、`` ` ``、`[label](url)` 这些标记用 0.1px 透明字渲染，
/// 于是看起来就是渲染后的富文本，而不是源码。
/// 编辑态识别 `<u>` / `<u style="text-decoration-color:#ef4444">` 开标签：
/// 返回 `(标签字符数, 颜色)`；颜色是 `#rrggbb` 解析出的 RGB。不是下划线开标签返回 None。
fn underline_tag_at(chars: &[char], i: usize) -> Option<(usize, Option<[u8; 3]>)> {
    if chars.get(i) != Some(&'<') || !matches!(chars.get(i + 1), Some('u') | Some('U')) {
        return None;
    }
    let limit = (i + 96).min(chars.len());
    let gt = (i + 2..limit).find(|&k| chars[k] == '>')?;
    let tag: String = chars[i..=gt].iter().collect();
    let color = crate::ast::underline_open_tag(&tag)?;
    let rgb = color.as_deref().and_then(crate::ast::parse_hex_rgb);
    Some((gt + 1 - i, rgb))
}

pub fn inline_job(
    text: &str,
    theme: &Theme,
    size: f32,
    color: Color32,
    wrap_width: f32,
    cursor: Option<usize>,
    sel: Option<(usize, usize)>,
) -> LayoutJob {
    inline_job_impl(
        text,
        theme,
        size,
        color,
        wrap_width,
        cursor,
        sel,
        false,
        HtmlSpanReveal::Never,
    )
}

/// 普通段落 / 列表编辑态专用的行内排版：`<span style="color:…">` /
/// `<span style="background:…">` 默认隐藏并直接套用前景 / 背景色，只在光标
/// 落到开标签之后、正文首字之前的插入点时露出一对标签（部分源码模式）。
/// 与引用块 / 表格单元格同一口径，避免套完颜色后编辑器里仍露出整段标签源码。
pub fn inline_job_for_paragraph(
    text: &str,
    theme: &Theme,
    size: f32,
    color: Color32,
    wrap_width: f32,
    cursor: Option<usize>,
    sel: Option<(usize, usize)>,
) -> LayoutJob {
    inline_job_impl(
        text,
        theme,
        size,
        color,
        wrap_width,
        cursor,
        sel,
        true,
        HtmlSpanReveal::AtOpenBoundary,
    )
}

/// 表格单元格编辑态专用的行内排版：在 [`inline_job`] 的基础上额外隐藏
/// `<span style="color:…">` / `<span style="background:…">` 标签（与渲染态的
/// 字体颜色、高亮底色同一套样式），只在光标落到开标签之后、正文首字之前的
/// 插入点时露出标签；正文里再点任意位置都不展开。
pub fn inline_job_for_table(
    text: &str,
    theme: &Theme,
    size: f32,
    color: Color32,
    wrap_width: f32,
    cursor: Option<usize>,
    sel: Option<(usize, usize)>,
) -> LayoutJob {
    inline_job_impl(
        text,
        theme,
        size,
        color,
        wrap_width,
        cursor,
        sel,
        true,
        HtmlSpanReveal::AtOpenBoundary,
    )
}

/// 引用块编辑态专用排版：成对的 `<span style="color/background">` 默认隐藏并
/// 直接套用前景 / 背景色；只在光标落到开标签之后、正文首字之前的插入点时才
/// 进入「部分源码模式」露出一对标签，正文内部点击一律保持富文本，避免版式跳动。
pub fn inline_job_for_quote(
    text: &str,
    theme: &Theme,
    size: f32,
    color: Color32,
    wrap_width: f32,
    cursor: Option<usize>,
    sel: Option<(usize, usize)>,
) -> LayoutJob {
    inline_job_impl(
        text,
        theme,
        size,
        color,
        wrap_width,
        cursor,
        sel,
        true,
        HtmlSpanReveal::AtOpenBoundary,
    )
}

/// `<span>` 标签在编辑态的露出策略。
#[derive(Clone, Copy, PartialEq, Eq)]
enum HtmlSpanReveal {
    /// 不隐藏标签（普通段落编辑态原样显示源码）。
    Never,
    /// 光标落到开标签之后、正文首字之前时露出一对标签（表格单元格 / 引用块）。
    AtOpenBoundary,
}

#[allow(clippy::too_many_arguments)]
fn inline_job_impl(
    text: &str,
    theme: &Theme,
    size: f32,
    color: Color32,
    wrap_width: f32,
    cursor: Option<usize>,
    // 当前文本选区（缓冲区字符下标）。行内代码的底色改由
    // inline_code_bg_shapes 画在文字下层，选区天然盖在上面，这里不再使用。
    _sel: Option<(usize, usize)>,
    hide_html_spans: bool,
    span_reveal: HtmlSpanReveal,
) -> LayoutJob {
    let marker = TextFormat {
        font_id: FontId::new(0.1, FontFamily::Proportional),
        color: Color32::TRANSPARENT,
        line_height: None,
        ..Default::default()
    };
    let bold_family = FontFamily::Name("markd-bold".into());

    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    job.wrap.break_anywhere = true;

    // 快路径：没有任何行内标记起始字符的纯文本（长文档里的普通自然段、
    // 整段粘贴的大文本）直接一次 append。走下面的通用扫描时每个字符都会
    // 构造一次 TextFormat 并经过十余个标记判定，百万字单块要 250ms+/帧。
    if !text.is_empty()
        && !text
            .bytes()
            .any(|b| {
                matches!(
                    b,
                    b'<' | b'`' | b'*' | b'~' | b'=' | b'#' | b'[' | b'$' | b'\\' | b'^'
                )
            })
    {
        let f = TextFormat {
            font_id: FontId::new(size, FontFamily::Proportional),
            color,
            valign: egui::Align::BOTTOM,
            ..Default::default()
        };
        job.append(text, 0.0, f);
        return job;
    }

    let chars: Vec<char> = text.chars().collect();

    // 预扫描行内标记 run：星号按「粗体 run(n>=2) / 斜体 run(n==1)」分组，
    // 波浪号、反引号各自一组。组内成对的标记隐藏渲染；落单的（手打的 *、
    // 敲了一半的 **、未闭合的反引号）按普通文字显示——否则打字时看不见刚
    // 敲的星号，像按键没生效。加粗、斜体、下划线、删除线、高亮 `==`、上下标
    // 与表格编辑态的 `<span>` 样式标签都只在光标落在正文首字之前（紧贴首字
    // 的那一个插入点，和标题首字露出 `#` 同一思想）才露出标记；光标点在正文
    // 内部任意位置都不展开，避免点击带格式文字时版式跳动。
    let mut lone: Vec<usize> = Vec::new();
    // 每个反引号 run 起始处的长度（连续 n 个反引号是一组定界符）。
    let mut tick_run_len: Vec<usize> = vec![0; chars.len()];
    // 成对的行内代码反引号 run 起止位置（开、闭 run 的起始下标）。
    let mut tick_pairs: Vec<(usize, usize)> = Vec::new();
    // 没有同长度闭合串的落单反引号 run。
    let mut tick_lone: Vec<usize> = Vec::new();
    // 夹在一对同长度反引号之间、作为代码正文出现的不同长度反引号 run。
    let mut tick_content: Vec<usize> = Vec::new();
    // 成对加粗 run 的起始下标（每两个一组：开标记、闭标记）。
    let bold_runs: Vec<usize>;
    // 成对 `<em>` / `</em>` 的起始下标（同样两两一组）。斜体按钮写的就是这套
    // 标签；只在光标落到正文首字之前时露出，点击斜体正文内部保持渲染态。
    // 成对下划线标签 `(开标签起点, 闭标签起点, 开标签长度)`：`<u>` 与带
    // `style="text-decoration-color:…"` 的彩色开标签长度不同，要按实际长度
    // 算正文首字前的插入点。
    let em_tags: Vec<usize>;
    // 成对 `~~` 的起始下标（两两一组）：删除线按钮写的就是它，同一个口径。
    let strike_runs: Vec<usize>;
    // 成对 `==` 的起始下标（两两一组）：工具条 / 菜单的「高亮」写的就是它。
    let highlight_runs: Vec<usize>;
    {
        let mut ital: Vec<usize> = Vec::new();
        let mut bold: Vec<usize> = Vec::new();
        let mut tilde: Vec<usize> = Vec::new();
        let mut eq: Vec<usize> = Vec::new();
        let mut em: Vec<usize> = Vec::new();
        let mut ticks_raw: Vec<(usize, usize)> = Vec::new();
        let mut i = 0usize;
        while i < chars.len() {
            match chars[i] {
                '*' => {
                    let n = chars[i..].iter().take_while(|&&x| x == '*').count();
                    if n == 1 {
                        ital.push(i);
                    } else {
                        bold.push(i);
                    }
                    i += n;
                }
                '~' if chars.get(i + 1) == Some(&'~') => {
                    tilde.push(i);
                    i += 2;
                }
                '=' if chars.get(i + 1) == Some(&'=') => {
                    eq.push(i);
                    i += 2;
                }
                '`' => {
                    let n = chars[i..].iter().take_while(|&&x| x == '`').count();
                    tick_run_len[i] = n;
                    ticks_raw.push((i, n));
                    i += n;
                }
                '<' if tag_at(&chars, i, "<em>") => {
                    em.push(i);
                    i += 4;
                }
                '<' if tag_at(&chars, i, "</em>") => {
                    em.push(i);
                    i += 5;
                }
                _ => i += 1,
            }
        }
        // 同组奇数个时，最后一个 run 没有配对对象（落单）
        let mark_lone = |v: &[usize], out: &mut Vec<usize>| {
            if v.len() % 2 == 1 {
                out.push(v[v.len() - 1]);
            }
        };
        mark_lone(&ital, &mut lone);
        mark_lone(&bold, &mut lone);
        mark_lone(&tilde, &mut lone);
        mark_lone(&eq, &mut lone);
        // 反引号定界符必须「同长度」配对：``a`b`` 的开闭都是双反引号，
        // 中间那个单反引号只是代码正文。找不到同长度闭合串的 run 落单当普通文字。
        let mut used = vec![false; ticks_raw.len()];
        for idx in 0..ticks_raw.len() {
            if used[idx] {
                continue;
            }
            let (start, len) = ticks_raw[idx];
            if let Some(j) = (idx + 1..ticks_raw.len()).find(|&j| !used[j] && ticks_raw[j].1 == len)
            {
                used[idx] = true;
                // 开闭之间长度不同的反引号 run 是代码正文，不参与定界符配对，
                // 渲染时也不能切换 `code` 状态。
                for k in idx + 1..j {
                    if !used[k] {
                        used[k] = true;
                        tick_content.push(ticks_raw[k].0);
                    }
                }
                used[j] = true;
                tick_pairs.push((start, ticks_raw[j].0));
            } else {
                tick_lone.push(start);
            }
        }
        bold_runs = bold;
        em_tags = em;
        strike_runs = tilde;
        highlight_runs = eq;
    }
    // 成对下划线标签：顺序配对开标签与 `</u>`，记录开标签长度。
    let underline_pairs: Vec<(usize, usize, usize)> = {
        let mut opens: Vec<(usize, usize)> = Vec::new();
        let mut closes: Vec<usize> = Vec::new();
        let mut j = 0usize;
        while j < chars.len() {
            if chars[j] == '<' {
                if let Some((n, _)) = underline_tag_at(&chars, j) {
                    opens.push((j, n));
                    j += n;
                    continue;
                }
                if tag_at(&chars, j, "</u>") {
                    closes.push(j);
                    j += 4;
                    continue;
                }
            }
            j += 1;
        }
        opens
            .into_iter()
            .zip(closes)
            .map(|((a, n), b)| (a, b, n))
            .collect()
    };
    // 上标 / 下标：成对记录（开标签起点, 闭标签起点），标签长度分别为 5 / 5
    // 与 6（`</sup>` / `</sub>` 多一个 `/`）；只在正文首字之前露出。
    let sup_pairs = pair_tags(&chars, "<sup>", "</sup>");
    let sub_pairs = pair_tags(&chars, "<sub>", "</sub>");
    // 表格编辑态额外把成对的 `<span style="color:…">` / `background:…` 隐藏成
    // 富文本；主编辑区仍保留标签可见（方便用户直接改 style），由
    // `hide_html_spans` 区分。扫描时跳过反引号代码段，避免把代码里的 `<span>`
    // 当成样式标签配对。
    let span_pairs: Vec<HtmlSpanPair> = if hide_html_spans {
        let mut out: Vec<HtmlSpanPair> = Vec::new();
        let mut stack: Vec<(usize, usize)> = Vec::new();
        let mut j = 0usize;
        while j < chars.len() {
            if chars[j] == '`' {
                if let Some(&(_, close_start)) = tick_pairs.iter().find(|(open, _)| *open == j) {
                    let n = tick_run_len.get(close_start).copied().unwrap_or(1).max(1);
                    j = close_start + n;
                    continue;
                }
                let n = chars[j..].iter().take_while(|&&x| x == '`').count().max(1);
                j += n;
                continue;
            }
            if chars[j] == '<' {
                if let Some(open_len) = span_open_tag_at(&chars, j) {
                    stack.push((j, open_len));
                    j += open_len;
                    continue;
                }
                if let Some(close_len) = span_close_tag_at(&chars, j) {
                    if let Some((open, open_len)) = stack.pop() {
                        out.push(HtmlSpanPair {
                            open,
                            open_len,
                            close: j,
                            close_len,
                        });
                    }
                    j += close_len;
                    continue;
                }
            }
            j += 1;
        }
        out.sort_by_key(|p| p.open);
        out
    } else {
        Vec::new()
    };
    let mut span_open_at: Vec<Option<HtmlSpanPair>> = vec![None; chars.len()];
    let mut span_close_at: Vec<Option<HtmlSpanPair>> = vec![None; chars.len()];
    for pair in &span_pairs {
        if let Some(slot) = span_open_at.get_mut(pair.open) {
            *slot = Some(*pair);
        }
        if let Some(slot) = span_close_at.get_mut(pair.close) {
            *slot = Some(*pair);
        }
    }
    // 行内代码：只有光标落在代码正文首字之前（content_start，空代码即两反引号
    // 中间）才露出这一对反引号；光标再往后（正文内部 / 尾部）一律隐藏。
    // 斜体 `<em>`、加粗 `**`、删除线 `~~`、下划线 `<u>`、高亮 `==`、上下标与
    // 表格编辑态的 `<span>` 标签都同一个口径：只有紧贴正文首字之前才露出标记。
    let mut reveal_tick: Vec<usize> = Vec::new();
    let mut reveal_bold: Vec<usize> = Vec::new();
    let mut reveal_em: Vec<usize> = Vec::new();
    let mut reveal_underline: Vec<usize> = Vec::new();
    let mut reveal_strike: Vec<usize> = Vec::new();
    let mut reveal_highlight: Vec<usize> = Vec::new();
    let mut reveal_sup: Vec<usize> = Vec::new();
    let mut reveal_sub: Vec<usize> = Vec::new();
    let mut reveal_span_open: Vec<usize> = Vec::new();
    let mut reveal_span_close: Vec<usize> = Vec::new();
    if let Some(c) = cursor {
        for &(a, b) in &tick_pairs {
            let n = tick_run_len.get(a).copied().unwrap_or(1).max(1);
            let content_start = a + n;
            if c == content_start {
                reveal_tick.push(a);
                reveal_tick.push(b);
            }
        }
        for pair in bold_runs.chunks_exact(2) {
            let (a, b) = (pair[0], pair[1]);
            // `**`（或更多连续星号）之后、正文首字之前的插入点。
            let open_len = chars[a..].iter().take_while(|&&x| x == '*').count();
            if c == a + open_len {
                reveal_bold.push(a);
                reveal_bold.push(b);
            }
        }
        for pair in em_tags.chunks(2) {
            let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            // `<em>`（4 个字符）之后、正文首字之前的那个插入点，与行内代码
            // `content_start` 和标题文字首位露出 `#` 保持同一思想。
            if c == a + 4 {
                reveal_em.push(a);
                reveal_em.push(b);
            }
        }
        for &(a, b, n) in &underline_pairs {
            // 开标签（可能是带 style 的长标签）之后、正文首字之前的插入点。
            if c == a + n {
                reveal_underline.push(a);
                reveal_underline.push(b);
            }
        }
        for pair in strike_runs.chunks(2) {
            let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            if c == a + 2 {
                reveal_strike.push(a);
                reveal_strike.push(b);
            }
        }
        for pair in highlight_runs.chunks(2) {
            let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            // 与加粗 / 斜体一致：只在 `==` 之后、正文首字之前的插入点露出。
            if c == a + 2 {
                reveal_highlight.push(a);
                reveal_highlight.push(b);
            }
        }
        for &(a, b) in &sup_pairs {
            if c == a + 5 {
                reveal_sup.push(a);
                reveal_sup.push(b);
            }
        }
        for &(a, b) in &sub_pairs {
            if c == a + 5 {
                reveal_sub.push(a);
                reveal_sub.push(b);
            }
        }
        if span_reveal != HtmlSpanReveal::Never {
            for pair in &span_pairs {
                let open_end = pair.open + pair.open_len;
                let reveal = match span_reveal {
                    HtmlSpanReveal::Never => false,
                    HtmlSpanReveal::AtOpenBoundary => c == open_end,
                };
                if reveal {
                    reveal_span_open.push(pair.open);
                    reveal_span_close.push(pair.close);
                }
            }
        }
    }

    // 0 = 正常，1 = 上标，-1 = 下标（`<sup>` / `<sub>` 隐藏标签并切换字号与对齐）。
    let script = std::cell::Cell::new(0i8);
    // 当前处于 `<code class="ic-chip" …>` 芯片内时保存其样式（普通反引号代码仍走 Legacy）。
    let chip_style: std::cell::RefCell<Option<crate::inline_code::InlineCodeStyle>> =
        std::cell::RefCell::new(None);
    // 表格编辑态当前 `<span>` 的前景 / 背景色（栈式保存外层值以支持嵌套）。
    let span_fg: std::cell::Cell<Option<Color32>> = std::cell::Cell::new(None);
    let span_bg: std::cell::Cell<Option<Color32>> = std::cell::Cell::new(None);
    let fmt_now = |code: bool,
                   italic: bool,
                   bold: bool,
                   strike: bool,
                   highlight: bool,
                   underline: Option<Color32>| {
        // 与渲染态同口径：用户把高亮调深时，里面的字切成近白；`<span>` 的
        // 背景色也按亮度切深 / 浅前景，保证在深色高亮块上依然可读。
        let base_color = span_fg.get().unwrap_or(color);
        let (visible_color, background) = if highlight {
            (theme.highlight_fg(), theme.highlight_bg())
        } else if let Some(bg) = span_bg.get() {
            let lum = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
            let fg = if lum < 140.0 {
                Color32::from_rgb(0xf8, 0xfa, 0xfc)
            } else {
                Color32::from_rgb(0x1f, 0x29, 0x37)
            };
            (fg, bg)
        } else {
            (base_color, Color32::TRANSPARENT)
        };
        if code {
            if let Some(style) = chip_style.borrow().as_ref() {
                chip_text_format(theme, size, style)
            } else {
                inline_code_format(theme, size)
            }
        } else {
            let (fsize, valign) = match script.get() {
                1 => (size * 0.72, egui::Align::TOP),
                -1 => (size * 0.72, egui::Align::BOTTOM),
                _ => (size, egui::Align::BOTTOM),
            };
            TextFormat {
                font_id: FontId::new(
                    fsize,
                    if bold {
                        bold_family.clone()
                    } else {
                        FontFamily::Proportional
                    },
                ),
                color: visible_color,
                valign,
                italics: italic,
                background,
                strikethrough: if strike {
                    Stroke::new(1.0, visible_color)
                } else {
                    Stroke::NONE
                },
                underline: underline
                    .map(|uc| Stroke::new(1.0, uc))
                    .unwrap_or(Stroke::NONE),
                line_height: None,
                ..Default::default()
            }
        }
    };
    let mut span_stack: Vec<(Option<Color32>, Option<Color32>)> = Vec::new();

    // 预扫描双括号块引用 `[[文档#目标]]`：编辑态整段按强调色芯片显示，
    // 光标在引用范围内时露出 `[[` / `]]` 定界符（部分源码模式），否则隐藏。
    let block_refs = if text.contains("[[") {
        crate::ast::block_ref_spans(&chars)
    } else {
        Vec::new()
    };
    let mut block_ref_at = vec![usize::MAX; chars.len()];
    for (idx, sp) in block_refs.iter().enumerate() {
        if let Some(slot) = block_ref_at.get_mut(sp.open) {
            *slot = idx;
        }
    }
    // 预扫描井号标签（`#内容{颜色}`），编辑态与渲染态一样始终显示为胶囊。
    // 块引用内部的 `#`（如 `#^blk-…`）不是井号标签，必须排除，否则会被涂成
    // 紫色胶囊并和块引用文字错位（用户反馈的「块没有对齐、配色难看」）。
    let wiki_spans: Vec<_> = if text.as_bytes().contains(&b'#') {
        crate::ast::wiki_spans(&chars)
            .into_iter()
            .filter(|sp| {
                !block_refs
                    .iter()
                    .any(|r| sp.open >= r.open && sp.open < r.end)
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut wiki_at = vec![usize::MAX; chars.len()];
    for (idx, sp) in wiki_spans.iter().enumerate() {
        if let Some(slot) = wiki_at.get_mut(sp.open) {
            *slot = idx;
        }
    }

    let mut i = 0usize;
    let mut bold = false;
    let mut italic = false;
    let mut strike = false;
    let mut highlight = false;
    // 当前下划线颜色：`None` 无下划线；`Some(c)` 下划线用颜色 c。
    let mut underline: Option<Color32> = None;
    let mut code = false;

    fn push(job: &mut LayoutJob, c: char, f: &TextFormat) {
        let mut buf = [0u8; 4];
        job.append(c.encode_utf8(&mut buf), 0.0, f.clone());
    }

    // 判断下标 i 处是否是完整标签（如 "<strong>"）：逐字符比较，
    // 不能每次调用都 `tag.chars().collect()`——超长文本的预扫描会按字符
    // 调用它，百万字会额外产生百万次小分配。
    fn tag_at(chars: &[char], i: usize, tag: &str) -> bool {
        let mut k = i;
        for tc in tag.chars() {
            if chars.get(k) != Some(&tc) {
                return false;
            }
            k += 1;
        }
        true
    }

    while i < chars.len() {
        let c = chars[i];

        // 行内代码芯片：`<code class="ic-chip" …>正文</code>`。
        // 开/闭标签用透明标记隐藏（保留字符槽位，光标/选区下标对得上），
        // 正文按芯片样式显示；正文里的星号/反引号/HTML 标签一律按字面文本。
        if c == '<'
            && !code
            && let Some((n, style)) = crate::inline_code::chip_open_tag_chars(&chars, i)
        {
            for &ch in &chars[i..i + n] {
                push(&mut job, ch, &marker);
            }
            code = true;
            *chip_style.borrow_mut() = Some(style);
            i += n;
            continue;
        }
        if code
            && chip_style.borrow().is_some()
            && let Some(n) = crate::inline_code::chip_close_tag_chars(&chars, i)
        {
            for &ch in &chars[i..i + n] {
                push(&mut job, ch, &marker);
            }
            code = false;
            *chip_style.borrow_mut() = None;
            i += n;
            continue;
        }
        if code && chip_style.borrow().is_some() {
            let f = fmt_now(true, italic, bold, strike, highlight, underline);
            push(&mut job, c, &f);
            i += 1;
            continue;
        }

        // 行内公式 `$…$` / `\(…\)` / `^…^`：编辑态与标题 / 行内代码同口径，
        // 定界符默认用透明标记藏起来，只留公式正文；只有光标落在公式首字
        // 之前（开定界符之后、正文第一个字符的插入点）才露出两侧定界符，
        // 进入部分源码模式。正文内部点击一律保持隐藏，避免点公式时版式跳动。
        // 整段一次吃掉，公式里的 `*`、`~` 等字符不再被下方的行内标记分支拆散。
        if !code
            && matches!(c, '$' | '\\' | '^')
            && let Some(m) = markd_core_math::scan_inline_math_chars(&chars, i)
        {
            let revealed = cursor == Some(m.content_start);
            let delim_f = if revealed {
                fmt_now(false, false, false, false, false, None)
            } else {
                marker.clone()
            };
            let body_f = fmt_now(code, italic, bold, strike, highlight, underline);
            for k in i..m.content_start {
                push(&mut job, chars[k], &delim_f);
            }
            for k in m.content_start..m.content_end {
                push(&mut job, chars[k], &body_f);
            }
            for k in m.content_end..m.end {
                push(&mut job, chars[k], &delim_f);
            }
            i = m.end;
            continue;
        }

        // 书签标签：隐藏源码、压成一个 24px 透明槽位（字形仍留在 galley 里，
        // 保证 TextEdit 的光标/选区下标与缓冲区一一对应），标记由视图层叠画。
        if c == '<'
            && !code
            && let Some(n) = bookmark_anchor_len(&chars, i)
        {
            let tag: String = chars[i..i + n].iter().collect();
            job.append(&tag, 0.0, bookmark_slot_tag_format(&tag));
            i += n;
            continue;
        }

        // `<span style="color:…">` / `<span style="background:…">`（表格/引用编辑态）：
        // 与加粗 / 斜体同一口径——标签隐藏并套用前景 / 背景色；表格在开标签边界
        // 露出、引用在光标进入正文内部时露出（部分源码模式）。标签本身按外层
        // 样式显示，避免看着像彩色正文的一部分。
        if c == '<'
            && !code
            && hide_html_spans
            && let Some(&pair) = span_open_at.get(i).and_then(|slot| slot.as_ref())
        {
            let tag: String = chars[i..i + pair.open_len].iter().collect();
            let st = crate::html_style::style_of(&tag, size);
            let f = if reveal_span_open.contains(&i) {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else {
                marker.clone()
            };
            for &ch in &chars[i..i + pair.open_len] {
                push(&mut job, ch, &f);
            }
            span_stack.push((span_fg.get(), span_bg.get()));
            if let Some([r, g, b]) = st.color {
                span_fg.set(Some(Color32::from_rgb(r, g, b)));
            }
            if let Some([r, g, b]) = st.background {
                span_bg.set(Some(Color32::from_rgb(r, g, b)));
            }
            i += pair.open_len;
            continue;
        }
        if c == '<'
            && !code
            && hide_html_spans
            && let Some(&pair) = span_close_at.get(i).and_then(|slot| slot.as_ref())
            && let Some((outer_fg, outer_bg)) = span_stack.pop()
        {
            span_fg.set(outer_fg);
            span_bg.set(outer_bg);
            let f = if reveal_span_close.contains(&i) {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else {
                marker.clone()
            };
            for &ch in &chars[i..i + pair.close_len] {
                push(&mut job, ch, &f);
            }
            i += pair.close_len;
            continue;
        }
        // <strong> / </strong>：与 ** 一致地隐藏标签、切换粗体；
        // 配不上对（孤立的开/闭标签）就按普通文字原样显示
        if c == '<' && tag_at(&chars, i, "<strong>") {
            let f = if bold {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else {
                marker.clone()
            };
            for k in i..i + 8 {
                push(&mut job, chars[k], &f);
            }
            bold = !bold;
            i += 8;
            continue;
        }
        if c == '<' && tag_at(&chars, i, "</strong>") {
            let f = if bold {
                marker.clone()
            } else {
                fmt_now(code, italic, bold, strike, highlight, underline)
            };
            for k in i..i + 9 {
                push(&mut job, chars[k], &f);
            }
            bold = !bold;
            i += 9;
            continue;
        }
        // <em> / </em>：与 * 一致地隐藏标签、切换斜体；
        // 配不上对（孤立的开/闭标签）就按普通文字原样显示。
        // 光标落在正文首字之前时露出它们（部分源码模式，和行内代码 / 标题
        // 首字前露出同一口径），标记本身按正体显示，免得像斜体的一部分。
        if c == '<' && tag_at(&chars, i, "<em>") {
            let f = if reveal_em.contains(&i) {
                fmt_now(code, false, bold, strike, highlight, underline)
            } else if italic {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else {
                marker.clone()
            };
            for k in i..i + 4 {
                push(&mut job, chars[k], &f);
            }
            italic = !italic;
            i += 4;
            continue;
        }
        if c == '<' && tag_at(&chars, i, "</em>") {
            let f = if reveal_em.contains(&i) {
                fmt_now(code, false, bold, strike, highlight, underline)
            } else if italic {
                marker.clone()
            } else {
                fmt_now(code, italic, bold, strike, highlight, underline)
            };
            for k in i..i + 5 {
                push(&mut job, chars[k], &f);
            }
            italic = !italic;
            i += 5;
            continue;
        }
        // <u> / </u>：下划线按钮写的就是这一对。此前没有分支，标签按普通文字
        // 原样显示——不只难看，标签还会占字宽，编辑态「看得见的文字」和
        // `plain()` 对不上，拖选/剪切的字符换算随之偏。与 `<strong>` 同口径：
        // 隐藏标签、把中间的文字置下划线。
        if c == '<'
            && !code
            && let Some((n, ucolor)) = underline_tag_at(&chars, i)
        {
            let revealed = reveal_underline.contains(&i);
            let f = if revealed {
                // 露出的标签本身不带下划线，免得看着像多了一段被划线的标签。
                fmt_now(code, italic, bold, strike, highlight, None)
            } else {
                marker.clone()
            };
            for &ch in &chars[i..i + n] {
                push(&mut job, ch, &f);
            }
            underline = Some(
                ucolor
                    .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                    .unwrap_or(color),
            );
            i += n;
            continue;
        }
        if c == '<' && !code && tag_at(&chars, i, "</u>") {
            let revealed = reveal_underline.contains(&i);
            let f = if revealed {
                fmt_now(code, italic, bold, strike, highlight, None)
            } else {
                marker.clone()
            };
            for &ch in &chars[i..i + 4] {
                push(&mut job, ch, &f);
            }
            underline = None;
            i += 4;
            continue;
        }
        // `<sup>` / `<sub>`：快捷栏上下标按钮写的就是这一对。隐藏标签并把中间
        // 文字缩小、上移 / 下移；和加粗一致，只在正文首字之前露出标签，且
        // 露出的标签本身按正常字号显示，不跟着变成上 / 下标。
        if c == '<' && !code && tag_at(&chars, i, "<sup>") {
            let f = if reveal_sup.contains(&i) {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else {
                marker.clone()
            };
            for &ch in &chars[i..i + 5] {
                push(&mut job, ch, &f);
            }
            script.set(1);
            i += 5;
            continue;
        }
        if c == '<' && !code && tag_at(&chars, i, "</sup>") {
            script.set(0);
            let f = if reveal_sup.contains(&i) {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else {
                marker.clone()
            };
            for &ch in &chars[i..i + 6] {
                push(&mut job, ch, &f);
            }
            i += 6;
            continue;
        }
        if c == '<' && !code && tag_at(&chars, i, "<sub>") {
            let f = if reveal_sub.contains(&i) {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else {
                marker.clone()
            };
            for &ch in &chars[i..i + 5] {
                push(&mut job, ch, &f);
            }
            script.set(-1);
            i += 5;
            continue;
        }
        if c == '<' && !code && tag_at(&chars, i, "</sub>") {
            script.set(0);
            let f = if reveal_sub.contains(&i) {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else {
                marker.clone()
            };
            for &ch in &chars[i..i + 6] {
                push(&mut job, ch, &f);
            }
            i += 6;
            continue;
        }
        // `<br>`：所见文本里它是一个空格，标签本身不该占位置。
        if c == '<'
            && let Some(n) = break_tag_at(&chars, i)
        {
            for &ch in &chars[i..i + n] {
                push(&mut job, ch, &marker);
            }
            i += n;
            continue;
        }
        if c == '`' {
            let n = tick_run_len.get(i).copied().unwrap_or(1).max(1);
            if tick_content.contains(&i) {
                // 代码正文里的反引号：按当前 code 样式原样显示，不切换状态。
                let f = fmt_now(code, italic, bold, strike, highlight, underline);
                for _ in 0..n {
                    push(&mut job, c, &f);
                }
                i += n;
                continue;
            }
            let f = if tick_lone.contains(&i) {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else if reveal_tick.contains(&i) {
                // 光标在代码正文首字之前：这一组反引号按代码样式显示，和正文
                // 连成一片，用户可以直接删改这段源码；点进代码内部则不露出。
                fmt_now(true, italic, bold, strike, highlight, underline)
            } else {
                marker.clone()
            };
            for _ in 0..n {
                push(&mut job, c, &f);
            }
            code = !code;
            i += n;
            continue;
        }
        if c == '*' {
            let n = chars[i..].iter().take_while(|&&x| x == '*').count();
            let f = if lone.contains(&i) {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else if reveal_bold.contains(&i) {
                // 光标在加粗范围内：露出这一对 **（普通字重，避免闭合标记
                // 跟着变粗、看起来像多敲了一个星号）。
                fmt_now(code, italic, false, strike, highlight, underline)
            } else {
                marker.clone()
            };
            for _ in 0..n {
                push(&mut job, '*', &f);
            }
            if n >= 2 {
                bold = !bold;
            } else {
                italic = !italic;
            }
            i += n;
            continue;
        }
        if c == '~' && i + 1 < chars.len() && chars[i + 1] == '~' {
            let f = if lone.contains(&i) {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else if reveal_strike.contains(&i) {
                // 光标落在删除线范围内：露出这一对 ~~（不带删除线，免得
                // 标记本身被划掉、看着像多敲了两个波浪号）。
                fmt_now(code, italic, bold, false, highlight, underline)
            } else {
                marker.clone()
            };
            push(&mut job, '~', &f);
            push(&mut job, '~', &f);
            strike = !strike;
            i += 2;
            continue;
        }
        if c == '=' && i + 1 < chars.len() && chars[i + 1] == '=' {
            let f = if lone.contains(&i) {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else if reveal_highlight.contains(&i) {
                // 光标落在 `==` 之后、正文首字之前：露出这一对 `==`（不带
                // 高亮底色，免得标记本身被涂亮、看着像多涂了两个等号）。
                fmt_now(code, italic, bold, strike, false, underline)
            } else {
                marker.clone()
            };
            push(&mut job, '=', &f);
            push(&mut job, '=', &f);
            highlight = !highlight;
            i += 2;
            continue;
        }
        // 行内井号标签 `#内容` / `#内容{blue}`：
        // 始终显示为 `#` + 内容（彩色圆角胶囊），颜色后缀 `{…}` 用透明标记隐藏；
        // 和参考页一致，光标落在标签内时胶囊样式也不拆开。
        if c == '#'
            && !code
            && let Some(&idx) = wiki_at.get(i)
            && idx != usize::MAX
        {
            let sp = wiki_spans[idx];
            let raw: String = chars[sp.content_start..sp.end].iter().collect();
            let (_, spec) = crate::ast::wiki_parts(&raw);
            let hf = tag_hash_format(theme, size, color, spec);
            push(&mut job, '#', &hf);
            let tf = tag_text_format(theme, size, color, spec);
            for k in sp.content_start..sp.content_end {
                push(&mut job, chars[k], &tf);
            }
            for k in sp.content_end..sp.end {
                push(&mut job, chars[k], &marker);
            }
            i = sp.end;
            continue;
        }
        // 块引用 `[[文档#目标]]`：编辑态用强调色芯片显示；光标位于引用范围内
        // 时露出 `[[` / `]]`（浅一档的主题色，和正文同字号同基线），否则用
        // 透明标记隐藏定界符；整段不会被后面的普通 `[label](url)` 或 `#` 标签拆散。
        if c == '['
            && !code
            && let Some(&idx) = block_ref_at.get(i)
            && idx != usize::MAX
        {
            let sp = block_refs[idx];
            let revealed = cursor.is_some_and(|c| c >= sp.open && c <= sp.end);
            let ink = crate::render::block_ref_ink(theme);
            let delim = crate::render::block_ref_delim(theme);
            let mut bracket_fmt = fmt_now(false, italic, false, strike, highlight, underline);
            bracket_fmt.color = delim;
            bracket_fmt.background = Color32::TRANSPARENT;
            bracket_fmt.underline = Stroke::NONE;
            let mut inner_fmt = fmt_now(false, italic, bold, strike, highlight, underline);
            inner_fmt.color = ink;
            inner_fmt.background = Color32::TRANSPARENT;
            inner_fmt.underline = Stroke::NONE;
            if revealed {
                for k in sp.open..sp.inner_start {
                    push(&mut job, chars[k], &bracket_fmt);
                }
                for k in sp.inner_start..sp.close_start {
                    push(&mut job, chars[k], &inner_fmt);
                }
                for k in sp.close_start..sp.end {
                    push(&mut job, chars[k], &bracket_fmt);
                }
            } else {
                for k in sp.open..sp.inner_start {
                    push(&mut job, chars[k], &marker);
                }
                for k in sp.inner_start..sp.close_start {
                    push(&mut job, chars[k], &inner_fmt);
                }
                for k in sp.close_start..sp.end {
                    push(&mut job, chars[k], &marker);
                }
            }
            i = sp.end;
            continue;
        }
        if c == '[' {
            let close = chars[i..].iter().position(|ch| *ch == ']').map(|k| i + k);
            if let Some(close) = close {
                if close + 1 < chars.len() && chars[close + 1] == '(' {
                    if let Some(rel) = chars[close + 1..].iter().position(|ch| *ch == ')') {
                        let end = close + 1 + rel;
                        let link_fmt = TextFormat {
                            font_id: FontId::new(size, FontFamily::Proportional),
                            color: theme.link,
                            underline: Stroke::new(1.0, theme.link),
                            line_height: None,
                            ..Default::default()
                        };
                        // 光标在这个链接的源码范围内（标签或地址）→ 露出
                        // `[标签](地址)`，进入可编辑的源码模式。
                        let revealed = cursor.is_some_and(|c| i < c && c <= end);
                        if revealed {
                            let plain = fmt_now(false, italic, bold, strike, highlight, underline);
                            let url_fmt = TextFormat {
                                font_id: FontId::new(size, FontFamily::Proportional),
                                color: theme.link,
                                line_height: None,
                                ..Default::default()
                            };
                            push(&mut job, chars[i], &plain); // '['
                            for k in i + 1..close {
                                push(&mut job, chars[k], &plain);
                            }
                            push(&mut job, chars[close], &plain); // ']'
                            push(&mut job, chars[close + 1], &plain); // '('
                            for k in close + 2..end {
                                push(&mut job, chars[k], &url_fmt);
                            }
                            push(&mut job, chars[end], &plain); // ')'
                        } else {
                            push(&mut job, '[', &marker);
                            for k in i + 1..close {
                                push(&mut job, chars[k], &link_fmt);
                            }
                            for k in close..=end {
                                push(&mut job, chars[k], &marker);
                            }
                        }
                        i = end + 1;
                        continue;
                    }
                }
            }
        }

        let fmt = fmt_now(code, italic, bold, strike, highlight, underline);
        // 普通字符按连续 run 一次 append，避免逐字构造 TextFormat / 调 append。
        let mut end = i + 1;
        while end < chars.len()
            && !matches!(
                chars[end],
                '<' | '`' | '*' | '~' | '=' | '#' | '[' | '$' | '\\' | '^'
            )
        {
            end += 1;
        }
        if end == i + 1 {
            push(&mut job, c, &fmt);
        } else {
            let run: String = chars[i..end].iter().collect();
            job.append(&run, 0.0, fmt);
        }
        i = end;
    }
    reserve_inline_code_padding(&mut job);
    job
}

/// 把链接 section 上预置的 `theme.link` 下划线替换成透明占位。
///
/// epaint 0.37 把内置下划线画在整行行框底部，正文行高（默认 1.85）一大就会
/// 悬空到字下方很远。绘制前统一剥掉内置下划线，改由 `underline_shapes`
/// 贴着字形基线自绘；透明占位（宽度仍为 1）保留“这段是链接标签”的标记，
/// 供排版后的 `link_underline_ranges` 读回区间。
pub fn strip_link_underlines(job: &mut LayoutJob, link: Color32) {
    for sec in &mut job.sections {
        if sec.format.underline.width > 0.0 && sec.format.underline.color == link {
            sec.format.underline = Stroke::new(1.0, Color32::TRANSPARENT);
        }
    }
}

/// 从已 `strip_link_underlines` 过的排版任务里读回链接标签的字符区间；
/// 相邻字符合并成连续区间，跨行链接交给 `underline_shapes` 逐行拆段。
pub fn link_underline_ranges(job: &LayoutJob) -> Vec<(usize, usize)> {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut char_start = 0usize;
    for sec in &job.sections {
        let text = job
            .text
            .get(sec.byte_range.start.0..sec.byte_range.end.0)
            .unwrap_or("");
        let len = text.chars().count();
        let marked =
            sec.format.underline.width > 0.0 && sec.format.underline.color == Color32::TRANSPARENT;
        if marked && len > 0 {
            let (a, b) = (char_start, char_start + len);
            if let Some(last) = ranges.last_mut()
                && last.1 == a
            {
                last.1 = b;
            } else {
                ranges.push((a, b));
            }
        }
        char_start += len;
    }
    ranges
}

/// `i` 处若是 `<br>` / `<br/>` / `<br />`，返回它的字符长度。
pub(super) fn break_tag_at(chars: &[char], i: usize) -> Option<usize> {
    if chars.get(i) != Some(&'<') {
        return None;
    }
    let rest: String = chars[i..chars.len().min(i + 8)].iter().collect();
    for tag in ["<br>", "<br/>", "<br />"] {
        if rest.starts_with(tag) {
            return Some(tag.chars().count());
        }
    }
    None
}
