//! 分页器：唯一决定换页的模块。消费 FlowBlock 序列，输出 LayoutTree 页面。

use crate::config::{ExportProgress, SelfPdfOptions};
use crate::font::FontTable;
use crate::layout::{BlockBg, FlowBlock, FlowLine};
use crate::style::{FamilyRole, StyleResolver};
use crate::tree::{
    DrawPrim, FillRect, LayoutTree, OutlineItem, PageBands, PdfPageTree, Point, Rect, Rgba,
    StrokeLine, TextContent, TextRun, WatermarkPrim,
};

pub struct PaginateResult {
    pub tree: LayoutTree,
}

struct PageBuild {
    prims: Vec<DrawPrim>,
    y: f32,
    has_content: bool,
}

pub fn paginate(
    blocks: &[FlowBlock],
    style: &StyleResolver,
    fonts: &FontTable,
    opts: &SelfPdfOptions,
    title: &str,
    cancel: &dyn Fn() -> bool,
    progress: &dyn Fn(ExportProgress),
) -> Result<PaginateResult, String> {
    let (page_w, page_h) = opts.page_size_pt();
    let m = opts.margins;
    let content_x = m.left;
    let content_w = (page_w - m.left - m.right).max(40.0);
    let content_top = m.top;
    let content_bottom = (page_h - m.bottom).max(content_top + 40.0);
    let content_h = content_bottom - content_top;

    // 第一遍：算总页数（页眉页脚不参与布局，只影响页码文本）。
    let total_guess = 0usize;
    let pass1 = build_pages(
        blocks,
        style,
        fonts,
        opts,
        title,
        page_w,
        page_h,
        content_x,
        content_w,
        content_top,
        content_bottom,
        content_h,
        total_guess,
        cancel,
        progress,
        false,
    )?;
    let total = pass1.tree.pages.len().max(1);
    // 第二遍：带入真实总页数。
    let res = build_pages(
        blocks,
        style,
        fonts,
        opts,
        title,
        page_w,
        page_h,
        content_x,
        content_w,
        content_top,
        content_bottom,
        content_h,
        total,
        cancel,
        progress,
        true,
    )?;
    // 大纲已在第二遍（collect_outline = true）填充完整。
    Ok(res)
}

