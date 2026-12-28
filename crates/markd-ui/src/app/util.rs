//! 应用层通用工具：自动保存判定、标签批量写盘、图片源码重建等。

use super::*;

/// 这份文档是否应该被自动保存：开关打开、有未保存修改、且已经落过盘。
/// 未命名文档（没有路径）不自动写盘，要等用户按保存时再选路径。
pub(super) fn should_autosave(enabled: bool, dirty: bool, has_path: bool) -> bool {
    enabled && dirty && has_path
}

/// 距上次自动保存是否已经够久（间隔下限 5 秒，和设置里的范围一致）。
pub(super) fn autosave_due(now: u64, last: u64, interval: u64) -> bool {
    now.saturating_sub(last) >= interval.max(5)
}

/// 距上次本地版本备份是否已经够久（单位分钟；0 表示关闭定时备份）。
pub(super) fn backup_due(now: u64, last: u64, interval_mins: u64) -> bool {
    // 与「本地备份设置」的时间间隔范围保持一致：最长 11 小时 59 分（719 分钟）。
    let mins = interval_mins.min(719);
    if mins == 0 {
        return false;
    }
    now.saturating_sub(last) >= mins.saturating_mul(60)
}

/// 把 paths[i] 指定的位置写回第 i 个标签里所有有修改的文档，返回真正写过的路径。
/// 没有路径或没有修改的标签跳过；退出前的批量保存都走这里，便于单测覆盖。
pub(super) fn write_dirty_tabs(
    tabs: &mut [Tab],
    paths: &[Option<PathBuf>],
) -> std::io::Result<Vec<PathBuf>> {
    let mut written = Vec::new();
    for i in 0..tabs.len() {
        let Some(st) = tabs[i].state.as_mut() else {
            continue;
        };
        if !st.doc.dirty {
            continue;
        }
        let Some(path) = paths.get(i).cloned().flatten() else {
            continue;
        };
        st.doc.path = Some(path.clone());
        st.doc.save()?;
        tabs[i].path = Some(path.clone());
        written.push(path);
    }
    Ok(written)
}

/// 拖动缩放后重建「纯图片段落」的源码：第 `no` 张图片写入 `{width=N}`，
/// 其余图片保留原有属性。不是纯图片段落时返回 None。
pub(super) fn resize_image_source(
    doc: &Document,
    block: usize,
    no: usize,
    width: u32,
) -> Option<String> {
    if let Some(fig) = doc.blocks.get(block).and_then(block_figure) {
        if no != 0 {
            return None;
        }
        return Some(figure_snippet(
            &fig.alt,
            &fig.url,
            Some(width),
            fig.align,
            &fig.caption,
        ));
    }
    let crate::ast::Block::Paragraph { content, .. } = doc.blocks.get(block)? else {
        return None;
    };
    let imgs: Vec<(&String, &String, Option<u32>)> = content
        .iter()
        .filter_map(|i| match i {
            crate::ast::Inline::Image { alt, url, width } => Some((alt, url, *width)),
            _ => None,
        })
        .collect();
    // 只重建「纯图片段落」：混着正文的段落重建会把文字弄丢。
    let only_images = !imgs.is_empty()
        && content.iter().all(|i| {
            matches!(
                i,
                crate::ast::Inline::Image { .. } | crate::ast::Inline::Break
            )
        });
    if !only_images || no >= imgs.len() {
        return None;
    }
    Some(
        imgs.iter()
            .enumerate()
            .map(|(k, (alt, url, w))| {
                let w = if k == no { Some(width) } else { *w };
                match w {
                    Some(w) => format!("![{alt}]({url}){{width={w}}}"),
                    None => format!("![{alt}]({url})"),
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// 图片语法种类：图片右键菜单「转换图片语法」用。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ImageSyntax {
    Markdown,
    Html,
}

impl ImageSyntax {
    pub(super) fn label(self) -> &'static str {
        match self {
            ImageSyntax::Markdown => "Markdown",
            ImageSyntax::Html => "HTML",
        }
    }
}

/// 图片源码编辑结果：替换块源码，或把整块删掉（删除了最后一张纯图片）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ImageSourceEdit {
    Replace(String),
    Remove,
}

fn html_attr_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub(super) fn image_snippet(
    alt: &str,
    url: &str,
    width: Option<u32>,
    syntax: ImageSyntax,
) -> String {
    match syntax {
        ImageSyntax::Markdown => match width {
            Some(w) => format!("![{alt}]({url}){{width={w}}}"),
            None => format!("![{alt}]({url})"),
        },
        ImageSyntax::Html => {
            let mut s = format!(
                "<img src=\"{}\" alt=\"{}\"",
                html_attr_escape(url),
                html_attr_escape(alt)
            );
            if let Some(w) = width {
                s.push_str(&format!(" width=\"{w}\""));
            }
            s.push_str(" />");
            s
        }
    }
}

/// 图片对齐方式对应的 CSS `text-align` 取值。
pub(super) fn align_css(align: crate::ast::Align) -> &'static str {
    match align {
        crate::ast::Align::Left => "left",
        crate::ast::Align::Center => "center",
        crate::ast::Align::Right => "right",
    }
}

/// 对齐方式的中文标签（菜单勾选与状态提示共用）。
pub(super) fn align_label(align: crate::ast::Align) -> &'static str {
    match align {
        crate::ast::Align::Left => "靠左",
        crate::ast::Align::Center => "居中",
        crate::ast::Align::Right => "靠右",
    }
}

