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
            if gt - i <= 2048 {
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
    let (alt, url, _) = content.iter().filter_map(|i| match i {
        crate::ast::Inline::Image { alt, url, width } => {
            Some((alt.clone(), url.clone(), *width))
        }
        _ => None,
    }).nth(no)?;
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

/// 保存路径统一补上 .md 扩展名。
pub(super) fn with_md_ext(path: PathBuf) -> PathBuf {
    let has_ext = path
        .extension()
        .map(|e| {
            let e = e.to_string_lossy().to_lowercase();
            e == "md" || e == "markdown"
        })
        .unwrap_or(false);
    if has_ext {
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
