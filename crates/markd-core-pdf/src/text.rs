//! 行内排版：parley 负责 shaping/字体回退/双向/UAX#14 换行；
//! 行内公式、化学式、emoji、图片以 `InlineBox` 占位，输出仍是统一的 LayoutTree 原语。

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;

use parley::{
    Alignment, AlignmentOptions, FontFamily, FontStyle, FontWeight, InlineBox, InlineBoxKind,
    LayoutContext, LineHeight, PositionedLayoutItem, StyleProperty,
};

use crate::font::FontTable;
use crate::style::{AlignSpec, TextStyleSpec};
use crate::tree::{
    DrawPrim, FillRect, FontKey, Point, Rect, Rgba, StrokeLine, TextContent, TextRun,
};

#[derive(Clone, Debug)]
pub enum Piece {
    Text {
        text: String,
        style: TextStyleSpec,
    },
    /// 行内原子（公式/emoji/图片/脚注徽标），prims 使用相对左上角坐标。
    Atom {
        width: f32,
        height: f32,
        ascender: f32,
        prims: Vec<DrawPrim>,
        description: String,
    },
}

#[derive(Clone, Debug, Default)]
pub struct LineBox {
    pub height: f32,
    pub ascender: f32,
    pub width: f32,
    pub prims: Vec<DrawPrim>,
}

#[derive(Clone, Debug)]
pub struct RichTextLayout {
    pub lines: Vec<LineBox>,
    pub width: f32,
    pub height: f32,
}

pub struct TextEngine<'a> {
    pub fcx: &'a mut parley::FontContext,
    pub lcx: &'a mut LayoutContext<()>,
    pub fonts: &'a FontTable,
    /// parley FontData 指针 → FontKey 的缓存（同一次导出内有效）。
    pub font_cache: HashMap<(usize, usize, u32), FontKey>,
}

impl<'a> TextEngine<'a> {
    pub fn new(
        fcx: &'a mut parley::FontContext,
        lcx: &'a mut LayoutContext<()>,
        fonts: &'a FontTable,
    ) -> Self {
        Self {
            fcx,
            lcx,
            fonts,
            font_cache: HashMap::new(),
        }
    }

    fn resolve_font_key(&mut self, data: &parley::FontData, index_hint: u32) -> Option<FontKey> {
        let bytes: &[u8] = data.data.as_ref();
        let cache_key = (bytes.as_ptr() as usize, bytes.len(), index_hint);
        if let Some(k) = self.font_cache.get(&cache_key) {
            return Some(*k);
        }
        let found = self.fonts.entries.iter().position(|e| {
            (e.index == index_hint || index_hint == 0) && e.bytes.as_slice() == bytes
        })?;
        self.font_cache.insert(cache_key, found);
        Some(found)
    }