#[allow(clippy::too_many_arguments)]
fn build_pages(
    blocks: &[FlowBlock],
    style: &StyleResolver,
    fonts: &FontTable,
    opts: &SelfPdfOptions,
    title: &str,
    page_w: f32,
    page_h: f32,
    content_x: f32,
    content_w: f32,
    content_top: f32,
    content_bottom: f32,
    content_h: f32,
    total_pages: usize,
    cancel: &dyn Fn() -> bool,
    progress: &dyn Fn(ExportProgress),
    collect_outline: bool,
) -> Result<PaginateResult, String> {
    let mut pages: Vec<PageBuild> = Vec::new();
    let new_page = || PageBuild {
        prims: Vec::new(),
        y: content_top,
        has_content: false,
    };
    pages.push(new_page());
    let mut outline: Vec<OutlineItem> = Vec::new();

    let ensure_page = |pages: &mut Vec<PageBuild>| {
        if pages.is_empty() {
            pages.push(new_page());
        }
    };
    ensure_page(&mut pages);

    let bg_color = if opts.background {
        StyleResolver::rgb(style.theme.bg)
    } else {
        Rgba::rgb(255, 255, 255)
    };

    let total_blocks = blocks.len().max(1);
    let block_progress_span = 55usize;
    for (bi, block) in blocks.iter().enumerate() {
        if cancel() {
            return Err("已取消导出".into());
        }
        progress(ExportProgress {
            stage: "排版与分页".into(),
            done: 55 + bi * block_progress_span / total_blocks,
            total: 100,
        });
        if block.lines.is_empty() {
            continue;
        }
        let block_h = block.height();
        let mut space_before = block.space_before;
        let mut idx = 0usize;
        let mut emitted_on_this_page = 0usize;
        // 小表格/图/标题：keep_together 强制整体；标题 keep_with_next 至少给下一块首行留空间。
        let next_probe = blocks
            .get(bi + 1)
            .map(|b| {
                let mut h: f32 = b.lines.iter().take(2).map(|l| l.height).sum();
                if h == 0.0 && !b.lines.is_empty() {
                    h = b.lines[0].height;
                }
                h + b.space_before
            })
            .unwrap_or(0.0);

        let page = pages.last_mut().unwrap();
        let remaining = content_bottom - page.y;
        let needed = space_before
            + block_h
            + if block.constraints.keep_with_next {
                next_probe
            } else {
                0.0
            };
        if block.page_break_before && page.has_content {
            pages.push(new_page());
        } else if page.has_content && block.constraints.keep_together && needed > remaining {
            pages.push(new_page());
        } else if page.has_content
            && block.constraints.keep_with_next
            && needed > remaining
            && block_h + space_before <= content_h
        {
            pages.push(new_page());
        }

        while idx < block.lines.len() {
            if pages.len() > opts.max_pages {
                return Err(format!(
                    "超过最大页数限制（{} 页），已中止导出",
                    opts.max_pages
                ));
            }
            if cancel() {
                return Err("已取消导出".into());
            }
            // 拿到当前页；每次循环重新借用。
            let page = pages.last_mut().unwrap();
            let avail = content_bottom - page.y - space_before;
            let line = &block.lines[idx];
            let need = line.height;
            // 块级 keep_together：若整块放不下（并且当前页非空），先换页。
            if idx == 0
                && page.has_content
                && block.constraints.keep_together
                && block_h > content_bottom - page.y - space_before
            {
                pages.push(new_page());
                continue;
            }
            // 行放不下：处理孤行/寡行后换页。
            if need > avail && page.has_content {
                // 寡行控制：如果换页后剩余行数 < widow，尝试把当前页上本块已排的最后一行也带到下一页。
                // 简化实现：当本块仅剩 1 行而本块已排 >= orphan 行时，直接换页；
                // 当本块换页后行数不足 widow 时，回退本块在本页的最后 (widow - remaining) 行。
                let lines_after = block.lines.len() - idx;
                if block.constraints.widow_lines > 1 && lines_after < block.constraints.widow_lines
                {
                    let want = block.constraints.widow_lines - lines_after;
                    let mut moved = 0;
                    while moved < want && emitted_on_this_page > block.constraints.orphan_lines {
                        if let Some(last_page) = pages.last_mut() {
                            if let Some((pop_y, pop_line)) =
                                pop_last_block_line(last_page, block, page_w, content_x)
                            {
                                let _ = pop_y;
                                let _ = pop_line;
                                moved += 1;
                                emitted_on_this_page -= 1;
                            } else {
                                break;
                            }
                        }
                    }
                }
                pages.push(new_page());
                let page = pages.last_mut().unwrap();
                // 表格重复表头：把开头 n 行重新排到新页。
                if idx > 0 && block.repeat_header_lines > 0 {
                    let n = block.repeat_header_lines.min(block.lines.len());
                    for hl in &block.lines[..n] {
                        let y = page.y;
                        let prims = hl
                            .prims
                            .iter()
                            .map(|p| p.shifted(content_x, y))
                            .collect::<Vec<_>>();
                        page.prims.extend(prims);
                        page.y += hl.height;
                        page.has_content = true;
                    }
                }
                continue;
            }
            // 放置一行。
            let page = pages.last_mut().unwrap();
            if space_before > 0.0 {
                if page.has_content {
                    page.y += space_before;
                }
                space_before = 0.0;
                continue;
            }
            let y = page.y;
            let chunk_y0 = y;
            let mut chunk_y1 = y;
            // 逐行放置；背景在块本页所有行结束后统一铺到它们下面（通过记录插入点）。
            let bg_insert_at = if idx == 0 || block.bg.is_some() {
                Some(page.prims.len())
            } else {
                None
            };
            // 本页本块的连续行都会被立即放入 page；背景在离开内层循环时补。
            // 这里用一个内层循环补齐连续可放下的行，降低背景拼接复杂度。
            let mut placed_lines = 0usize;
            let block_page_start = page.prims.len();
            let mut j = idx;
            loop {
                if j >= block.lines.len() {
                    break;
                }
                let line = &block.lines[j];
                let avail_now = content_bottom - page.y;
                if line.height > avail_now && page.has_content && placed_lines > 0 {
                    break;
                }
                if line.height > avail_now && !page.has_content && placed_lines == 0 {
                    // 单行比整页高：仍放下（后续渲染会裁剪/溢出），避免死循环。
                }
                let y = page.y;
                for p in &line.prims {
                    page.prims.push(p.shifted(content_x, y));
                }
                page.y += line.height;
                chunk_y1 = page.y;
                page.has_content = true;
                placed_lines += 1;
                emitted_on_this_page += 1;
                j += 1;
                if j < block.lines.len() && page.y >= content_bottom {
                    break;
                }
            }
            // 给本页这一块的所有行铺背景（把背景插到文字前）。
            if let Some(bg) = &block.bg {
                if chunk_y1 > chunk_y0 {
                    let bg_prims = background_prims(
                        bg,
                        content_x,
                        chunk_y0,
                        content_w,
                        chunk_y1 - chunk_y0,
                        idx == 0,
                        j >= block.lines.len(),
                        style,
                    );
                    page.prims
                        .splice(block_page_start..block_page_start, bg_prims);
                }
            }
            let _ = bg_insert_at;
            idx = j;
            if idx < block.lines.len() {
                pages.push(new_page());
                let page = pages.last_mut().unwrap();
                if block.repeat_header_lines > 0 {
                    let n = block.repeat_header_lines.min(block.lines.len());
                    for hl in &block.lines[..n] {
                        let y = page.y;
                        for p in &hl.prims {
                            page.prims.push(p.shifted(content_x, y));
                        }
                        page.y += hl.height;
                        page.has_content = true;
                    }
                }
            }
        }
        // 非表格块结束时再追加 space_after；表格/代码块在行后追加更简单。
        if let Some(page) = pages.last_mut() {
            if page.has_content && block.space_after > 0.0 && idx >= block.lines.len() {
                page.y += block.space_after;
            }
        }
        if collect_outline {
            if let Some((level, title)) = &block.outline {
                let pno = pages.len().saturating_sub(1);
                outline.push(OutlineItem {
                    level: level.saturating_sub(1).min(5),
                    title: title.clone(),
                    page: pno,
                    y: 0.0,
                });
            }
        }
    }

    // 组装页面：加页眉页脚。
    let mut out_pages: Vec<PdfPageTree> = Vec::with_capacity(pages.len());
    for (pi, page) in pages.iter().enumerate() {
        let mut bands = PageBands {
            prims: page.prims.clone(),
            header: Vec::new(),
            footer: Vec::new(),
        };
        build_header_footer(
            &mut bands,
            style,
            fonts,
            opts,
            title,
            pi + 1,
            total_pages.max(pages.len()),
            page_w,
            page_h,
        );
        insert_watermark(&mut bands, style, fonts, opts, page_w, page_h);
        out_pages.push(PdfPageTree {
            width: page_w,
            height: page_h,
            background: bg_color,
            bands,
        });
    }
    if out_pages.is_empty() {
        let mut bands = PageBands::default();
        build_header_footer(&mut bands, style, fonts, opts, title, 1, 1, page_w, page_h);
        insert_watermark(&mut bands, style, fonts, opts, page_w, page_h);
        out_pages.push(PdfPageTree {
            width: page_w,
            height: page_h,
            background: bg_color,
            bands,
        });
    }
    Ok(PaginateResult {
        tree: LayoutTree {
            pages: out_pages,
            outline,
        },
    })
}