/// 生成带对齐 / 图注的 `<figure>` HTML：底层用 `style="text-align: …"` 控制对齐，
/// 可选 `<figcaption>` 承载图注，宽度继续写成 `<img width="N" />`。
pub(super) fn figure_snippet(
    alt: &str,
    url: &str,
    width: Option<u32>,
    align: crate::ast::Align,
    caption: &str,
) -> String {
    let mut s = format!("<figure style=\"text-align: {}\">\n", align_css(align));
    s.push_str(&format!(
        "<img src=\"{}\" alt=\"{}\"",
        html_attr_escape(url),
        html_attr_escape(alt)
    ));
    if let Some(w) = width {
        s.push_str(&format!(" width=\"{w}\""));
    }
    s.push_str(" />");
    let caption = caption.trim();
    if !caption.is_empty() {
        s.push_str(&format!(
            "\n<figcaption>{}</figcaption>",
            html_attr_escape(caption)
        ));
    }
    s.push_str("\n</figure>");
    s
}

/// 块本身是 `<figure>` 容器时取出解析结果。
pub(super) fn block_figure(block: &crate::ast::Block) -> Option<crate::ast::FigureInfo> {
    let crate::ast::Block::Div { source, .. } = block else {
        return None;
    };
    crate::ast::figure_info(source.as_str())
}

/// 递归收集行内图片地址（含嵌套在加粗/链接等里的图片）。
fn collect_inline_image_urls(inl: &crate::ast::Inline, out: &mut Vec<String>) {
    use crate::ast::Inline;
    match inl {
        Inline::Image { url, .. } => out.push(url.clone()),
        Inline::Strong(v) | Inline::Emph(v) | Inline::Strike(v) | Inline::Highlight(v) => {
            for i in v {
                collect_inline_image_urls(i, out);
            }
        }
        Inline::Underline { content, .. } => {
            for i in content {
                collect_inline_image_urls(i, out);
            }
        }
        Inline::Link { label, .. } => {
            for i in label {
                collect_inline_image_urls(i, out);
            }
        }
        _ => {}
    }
}

/// 当前文档里所有图片地址（含 `<figure>` 容器内的图片），按出现顺序去重。
/// 批量上传 / 瘦身 / Base64 内联 / 链接健康检查共用同一份收集口径。
pub(super) fn document_image_urls(doc: &Document) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for b in &doc.blocks {
        if let Some(fig) = block_figure(b) {
            if seen.insert(fig.url.clone()) {
                out.push(fig.url);
            }
            continue;
        }
        let mut raw = Vec::new();
        for inl in crate::document::block_inlines(b) {
            collect_inline_image_urls(inl, &mut raw);
        }
        for url in raw {
            if seen.insert(url.clone()) {
                out.push(url);
            }
        }
    }
    out
}