    /// 把一组行内片段排成多行。`max_width` 是可用宽度（pt）。
    pub fn layout_pieces(
        &mut self,
        pieces: &[Piece],
        max_width: f32,
        line_height: f32,
        align: AlignSpec,
        first_line_indent: f32,
        wrap: bool,
    ) -> RichTextLayout {
        if pieces.is_empty() {
            return RichTextLayout {
                lines: vec![],
                width: 0.0,
                height: 0.0,
            };
        }
        // 1. 组装文本 + 字节区间 + inline boxes。
        let mut text = String::new();
        let mut runs: Vec<(Range<usize>, TextStyleSpec)> = Vec::new();
        let mut boxes: Vec<(u64, InlineBox)> = Vec::new();
        let mut atom_index: HashMap<u64, usize> = HashMap::new();
        let mut pieces_iter: Vec<&Piece> = pieces.iter().collect();

        for (pi, piece) in pieces_iter.drain(..).enumerate() {
            match piece {
                Piece::Text { text: s, style } => {
                    if s.is_empty() {
                        continue;
                    }
                    // 去掉可能来自 AST 的 \u{FFFC}，它被我们保留作原子占位符。
                    let clean = s.replace('\u{FFFC}', "");
                    if clean.is_empty() {
                        continue;
                    }
                    let start = text.len();
                    text.push_str(&clean);
                    let end = text.len();
                    runs.push((start..end, style.clone()));
                }
                Piece::Atom {
                    width,
                    height,
                    prims: _,
                    ..
                } => {
                    let start = text.len();
                    // ZWSP 零宽占位，真正的宽度由 InlineBox 提供。
                    text.push('\u{200B}');
                    let end = text.len();
                    // 占位符不给可见样式，防止任何字体绘制它。
                    let base_style = TextStyleSpec::new(
                        crate::style::FamilyRole::Proportional,
                        1.0,
                        Rgba::rgba(0, 0, 0, 0),
                    );
                    runs.push((start..end, base_style));
                    let id = pi as u64;
                    atom_index.insert(id, pi);
                    boxes.push((
                        id,
                        InlineBox {
                            id,
                            kind: InlineBoxKind::InFlow,
                            index: start,
                            width: (*width).max(0.0),
                            height: (*height).max(0.0),
                        },
                    ));
                }
            }
            let _ = pi;
        }

        if text.is_empty() {
            return RichTextLayout {
                lines: vec![],
                width: 0.0,
                height: 0.0,
            };
        }

        // 2. 构建 parley 布局。
        let mut layout = {
            let mut builder = self.lcx.ranged_builder(self.fcx, &text, 1.0, true);
            for (range, style) in &runs {
                let src = self.fonts.source_for(&style.family);
                builder.push(
                    StyleProperty::FontFamily(FontFamily::Source(Cow::Owned(src))),
                    range.clone(),
                );
                builder.push(StyleProperty::FontSize(style.size.max(0.1)), range.clone());
                builder.push(
                    StyleProperty::FontWeight(if style.bold {
                        FontWeight::BOLD
                    } else {
                        FontWeight::NORMAL
                    }),
                    range.clone(),
                );
                builder.push(
                    StyleProperty::FontStyle(if style.italic {
                        FontStyle::Italic
                    } else {
                        FontStyle::Normal
                    }),
                    range.clone(),
                );
                builder.push(
                    StyleProperty::LineHeight(LineHeight::FontSizeRelative(line_height.max(1.0))),
                    range.clone(),
                );
                builder.push(
                    StyleProperty::LetterSpacing(style.letter_spacing),
                    range.clone(),
                );
                builder.push(StyleProperty::Underline(false), range.clone());
                builder.push(StyleProperty::Strikethrough(false), range.clone());
            }
            for (_, bx) in boxes {
                builder.push_inline_box(bx);
            }
            builder.build(&text)
        };

        // 第一行缩进：可用宽度按第一行单独扣减不破坏后续行；简化掉首行缩进时
        // 我们在输出阶段整体平移首行，换行宽度统一扣减 indent（与参考编辑器近似）。
        let avail = if wrap {
            (max_width - first_line_indent).max(8.0)
        } else {
            f32::INFINITY
        };
        layout.break_all_lines(Some(avail));
        let alignment = match align {
            AlignSpec::Left => Alignment::Start,
            AlignSpec::Center => Alignment::Center,
            AlignSpec::Right => Alignment::End,
        };
        layout.align(alignment, AlignmentOptions::default());

        // 3. 把 parley 行转换为 DrawPrim。
        let mut out_lines: Vec<LineBox> = Vec::new();
        for (li, line) in layout.lines().enumerate() {
            let metrics = *line.metrics();
            let line_h = metrics.line_height.max(1.0);
            let indent = if li == 0 { first_line_indent } else { 0.0 };
            let mut prims: Vec<DrawPrim> = Vec::new();
            let mut max_x = 0.0f32;
            // parley 的 `baseline` 是相对整个 layout 顶部的累计坐标；FlowLine 是逐行独立堆叠的，
            // 必须减去本行顶坐标，否则第二行起基线逐行下移、压到后续块下面。
            let baseline_y = metrics.baseline - metrics.block_min_coord;

            for item in line.items() {
                match item {
                    PositionedLayoutItem::GlyphRun(run) => {
                        // parley 只按影响排版的样式分组，颜色/下划线/删除线/高亮/链接等样式会被
                        // 合并进同一个 GlyphRun；这里按我们的样式分段重新切分，避免把链接色/
                        // 下划线/高亮扩散到后面整段文字。
                        let run_obj = run.run();
                        let Some(target_style) = run.glyphs().next().map(|g| g.style_index())
                        else {
                            continue;
                        };
                        let font_index = run_obj.font().index;
                        let font_key = self
                            .resolve_font_key(run_obj.font(), font_index)
                            .unwrap_or_else(|| self.fallback_font_key());
                        let size = run_obj.font_size();
                        let run_x0 = run.offset() - 0.05;
                        let run_x1 = run.offset() + run.advance() + 0.05;
                        // 收集本 GlyphRun 覆盖的 cluster：字节区间 + 行内绝对 x + 宽度。
                        let mut clusters: Vec<(usize, usize, f32, f32)> = Vec::new();
                        for cluster in run_obj.visual_clusters() {
                            let Some(first_glyph) = cluster.glyphs().next() else {
                                continue;
                            };
                            if first_glyph.style_index() != target_style {
                                continue;
                            }
                            let x = cluster.visual_offset().unwrap_or(0.0);
                            if x + 0.05 < run_x0 || x - 0.05 > run_x1 {
                                continue;
                            }
                            let r = cluster.text_range();
                            clusters.push((r.start, r.end, x, cluster.advance()));
                        }
                        clusters.sort_by(|a, b| {
                            a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal)
                        });

                        let mut ci = 0usize;
                        while ci < clusters.len() {
                            let (g_start, mut g_end, g_x, mut g_adv) = clusters[ci];
                            let Some(style_idx) = style_index_at(&runs, g_start) else {
                                ci += 1;
                                continue;
                            };
                            let style_base = runs[style_idx].1.clone();
                            let mut cj = ci + 1;
                            while cj < clusters.len() {
                                let (s2, e2, _x2, adv2) = clusters[cj];
                                if s2 != g_end {
                                    break;
                                }
                                if style_index_at(&runs, s2) != Some(style_idx) {
                                    break;
                                }
                                g_end = e2;
                                g_adv += adv2;
                                cj += 1;
                            }
                            ci = cj;
                            let raw = text.get(g_start..g_end).unwrap_or("");
                            let visible: String = raw
                                .chars()
                                .filter(|c| {
                                    *c != '\u{200B}' && *c != '\n' && *c != '\r' && *c != '\u{FFFC}'
                                })
                                .collect();
                            let x = g_x + indent;
                            max_x = max_x.max(x + g_adv);
                            let style = &style_base;
                            if let Some(bg) = style
                                .highlight
                                .or_else(|| style.background)
                                .filter(|c| !c.is_transparent())
                            {
                                prims.push(DrawPrim::FillRect(FillRect {
                                    rect: Rect::new(
                                        x - 2.0,
                                        (baseline_y - size * 0.92).max(0.0),
                                        g_adv.max(1.0) + 4.0,
                                        size * 1.22,
                                    ),
                                    color: bg,
                                    radius: 1.5,
                                    stroke: None,
                                }));
                            }
                            if !visible.trim().is_empty() {
                                let origin =
                                    Point::new(x, baseline_y + style.baseline_shift * size);
                                prims.push(DrawPrim::TextRun(TextRun {
                                    font: font_key,
                                    size,
                                    color: style.color,
                                    origin,
                                    content: TextContent::Literal(visible),
                                    underline: style.underline,
                                    strike: style.strike,
                                    letter_spacing: style.letter_spacing,
                                    link: style.link.clone(),
                                }));
                            }
                            if style.underline {
                                let ucolor = style.underline_color.unwrap_or(style.color);
                                prims.push(DrawPrim::StrokeLine(StrokeLine {
                                    from: Point::new(x, baseline_y + size * 0.14),
                                    to: Point::new(x + g_adv, baseline_y + size * 0.14),
                                    color: ucolor,
                                    width: (size * 0.06).max(0.6),
                                    dash: vec![],
                                }));
                            }
                            if style.strike {
                                prims.push(DrawPrim::StrokeLine(StrokeLine {
                                    from: Point::new(x, baseline_y - size * 0.3),
                                    to: Point::new(x + g_adv, baseline_y - size * 0.3),
                                    color: style.color,
                                    width: (size * 0.06).max(0.6),
                                    dash: vec![],
                                }));
                            }
                        }
                    }
                    PositionedLayoutItem::InlineBox(bx) => {
                        let Some(&pi) = atom_index.get(&bx.id) else {
                            continue;
                        };
                        let Some(Piece::Atom {
                            width,
                            height,
                            ascender,
                            prims: atom_prims,
                            ..
                        }) = pieces.get(pi)
                        else {
                            continue;
                        };
                        let x = bx.x + indent;
                        let y = baseline_y - *ascender;
                        // 原子盒垂直居中兜底，若 ascender 未给出时也保持合理落点。
                        let _ = height;
                        let _ = bx.height;
                        max_x = max_x.max(x + *width);
                        for p in atom_prims {
                            prims.push(p.shifted(x, y));
                        }
                    }
                }
            }

            if prims.is_empty() && line.text_range().is_empty() {
                continue;
            }
            let asc = if line_h > 0.0 {
                metrics.baseline.max(line_h * 0.8)
            } else {
                metrics.baseline
            };
            out_lines.push(LineBox {
                height: line_h.max(1.0),
                ascender: asc,
                width: max_x,
                prims,
            });
        }

        let total_h: f32 = out_lines.iter().map(|l| l.height).sum();
        let max_w = out_lines.iter().map(|l| l.width).fold(0.0f32, f32::max);
        RichTextLayout {
            lines: out_lines,
            width: max_w,
            height: total_h,
        }
    }

    fn fallback_font_key(&self) -> FontKey {
        self.fonts
            .entries
            .iter()
            .position(|e| e.egui_key.contains("puhuiti") || e.egui_key.contains("pingfang"))
            .unwrap_or(0)
    }
}

fn style_index_at(runs: &[(Range<usize>, TextStyleSpec)], byte: usize) -> Option<usize> {
    runs.iter()
        .position(|(r, _)| r.contains(&byte))
        .or_else(|| runs.iter().rposition(|(r, _)| r.start <= byte))
}