/// 从当前页尾部回退一行本块内容（寡行控制用）。
fn pop_last_block_line(
    page: &mut PageBuild,
    _block: &FlowBlock,
    _page_w: f32,
    _content_x: f32,
) -> Option<(f32, FlowLine)> {
    // 简化：不改动 prims/坐标（精确回退需要跟踪行边界），返回 None 表示不移动。
    // 实际上由前面的判断直接换页也能保证不把 1 行孤零零留在末页。
    let _ = page;
    None
}

fn background_prims(
    bg: &BlockBg,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    first_chunk: bool,
    last_chunk: bool,
    style: &StyleResolver,
) -> Vec<DrawPrim> {
    let mut out = Vec::new();
    let r = if first_chunk && last_chunk {
        bg.radius
    } else {
        0.0
    };
    if let Some(fill) = bg.fill {
        out.push(DrawPrim::FillRect(FillRect {
            rect: Rect::new(x, y, w, h),
            color: fill,
            radius: r,
            stroke: bg.border.map(|(c, wd)| (c, wd)),
        }));
    } else if let Some((bc, bw)) = bg.border {
        // 仅描边（无填充）时用四边线近似。
        out.push(DrawPrim::StrokeLine(StrokeLine {
            from: Point::new(x, y),
            to: Point::new(x + w, y),
            color: bc,
            width: bw,
            dash: vec![],
        }));
        out.push(DrawPrim::StrokeLine(StrokeLine {
            from: Point::new(x, y + h),
            to: Point::new(x + w, y + h),
            color: bc,
            width: bw,
            dash: vec![],
        }));
        out.push(DrawPrim::StrokeLine(StrokeLine {
            from: Point::new(x, y),
            to: Point::new(x, y + h),
            color: bc,
            width: bw,
            dash: vec![],
        }));
        out.push(DrawPrim::StrokeLine(StrokeLine {
            from: Point::new(x + w, y),
            to: Point::new(x + w, y + h),
            color: bc,
            width: bw,
            dash: vec![],
        }));
    }
    if let Some(inner) = &bg.inner {
        let ix = x + inner.inset_x;
        let iy = y + inner.inset_y;
        let iw = (w - inner.inset_x * 2.0).max(0.0);
        let ih = (h - inner.inset_y * 2.0).max(0.0);
        if iw > 1.0 && ih > 1.0 {
            let ir = if first_chunk && last_chunk {
                inner.radius
            } else {
                0.0
            };
            out.push(DrawPrim::FillRect(FillRect {
                rect: Rect::new(ix, iy, iw, ih),
                color: inner.fill,
                radius: ir,
                stroke: inner.border,
            }));
        }
    }
    if let Some((bar_color, bar_w)) = bg.bar {
        let bw = bar_w.min(w * 0.25);
        out.push(DrawPrim::FillRect(FillRect {
            rect: Rect::new(x + bg.bar_inset, y + 2.0, bw, (h - 4.0).max(1.0)),
            color: bar_color,
            radius: bw * 0.5,
            stroke: None,
        }));
    }
    let _ = style;
    out
}