/// 单张纯图片段落（整段只有一张图，没有混排正文）的 (alt, url, width)。
fn single_paragraph_image(block: &crate::ast::Block) -> Option<(String, String, Option<u32>)> {
    let imgs = paragraph_image_list(block)?;
    if imgs.len() == 1 {
        Some(imgs.into_iter().next().unwrap())
    } else {
        None
    }
}

/// 设置某张图片的对齐方式。普通图片被设置成非居中时自动包成 `<figure>`，
/// 已有 `<figure>` 则保留图注 / 宽度只改对齐。
pub(super) fn set_image_align_source(
    doc: &Document,
    block: usize,
    no: usize,
    align: crate::ast::Align,
) -> Option<String> {
    let b = doc.blocks.get(block)?;
    if let Some(fig) = block_figure(b) {
        if no != 0 {
            return None;
        }
        return Some(figure_snippet(
            &fig.alt,
            &fig.url,
            fig.width,
            align,
            &fig.caption,
        ));
    }
    let (alt, url, width) = single_paragraph_image(b)?;
    if no != 0 {
        return None;
    }
    // 普通图片默认就是居中；选「居中」保持原语法不动。
    if align == crate::ast::Align::Center {
        return Some(b.source().to_string());
    }
    Some(figure_snippet(&alt, &url, width, align, ""))
}

/// 设置 / 更新某张图片的图注；`caption` 为空表示移除图注。
/// 移除后若不需要对齐容器（居中）就还原成普通 HTML 图片。
pub(super) fn set_image_caption_source(
    doc: &Document,
    block: usize,
    no: usize,
    caption: &str,
) -> Option<String> {
    let caption = caption.trim();
    let b = doc.blocks.get(block)?;
    if let Some(fig) = block_figure(b) {
        if no != 0 {
            return None;
        }
        if caption.is_empty() && fig.align == crate::ast::Align::Center {
            return Some(image_snippet(
                &fig.alt,
                &fig.url,
                fig.width,
                ImageSyntax::Html,
            ));
        }
        return Some(figure_snippet(
            &fig.alt, &fig.url, fig.width, fig.align, caption,
        ));
    }
    let (alt, url, width) = single_paragraph_image(b)?;
    if no != 0 {
        return None;
    }
    if caption.is_empty() {
        return Some(b.source().to_string());
    }
    Some(figure_snippet(
        &alt,
        &url,
        width,
        crate::ast::Align::Center,
        caption,
    ))
}

/// 在块源码里找出所有图片语法的字节区间（Markdown `![alt](url){width=N}` 与 HTML `<img … />`）。
fn image_token_spans(source: &str) -> Vec<(usize, usize)> {
    let b = source.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'!'
            && b.get(i + 1) == Some(&b'[')
            && let Some(close) = source[i + 2..].find(']').map(|p| i + 2 + p)
            && b.get(close + 1) == Some(&b'(')
            && let Some(rp) = source[close + 2..].find(')').map(|p| close + 2 + p)
        {
            let mut end = rp + 1;
            if b.get(end) == Some(&b'{')
                && let Some(rb) = source[end + 1..].find('}').map(|p| end + 1 + p)
                && source[end + 1..rb].trim_start().starts_with("width")
            {
                end = rb + 1;
            }
            spans.push((i, end));
            i = end;
            continue;
        }
        if b[i] == b'<'
            && b.get(i + 1..i + 4)
                .is_some_and(|t| t.eq_ignore_ascii_case(b"img"))
            && b.get(i + 4)
                .is_some_and(|c| c.is_ascii_whitespace() || *c == b'>')
            && let Some(gt) = source[i + 5..].find('>').map(|p| i + 5 + p)
        {
            // Base64 内联图片的 `<img src="data:image/...">` 会很长，不能再按 2 KB 截断。
            if gt - i <= 32 * 1024 * 1024 {
                spans.push((i, gt + 1));
                i = gt + 1;
                continue;
            }
        }
        // 按字符边界前进，避免在 UTF-8 多字节中间找 ASCII 标记。
        i += source[i..].chars().next().map_or(1, |c| c.len_utf8());
    }
    spans
}