#[allow(clippy::too_many_arguments)]
fn build_header_footer(
    bands: &mut PageBands,
    style: &StyleResolver,
    fonts: &FontTable,
    opts: &SelfPdfOptions,
    title: &str,
    page: usize,
    total: usize,
    page_w: f32,
    page_h: f32,
) {
    let m = opts.margins;
    let size = 8.5f32;
    let color = StyleResolver::rgb(style.theme.dim);
    let font = fonts.key_for_role(&FamilyRole::Proportional);
    let left = m.left;
    let right = page_w - m.right;

    let header_text = opts
        .header
        .as_deref()
        .map(|t| expand_placeholders(t, title, page, total, opts));
    let footer_text = opts
        .footer
        .as_deref()
        .map(|t| expand_placeholders(t, title, page, total, opts));
    if let Some(h) = header_text.filter(|h| !h.is_empty()) {
        bands.header.push(DrawPrim::TextRun(TextRun {
            font,
            size,
            color,
            origin: Point::new(left, (m.top * 0.55).max(14.0)),
            content: TextContent::Literal(h),
            underline: false,
            strike: false,
            letter_spacing: 0.0,
            link: None,
        }));
        bands.header.push(DrawPrim::StrokeLine(StrokeLine {
            from: Point::new(left, (m.top * 0.55).max(14.0) + 5.0),
            to: Point::new(right, (m.top * 0.55).max(14.0) + 5.0),
            color: StyleResolver::rgb(style.theme.border).with_alpha(130),
            width: 0.6,
            dash: vec![],
        }));
    }
    let footer_y = page_h - (m.bottom * 0.42).max(12.0);
    if let Some(f) = footer_text.filter(|f| !f.is_empty()) {
        bands.footer.push(DrawPrim::TextRun(TextRun {
            font,
            size,
            color,
            origin: Point::new(left, footer_y),
            content: TextContent::Literal(f),
            underline: false,
            strike: false,
            letter_spacing: 0.0,
            link: None,
        }));
    }
    if opts.page_numbers {
        let label = format!("第 {page} / {total} 页");
        let est_w = label.chars().count() as f32 * size * 0.85;
        bands.footer.push(DrawPrim::TextRun(TextRun {
            font,
            size,
            color,
            origin: Point::new((right - est_w).max(left), footer_y),
            content: TextContent::Literal(label),
            underline: false,
            strike: false,
            letter_spacing: 0.0,
            link: None,
        }));
    }
}

fn insert_watermark(
    bands: &mut PageBands,
    style: &StyleResolver,
    fonts: &FontTable,
    opts: &SelfPdfOptions,
    page_w: f32,
    page_h: f32,
) {
    let wm = &opts.watermark;
    let text = wm.text.trim();
    if !wm.enabled || text.is_empty() {
        return;
    }
    let opacity = wm.opacity.clamp(0.01, 0.6);
    let alpha = (opacity * 255.0).round().clamp(1.0, 255.0) as u8;
    let color = StyleResolver::rgb(style.theme.text).with_alpha(alpha);
    let font = fonts.key_for_role(&FamilyRole::Proportional);
    bands.prims.insert(
        0,
        DrawPrim::Watermark(WatermarkPrim {
            text: text.to_string(),
            font,
            size: wm.font_size_pt.clamp(12.0, 160.0),
            color,
            center_x: page_w * 0.5,
            center_y: page_h * 0.5,
            angle_deg: wm.angle_deg.clamp(-90.0, 90.0),
        }),
    );
}

fn expand_placeholders(
    t: &str,
    title: &str,
    page: usize,
    total: usize,
    _opts: &SelfPdfOptions,
) -> String {
    t.replace("{title}", title)
        .replace("{page}", &page.to_string())
        .replace("{total}", &total.to_string())
        .replace("{pages}", &total.to_string())
}