/// 某张图片在源码里用的是 Markdown 还是 HTML 语法。
pub(super) fn source_image_syntax(source: &str, no: usize) -> Option<ImageSyntax> {
    let (s, e) = *image_token_spans(source).get(no)?;
    let token = source[s..e].trim_start();
    if token.len() >= 4 && token.as_bytes()[..4].eq_ignore_ascii_case(b"<img") {
        Some(ImageSyntax::Html)
    } else {
        Some(ImageSyntax::Markdown)
    }
}

/// 段落里所有图片：(alt, url, width)。不是「纯图片段落」时返回 None。
fn paragraph_image_list(block: &crate::ast::Block) -> Option<Vec<(String, String, Option<u32>)>> {
    let crate::ast::Block::Paragraph { content, .. } = block else {
        return None;
    };
    let imgs: Vec<(String, String, Option<u32>)> = content
        .iter()
        .filter_map(|i| match i {
            crate::ast::Inline::Image { alt, url, width } => {
                Some((alt.clone(), url.clone(), *width))
            }
            _ => None,
        })
        .collect();
    if imgs.is_empty() {
        return None;
    }
    let only_images = content.iter().all(|i| {
        matches!(
            i,
            crate::ast::Inline::Image { .. } | crate::ast::Inline::Break
        )
    });
    only_images.then_some(imgs)
}

/// 改某张图片的显示宽度（`None` = 去掉宽度属性恢复原始大小）。
/// 与拖动缩放不同，这个入口也支持混着正文的段落（只替换那张图片的源码片段）。
pub(super) fn set_image_width_source(
    doc: &Document,
    block: usize,
    no: usize,
    width: Option<u32>,
) -> Option<String> {
    let b = doc.blocks.get(block)?;
    if let Some(fig) = block_figure(b) {
        if no != 0 {
            return None;
        }
        return Some(figure_snippet(
            &fig.alt,
            &fig.url,
            width,
            fig.align,
            &fig.caption,
        ));
    }
    if let Some(imgs) = paragraph_image_list(b) {
        if no >= imgs.len() {
            return None;
        }
        let src = b.source();
        let mut out = Vec::new();
        for (k, (alt, url, w)) in imgs.iter().enumerate() {
            let syntax = source_image_syntax(&src, k).unwrap_or(ImageSyntax::Markdown);
            let w = if k == no { width } else { *w };
            out.push(image_snippet(alt, url, w, syntax));
        }
        return Some(out.join("\n"));
    }
    let src = b.source();
    let spans = image_token_spans(&src);
    let &(s, e) = spans.get(no)?;
    let syntax = source_image_syntax(&src, no)?;
    let crate::ast::Block::Paragraph { content, .. } = b else {
        return None;
    };
    let (alt, url, _) = content
        .iter()
        .filter_map(|i| match i {
            crate::ast::Inline::Image { alt, url, width } => {
                Some((alt.clone(), url.clone(), *width))
            }
            _ => None,
        })
        .nth(no)?;
    let snippet = image_snippet(&alt, &url, width, syntax);
    let mut out = String::with_capacity(src.len() + snippet.len());
    out.push_str(&src[..s]);
    out.push_str(&snippet);
    out.push_str(&src[e..]);
    Some(out)
}

/// 转换某张图片的 Markdown / HTML 语法；纯图片段落整段统一转换，混排段落只换这一张。
pub(super) fn convert_image_syntax_source(
    doc: &Document,
    block: usize,
    no: usize,
    syntax: ImageSyntax,
) -> Option<String> {
    let b = doc.blocks.get(block)?;
    if let Some(fig) = block_figure(b) {
        if no != 0 {
            return None;
        }
        return match syntax {
            ImageSyntax::Html => Some(figure_snippet(
                &fig.alt,
                &fig.url,
                fig.width,
                fig.align,
                &fig.caption,
            )),
            // 图注 / 非居中对其只有 HTML 能表达；只有「居中且无图注」才允许退回 Markdown 图片。
            ImageSyntax::Markdown
                if fig.caption.trim().is_empty() && fig.align == crate::ast::Align::Center =>
            {
                Some(image_snippet(
                    &fig.alt,
                    &fig.url,
                    fig.width,
                    ImageSyntax::Markdown,
                ))
            }
            ImageSyntax::Markdown => None,
        };
    }
    let src = b.source();
    if let Some(imgs) = paragraph_image_list(b) {
        if no >= imgs.len() {
            return None;
        }
        return Some(
            imgs.iter()
                .map(|(alt, url, w)| image_snippet(alt, url, *w, syntax))
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    let &(s, e) = image_token_spans(&src).get(no)?;
    let crate::ast::Block::Paragraph { content, .. } = b else {
        return None;
    };
    let (alt, url, width) = content
        .iter()
        .filter_map(|i| match i {
            crate::ast::Inline::Image { alt, url, width } => {
                Some((alt.clone(), url.clone(), *width))
            }
            _ => None,
        })
        .nth(no)?;
    let snippet = image_snippet(&alt, &url, width, syntax);
    let mut out = String::with_capacity(src.len() + snippet.len());
    out.push_str(&src[..s]);
    out.push_str(&snippet);
    out.push_str(&src[e..]);
    Some(out)
}

/// 删除某张图片：纯图片段落删掉后重建（最后一张则删整块）；混排段落只摘掉这张图的源码。
pub(super) fn delete_image_source(
    doc: &Document,
    block: usize,
    no: usize,
) -> Option<ImageSourceEdit> {
    let b = doc.blocks.get(block)?;
    if block_figure(b).is_some() {
        return (no == 0).then_some(ImageSourceEdit::Remove);
    }
    let src = b.source();
    if let Some(imgs) = paragraph_image_list(b) {
        if no >= imgs.len() {
            return None;
        }
        let rest: Vec<String> = imgs
            .iter()
            .enumerate()
            .filter(|(k, _)| *k != no)
            .map(|(k, (alt, url, w))| {
                let syntax = source_image_syntax(&src, k).unwrap_or(ImageSyntax::Markdown);
                image_snippet(alt, url, *w, syntax)
            })
            .collect();
        return Some(if rest.is_empty() {
            ImageSourceEdit::Remove
        } else {
            ImageSourceEdit::Replace(rest.join("\n"))
        });
    }
    let &(s, e) = image_token_spans(&src).get(no)?;
    let mut out = String::with_capacity(src.len());
    out.push_str(&src[..s]);
    out.push_str(&src[e..]);
    if out.trim().is_empty() {
        Some(ImageSourceEdit::Remove)
    } else {
        Some(ImageSourceEdit::Replace(out))
    }
}

/// 读取某张图片在文档里的原始源码片段（剪切 / 拷贝用，保留 Markdown 或 HTML 原语法）。
pub(super) fn image_source_token(doc: &Document, block: usize, no: usize) -> Option<String> {
    let b = doc.blocks.get(block)?;
    if block_figure(b).is_some() {
        return (no == 0).then(|| b.source().to_string());
    }
    let src = b.source();
    if let Some(imgs) = paragraph_image_list(b) {
        let (alt, url, w) = imgs.get(no)?.clone();
        let syntax = source_image_syntax(&src, no).unwrap_or(ImageSyntax::Markdown);
        return Some(image_snippet(&alt, &url, w, syntax));
    }
    let &(s, e) = image_token_spans(&src).get(no)?;
    Some(src[s..e].to_string())
}

/// 关闭请求是否需要先弹「有未保存的修改」确认框：
/// 用户已经选过「不保存」（force_quit）时直接放行。
pub(super) fn needs_exit_confirm(force_quit: bool, close_requested: bool, unsaved: usize) -> bool {
    !force_quit && close_requested && unsaved > 0
}

/// 是否为 Markd 支持的文档格式（`.md` / `.markdown`，大小写不敏感）。
pub(super) fn is_markdown_path(path: &std::path::Path) -> bool {
    path.extension()
        .map(|e| {
            let e = e.to_string_lossy();
            e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown")
        })
        .unwrap_or(false)
}

/// 拖入或打开非 Markdown 文件时统一给出的提示文案。
pub(super) const UNSUPPORTED_FILE_TIP: &str = "仅支持 .md 和 .markdown 格式的文件，其他格式不支持";

/// 保存路径统一补上 .md 扩展名。
pub(super) fn with_md_ext(path: PathBuf) -> PathBuf {
    if is_markdown_path(&path) {
        return path;
    }
    let mut p = path;
    p.set_extension("md");
    p
}

pub(super) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
