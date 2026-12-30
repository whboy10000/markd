//! 排版层：AST → FlowBlock（行单元 + 块级装饰 + Constraints）。
//! 所有坐标使用左上原点 pt；分页器消费 FlowBlock，本层不处理页面坐标。

use std::collections::HashMap;
use std::path::Path;

use markd_core::theme::Theme;
use markd_core_ast::ast::{self, Block, CalloutKind, DiagramKind, Inline, ListItem};
use parley::{FontContext, LayoutContext};

use crate::assets::AssetStore;
use crate::config::{ExportWarning, SelfPdfOptions};
use crate::extensions::{ExtensionInline, ExtensionRegistry};
use crate::font::FontTable;
use crate::raster;
use crate::style::{AlignSpec, FamilyRole, StyleResolver, TextStyleSpec};
use crate::text::{Piece, RichTextLayout, TextEngine};
use crate::tree::{
    Constraints, DrawPrim, FillRect, ImagePrim, LinkAnnot, Point, Rect, Rgba, StrokeLine,
    TextContent, TextRun, VectorPath,
};

#[derive(Clone)]
pub struct FlowLine {
    pub height: f32,
    /// 局部坐标：x 从块内容左缘起、y 从本行顶部起。
    pub prims: Vec<DrawPrim>,
}

#[derive(Clone)]
pub struct BlockBg {
    pub fill: Option<Rgba>,
    pub border: Option<(Rgba, f32)>,
    pub radius: f32,
    pub bar: Option<(Rgba, f32)>,
    pub bar_inset: f32,
    /// 可选的内层卡片底色（代码块的白卡/深色卡），与外层壳共用同一块背景范围。
    pub inner: Option<BlockInnerBg>,
}

#[derive(Clone)]
pub struct BlockInnerBg {
    pub fill: Rgba,
    pub border: Option<(Rgba, f32)>,
    pub radius: f32,
    pub inset_x: f32,
    pub inset_y: f32,
}

#[derive(Clone)]
pub struct FlowBlock {
    pub id: usize,
    pub lines: Vec<FlowLine>,
    pub width: f32,
    pub space_before: f32,
    pub space_after: f32,
    pub bg: Option<BlockBg>,
    pub constraints: Constraints,
    pub outline: Option<(u8, String)>,
    /// 表格重复表头：前 n 行在跨页时复制到新页顶部。
    pub repeat_header_lines: usize,
    pub page_break_before: bool,
}

impl FlowBlock {
    pub fn height(&self) -> f32 {
        self.lines.iter().map(|l| l.height).sum()
    }
}

pub struct LayoutEngine<'a> {
    pub style: &'a StyleResolver,
    pub fonts: &'a FontTable,
    pub fcx: &'a mut FontContext,
    pub lcx: &'a mut LayoutContext<()>,
    pub assets: &'a mut AssetStore,
    pub opts: &'a SelfPdfOptions,
    pub base_dir: Option<&'a Path>,
    pub registry: &'a ExtensionRegistry,
    pub warnings: &'a mut Vec<ExportWarning>,
    pub content_width: f32,
    pub content_height: f32,
    pub toc: Vec<(u8, String)>,
    pub emoji_cache: HashMap<String, (String, f32)>,
    pub keep_math_formula: bool,
}

impl<'a> LayoutEngine<'a> {
    pub fn layout_document(&mut self, blocks: &[Block]) -> Vec<FlowBlock> {
        let mut out: Vec<FlowBlock> = Vec::new();
        // 预扫描标题，供 TOC 使用。
        self.toc = blocks
            .iter()
            .filter_map(|b| b.heading())
            .map(|(lv, t)| (lv, t))
            .collect();
        for (idx, block) in blocks.iter().enumerate() {
            if let Some(ext) = self.registry.resolve_block(block) {
                let blk = self.layout_extension_block(idx, block, &ext);
                out.push(blk);
                continue;
            }
            match block {
                Block::Blank { .. } => {}
                Block::FrontMatter { .. } => {}
                Block::Heading { level, content, .. } => {
                    out.push(self.layout_heading(idx, *level, content));
                }
                Block::Paragraph { content, .. } => {
                    if let Some(img) = standalone_image(content) {
                        out.push(self.layout_image_block(
                            idx,
                            img.0,
                            img.1,
                            img.2,
                            None,
                            AlignSpec::Left,
                        ));
                    } else if let Some((url, label, kind)) = standalone_attachment(content) {
                        out.push(self.layout_file_card(idx, url, &label, kind));
                    } else {
                        out.push(self.layout_paragraph_block(idx, content, None));
                    }
                }
                Block::Div {
                    tag,
                    content,
                    source,
                } => {
                    if let Some(fig) = ast::figure_info(source.as_str()) {
                        out.push(self.layout_image_block(
                            idx,
                            &fig.url,
                            &fig.alt,
                            fig.width,
                            if fig.caption.is_empty() {
                                None
                            } else {
                                Some(&fig.caption)
                            },
                            fig.align.into(),
                        ));
                    } else if let Some(kind) = ast::callout_kind(tag) {
                        out.push(self.layout_callout(idx, kind, content));
                    } else {
                        out.push(self.layout_div(idx, tag, content));
                    }
                }
                Block::Quote { content, .. } => {
                    out.push(self.layout_quote(idx, content));
                }
                Block::List { items, .. } => {
                    out.push(self.layout_list(idx, items));
                }
                Block::Code { lang, code, .. } => {
                    out.push(self.layout_code(idx, lang, code));
                }
                Block::CodeGroup { items, .. } => {
                    out.push(self.layout_code_group(idx, items));
                }
                Block::Table {
                    caption,
                    head,
                    rows,
                    align,
                    ..
                } => {
                    out.push(self.layout_table(idx, caption, head, rows, align));
                }
                Block::LiveTable {
                    head, rows, align, ..
                } => {
                    out.push(self.layout_table(idx, "", head, rows, align));
                }
                Block::Rule { .. } => {
                    out.push(self.layout_rule(idx));
                }
                Block::Math { tex, .. } => {
                    out.push(self.layout_math(idx, tex));
                }
                Block::Diagram { kind, code, .. } => {
                    out.push(self.layout_diagram(idx, *kind, code));
                }
                Block::Footnote { id, content, .. } => {
                    out.push(self.layout_footnote(idx, id, content));
                }
                Block::Toc { .. } => {
                    out.push(self.layout_toc(idx));
                }
            }
        }
        out
    }

    fn space_pt(&self) -> f32 {
        self.style.block_spacing_pt().max(4.0)
    }

    fn layout_pieces(
        &mut self,
        pieces: &[Piece],
        width: f32,
        lh: f32,
        align: AlignSpec,
        indent: f32,
    ) -> RichTextLayout {
        let mut te = TextEngine::new(self.fcx, self.lcx, self.fonts);
        te.layout_pieces(pieces, width, lh, align, indent, true)
    }

    fn lines_from_layout(layout: RichTextLayout) -> Vec<FlowLine> {
        layout
            .lines
            .into_iter()
            .map(|l| FlowLine {
                height: l.height,
                prims: l.prims,
            })
            .collect()
    }

    fn pad_lines(lines: Vec<FlowLine>, pad: f32, top: f32, bottom: f32) -> Vec<FlowLine> {
        let mut out = Vec::new();
        if top > 0.0 {
            out.push(FlowLine {
                height: top,
                prims: vec![],
            });
        }
        for mut l in lines {
            for p in &mut l.prims {
                *p = p.shifted(pad, 0.0);
                let _ = p;
            }
            out.push(l);
        }
        if bottom > 0.0 {
            out.push(FlowLine {
                height: bottom,
                prims: vec![],
            });
        }
        out
    }

    fn layout_heading(&mut self, id: usize, level: u8, content: &[Inline]) -> FlowBlock {
        let (style, align, lh, before, after) = self.style.heading_style(level);
        let pieces = self.inline_pieces(content, &style);
        let outer_w = self.content_width;
        let layout = self.layout_pieces(&pieces, outer_w, lh, align, 0.0);
        let title = title_of_inlines(content);
        FlowBlock {
            id,
            lines: Self::lines_from_layout(layout),
            width: outer_w,
            space_before: before,
            space_after: after,
            bg: None,
            constraints: Constraints {
                keep_with_next: true,
                keep_together: true,
                ..Constraints::default()
            },
            outline: Some((level, title)),
            repeat_header_lines: 0,
            page_break_before: false,
        }
    }

    /// 文件 / 附件卡片：与编辑器 `attachment_of` 同口径，整段只有一个附件链接时
    /// 升成一张带类型徽标、文件名与大小来源的卡片，而不是普通链接文字。
    fn layout_file_card(
        &mut self,
        id: usize,
        url: &str,
        label: &str,
        kind: markd_core::attachment::Kind,
    ) -> FlowBlock {
        use markd_core::attachment;
        let theme = &self.style.theme;
        let body = self.style.body_style();
        let lh = self.style.body_lh();
        let pad = 10.0;
        let card_w = self.content_width.min(390.0).max(160.0);
        let card_x = ((self.content_width - card_w) * 0.5).max(0.0);
        let header_h = (lh * 0.82 + 12.0).max(22.0);
        let mut prims: Vec<DrawPrim> = Vec::new();
        prims.push(DrawPrim::FillRect(FillRect {
            rect: Rect::new(card_x, 0.0, card_w, 1.0),
            color: StyleResolver::rgb(theme.code_bg),
            radius: 5.0,
            stroke: Some((StyleResolver::rgb(theme.border), 0.7)),
        }));
        // 顶部条：与编辑器 code_header_frame 一致。
        prims.push(DrawPrim::FillRect(FillRect {
            rect: Rect::new(card_x, 0.0, card_w, header_h),
            color: StyleResolver::rgb(theme.code_header),
            radius: 5.0,
            stroke: Some((StyleResolver::rgb(theme.border), 0.7)),
        }));

        let mut header_style = body.clone();
        header_style.size = body.size * 0.9;
        let header_text = format!("附件 · {}", kind.label());
        let mut header_layout = self.layout_pieces(
            &[Piece::Text {
                text: header_text,
                style: header_style,
            }],
            card_w - pad * 2.0,
            1.25,
            AlignSpec::Left,
            0.0,
        );
        if let Some(line) = header_layout.lines.first_mut() {
            for p in &mut line.prims {
                *p = p.shifted(card_x + pad, (header_h - lh * 0.82) * 0.45);
            }
            prims.append(&mut line.prims);
        }

        let name = {
            let t = label.trim();
            if t.is_empty() {
                attachment::name_of(url)
            } else {
                t.to_string()
            }
        };
        let name = if name.is_empty() {
            url.to_string()
        } else {
            name
        };

        let located = self
            .base_dir
            .and_then(|dir| attachment::local_path(Some(dir), url))
            .and_then(|p| std::fs::metadata(&p).ok().map(|m| (p, m.len())));
        let status = match located {
            Some((_, bytes)) => format!(
                "{} · {} · 本地文件",
                kind.describe(),
                attachment::size_text(bytes)
            ),
            None => {
                if markd_core::image_host::is_remote(url) {
                    format!("{} · 远程文件", kind.describe())
                } else {
                    format!("{} · 找不到本地文件：{}", kind.describe(), url)
                }
            }
        };

        let badge = 33.0_f32;
        let row_y = header_h + pad;
        let body_h = (lh * 0.95 + lh * 0.78).max(badge) + pad;
        let card_h = row_y + body_h;
        // 卡片整体高度回填到底色矩形。
        if let Some(DrawPrim::FillRect(fill)) = prims.first_mut() {
            fill.rect.h = card_h;
        }
        let badge_x = card_x + pad;
        let badge_y = row_y;
        let bcol = attachment_kind_color(kind);
        prims.push(DrawPrim::FillRect(FillRect {
            rect: Rect::new(badge_x, badge_y, badge, badge),
            color: Rgba::rgb(bcol.0, bcol.1, bcol.2),
            radius: 4.5,
            stroke: None,
        }));
        let badge_label = kind.label().to_string();
        let mut badge_style = body.clone();
        badge_style.size = if badge_label.is_ascii() {
            body.size * 0.82
        } else {
            body.size * 0.72
        };
        badge_style.color = Rgba::rgb(0xff, 0xff, 0xff);
        let mut badge_layout = self.layout_pieces(
            &[Piece::Text {
                text: badge_label,
                style: badge_style,
            }],
            badge - 4.0,
            1.2,
            AlignSpec::Center,
            0.0,
        );
        if let Some(line) = badge_layout.lines.first_mut() {
            for p in &mut line.prims {
                *p = p.shifted(badge_x, badge_y + (badge - line.height) * 0.5);
            }
            prims.append(&mut line.prims);
        }

        let text_x = badge_x + badge + 10.0;
        let text_w = (card_x + card_w - pad - text_x).max(40.0);
        let mut name_style = body.clone();
        name_style.size = body.size;
        name_style.color = StyleResolver::rgb(theme.text);
        let name_lh = body.size * 1.32;
        let mut name_layout = self.layout_pieces(
            &[Piece::Text {
                text: name.clone(),
                style: name_style,
            }],
            text_w,
            1.32,
            AlignSpec::Left,
            0.0,
        );
        if let Some(line) = name_layout.lines.first_mut() {
            for p in &mut line.prims {
                *p = p.shifted(text_x, row_y);
            }
            prims.append(&mut line.prims);
        }
        let mut status_style = body.clone();
        status_style.size = body.size * 0.85;
        status_style.color = StyleResolver::rgb(theme.dim);
        let mut status_layout = self.layout_pieces(
            &[Piece::Text {
                text: status,
                style: status_style,
            }],
            text_w,
            1.4,
            AlignSpec::Left,
            0.0,
        );
        if let Some(line) = status_layout.lines.first_mut() {
            for p in &mut line.prims {
                *p = p.shifted(text_x, row_y + name_lh);
            }
            prims.append(&mut line.prims);
        }
        let href = match &located {
            Some((p, _)) => attachment::file_href(&p.to_string_lossy()),
            None => url.to_string(),
        };
        prims.push(DrawPrim::LinkAnnot(LinkAnnot {
            rect: Rect::new(card_x, 0.0, card_w, card_h),
            url: href,
        }));
        FlowBlock {
            id,
            lines: vec![FlowLine {
                height: card_h + 2.0,
                prims,
            }],
            width: self.content_width,
            space_before: 2.0,
            space_after: self.space_pt(),
            bg: None,
            constraints: Constraints {
                keep_together: true,
                ..Constraints::split_default()
            },
            outline: None,
            repeat_header_lines: 0,
            page_break_before: false,
        }
    }

    fn layout_paragraph_block(
        &mut self,
        id: usize,
        content: &[Inline],
        css_bg: Option<Rgba>,
    ) -> FlowBlock {
        let base = self.style.body_style();
        let pieces = self.inline_pieces(content, &base);
        let p = &self.style.config.paragraph;
        let indent = self.style.pt(p.indent * p.size);
        let w = self.content_width;
        let layout = self.layout_pieces(
            &pieces,
            w,
            self.style.body_lh(),
            align_from_paragraph(&self.style.config.paragraph),
            indent,
        );
        let bg = css_bg.map(|fill| BlockBg {
            fill: Some(fill),
            border: None,
            radius: 6.0,
            bar: None,
            bar_inset: 0.0,
            inner: None,
        });
        FlowBlock {
            id,
            lines: Self::lines_from_layout(layout),
            width: w,
            space_before: 0.0,
            space_after: self.space_pt(),
            bg,
            constraints: Constraints::split_default(),
            outline: None,
            repeat_header_lines: 0,
            page_break_before: false,
        }
    }

    fn layout_quote(&mut self, id: usize, content: &[Inline]) -> FlowBlock {
        let base = self.style.body_style();
        let pieces = self.inline_pieces(content, &base);
        let q = &self.style.theme;
        let pad = 10.0;
        let bar_w = q.quote_bar_width.max(2.0);
        let inner_w = (self.content_width - pad * 2.0 - bar_w).max(40.0);
        let layout =
            self.layout_pieces(&pieces, inner_w, self.style.body_lh(), AlignSpec::Left, 0.0);
        let lines = Self::pad_lines(Self::lines_from_layout(layout), pad + bar_w, pad, pad);
        let fill = StyleResolver::rgb(q.quote_bg);
        let bar_color = StyleResolver::rgb(q.quote_bar);
        FlowBlock {
            id,
            lines,
            width: self.content_width,
            space_before: 2.0,
            space_after: self.space_pt(),
            bg: Some(BlockBg {
                fill: Some(fill),
                border: None,
                radius: q.quote_radius.clamp(0.0, 18.0),
                bar: Some((bar_color, bar_w)),
                bar_inset: 0.0,
                inner: None,
            }),
            constraints: Constraints {
                keep_together: true,
                ..Constraints::split_default()
            },
            outline: None,
            repeat_header_lines: 0,
            page_break_before: false,
        }
    }

    fn layout_callout(&mut self, id: usize, kind: CalloutKind, content: &[Inline]) -> FlowBlock {
        let base = self.style.body_style();
        // 与编辑器 `split_callout_content` 同口径：首个 Strong 是自定义标题（其后可跟 Break），
        // 无显式标题时才回退到类型默认名；正文必须剥掉标题，避免标题重复出现。
        let (custom_title, body) = match content.first() {
            Some(Inline::Strong(title)) => {
                let rest = match content.get(1) {
                    Some(Inline::Break) => &content[2..],
                    _ => &content[1..],
                };
                (Some(title_of_inlines(title)), rest)
            }
            _ => (None, content),
        };
        let title_text = custom_title
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| kind.title().to_string());
        let pieces = self.inline_pieces(body, &base);
        let accent = callout_color(&self.style.theme, kind);
        let fill = accent.with_alpha(28);
        let pad = 11.0;
        let bar_w = 3.5;
        let inner_w = (self.content_width - pad * 2.0 - bar_w).max(40.0);
        let layout =
            self.layout_pieces(&pieces, inner_w, self.style.body_lh(), AlignSpec::Left, 0.0);
        let mut lines = Self::pad_lines(Self::lines_from_layout(layout), pad + bar_w, pad, pad);
        // 标题行（icon 圆点 + 标题文字）。
        let mut title_prims = Vec::new();
        title_prims.push(DrawPrim::VectorPath(VectorPath {
            contours: vec![circle_points(pad + 6.0, pad + base.size * 0.55, 5.5, 20)],
            fill: Some(accent),
            stroke: None,
            stroke_width: 0.0,
            closed: true,
        }));
        let title_font = self
            .fonts
            .key_for_role(&FamilyRole::Named("markd-bold".into()));
        title_prims.push(DrawPrim::TextRun(TextRun {
            font: title_font,
            size: base.size,
            color: accent,
            origin: Point::new(pad + bar_w + 16.0, pad + base.size * 0.95),
            content: TextContent::Literal(title_text),
            underline: false,
            strike: false,
            letter_spacing: 0.0,
            link: None,
        }));
        lines.insert(
            0,
            FlowLine {
                height: base.size * 1.45,
                prims: title_prims,
            },
        );
        FlowBlock {
            id,
            lines,
            width: self.content_width,
            space_before: 2.0,
            space_after: self.space_pt(),
            bg: Some(BlockBg {
                fill: Some(fill),
                border: Some((accent.with_alpha(80), 0.8)),
                radius: 9.0,
                bar: Some((accent, bar_w)),
                bar_inset: 0.0,
                inner: None,
            }),
            constraints: Constraints {
                keep_together: true,
                ..Constraints::split_default()
            },
            outline: None,
            repeat_header_lines: 0,
            page_break_before: false,
        }
    }

    fn layout_div(&mut self, id: usize, tag: &str, content: &[Inline]) -> FlowBlock {
        let base = self.style.body_style();
        let styled = self.style.apply_span_css(&base, tag);
        let css = markd_core_ast::html_style::style_of(tag, self.style.config.paragraph.size);
        let bg = css.background.map(|[r, g, b]| Rgba::rgb(r, g, b));
        let pad = css.padding_px.map(|p| self.style.pt(p)).unwrap_or(8.0);
        let pieces = self.inline_pieces(content, &styled);
        let inner_w = (self.content_width - pad * 2.0).max(40.0);
        let layout =
            self.layout_pieces(&pieces, inner_w, self.style.body_lh(), AlignSpec::Left, 0.0);
        let mut lines = Self::pad_lines(Self::lines_from_layout(layout), pad, pad, pad);
        // 若 tag 带标题属性 data-title，补一行粗体标题。
        if let Some(title) = markd_core_ast::html_style::tag_attr(tag, "data-title") {
            if !title.trim().is_empty() {
                let ts = TextStyleSpec {
                    bold: true,
                    ..base.clone()
                };
                let tpieces = vec![Piece::Text {
                    text: title,
                    style: ts.clone(),
                }];
                let tl = self.layout_pieces(
                    &tpieces,
                    inner_w,
                    self.style.body_lh(),
                    AlignSpec::Left,
                    0.0,
                );
                let mut tlines = Self::pad_lines(Self::lines_from_layout(tl), pad, pad, 0.0);
                lines.splice(0..0, tlines.drain(..));
            }
        }
        FlowBlock {
            id,
            lines,
            width: self.content_width,
            space_before: 2.0,
            space_after: self.space_pt(),
            bg: bg.map(|fill| BlockBg {
                fill: Some(fill),
                border: Some((StyleResolver::rgb(self.style.theme.border), 0.7)),
                radius: 8.0,
                bar: None,
                bar_inset: 0.0,
                inner: None,
            }),
            constraints: Constraints::split_default(),
            outline: None,
            repeat_header_lines: 0,
            page_break_before: false,
        }
    }

    fn layout_extension_block(
        &mut self,
        id: usize,
        block: &Block,
        ext: &crate::extensions::ExtensionSpec,
    ) -> FlowBlock {
        let content: &[Inline] = match block {
            Block::Div { content, .. } => content,
            _ => &[],
        };
        let mut base = self.style.body_style();
        if let Some(c) = ext.style.text {
            base.color = c;
        }
        let pieces = self.inline_pieces(content, &base);
        let pad = ext.style.padding.max(4.0);
        let inner_w = (self.content_width - pad * 2.0).max(40.0);
        let layout =
            self.layout_pieces(&pieces, inner_w, self.style.body_lh(), AlignSpec::Left, 0.0);
        let mut lines = Self::pad_lines(Self::lines_from_layout(layout), pad, pad, pad);
        // 模板头：FramedBlock / Figure / Grid / Tabular / CodeSurface 给出统一外框。
        if let Some(title) = ext
            .attrs
            .get("title")
            .or_else(|| ext.attrs.get("data-title"))
        {
            let ts = TextStyleSpec {
                bold: true,
                color: ext.style.accent.unwrap_or(base.color),
                ..base.clone()
            };
            let tl = self.layout_pieces(
                &[Piece::Text {
                    text: title.to_string(),
                    style: ts,
                }],
                inner_w,
                self.style.body_lh(),
                AlignSpec::Left,
                0.0,
            );
            let mut header = Self::pad_lines(Self::lines_from_layout(tl), pad, pad, 0.0);
            lines.splice(0..0, header.drain(..));
        }
        let fill = ext
            .style
            .fill
            .unwrap_or_else(|| StyleResolver::rgb(self.style.theme.panel));
        let border = ext
            .style
            .border
            .or_else(|| ext.style.accent)
            .unwrap_or_else(|| StyleResolver::rgb(self.style.theme.border));
        let mut cons = ext.constraints.clone();
        if cons.orphan_lines == 0 {
            cons.orphan_lines = 2;
        }
        if cons.widow_lines == 0 {
            cons.widow_lines = 2;
        }
        FlowBlock {
            id,
            lines,
            width: self.content_width,
            space_before: 2.0,
            space_after: self.space_pt(),
            bg: Some(BlockBg {
                fill: Some(fill),
                border: Some((border, ext.style.border_width.max(0.5))),
                radius: ext.style.radius,
                bar: ext.style.accent.map(|c| (c, 3.0)),
                bar_inset: 0.0,
                inner: None,
            }),
            constraints: cons,
            outline: None,
            repeat_header_lines: 0,
            page_break_before: false,
        }
    }

    fn layout_list(&mut self, id: usize, items: &[ListItem]) -> FlowBlock {
        let base = self.style.body_style();
        let mut lines: Vec<FlowLine> = Vec::new();
        let marker_scale = (self.style.config.list_style.marker_scale / 100.0).clamp(0.5, 2.0);
        for item in items {
            let level = item.indent.min(4);
            let indent_px = level as f32 * 22.0;
            let marker_w = 20.0;
            let content_x = 8.0 + indent_px + marker_w;
            let w = (self.content_width - content_x).max(40.0);
            let pieces = self.inline_pieces(&item.content, &base);
            let layout = self.layout_pieces(&pieces, w, self.style.body_lh(), AlignSpec::Left, 0.0);
            let mut item_lines = Self::lines_from_layout(layout);
            if item_lines.is_empty() {
                item_lines.push(FlowLine {
                    height: base.size * 1.3,
                    prims: vec![],
                });
            }
            // 标记/复选框画在第一行。
            let marker_color = self
                .style
                .config
                .list_style
                .marker_color
                .map(|c| Rgba::rgb(c[0], c[1], c[2]))
                .unwrap_or(base.color);
            let first_h = item_lines[0].height;
            let marker_x = 8.0 + indent_px;
            // 标记基线对齐首行正文的实际基线（来自首行文本 run 的 origin.y）。
            let baseline = item_lines[0]
                .prims
                .iter()
                .find_map(|p| match p {
                    DrawPrim::TextRun(t) => Some(t.origin.y),
                    _ => None,
                })
                .unwrap_or(first_h * 0.75);
            let mut marker_prims = Vec::new();
            if let Some(checked) = item.checked {
                let sz = base.size * 0.9;
                marker_prims.push(DrawPrim::FillRect(FillRect {
                    rect: Rect::new(marker_x, baseline - sz * 0.78, sz, sz),
                    color: if checked {
                        StyleResolver::rgb(self.style.theme.accent)
                    } else {
                        Rgba::rgba(0, 0, 0, 0)
                    },
                    radius: 2.5,
                    stroke: Some((
                        if checked {
                            StyleResolver::rgb(self.style.theme.accent)
                        } else {
                            StyleResolver::rgb(self.style.theme.border)
                        },
                        1.0,
                    )),
                }));
                if checked {
                    marker_prims.push(DrawPrim::VectorPath(VectorPath {
                        contours: vec![vec![
                            Point::new(marker_x + sz * 0.22, baseline - sz * 0.38),
                            Point::new(marker_x + sz * 0.43, baseline - sz * 0.18),
                            Point::new(marker_x + sz * 0.8, baseline - sz * 0.6),
                        ]],
                        fill: None,
                        stroke: Some(Rgba::rgb(255, 255, 255)),
                        stroke_width: 1.4,
                        closed: false,
                    }));
                }
            } else {
                let trimmed = item.marker.trim();
                let ordered = !trimmed.is_empty()
                    && (trimmed
                        .chars()
                        .next()
                        .map(|c| c.is_ascii_digit())
                        .unwrap_or(false)
                        || trimmed.ends_with('.'));
                if ordered {
                    let ms = base.size * marker_scale;
                    let font_key = self.fonts.key_for_role(&base.family);
                    marker_prims.push(DrawPrim::TextRun(TextRun {
                        font: font_key,
                        size: ms,
                        color: marker_color,
                        origin: Point::new(marker_x, baseline),
                        content: TextContent::Literal(trimmed.to_string()),
                        underline: false,
                        strike: false,
                        letter_spacing: 0.0,
                        link: None,
                    }));
                } else {
                    // 无序列表用矢量形状，避免特殊圆点字符在回退字体里变成豆腐块/误认成复选框。
                    let ms = base.size * marker_scale;
                    let cx = marker_x + 5.0;
                    let cy = baseline - ms * 0.32;
                    let r = ms * 0.2;
                    let contour: Vec<Point> = match level {
                        0 => circle_points_n(cx, cy, r, 18),
                        1 => circle_points_n(cx, cy, r, 18),
                        2 => vec![
                            Point::new(cx - r * 0.9, cy - r * 0.9),
                            Point::new(cx + r * 0.9, cy - r * 0.9),
                            Point::new(cx + r * 0.9, cy + r * 0.9),
                            Point::new(cx - r * 0.9, cy + r * 0.9),
                        ],
                        _ => vec![
                            Point::new(cx, cy - r),
                            Point::new(cx + r, cy),
                            Point::new(cx, cy + r),
                            Point::new(cx - r, cy),
                        ],
                    };
                    let (fill, stroke) = match level {
                        0 => (Some(marker_color), None),
                        1 => (None, Some((marker_color, 1.1))),
                        2 => (Some(marker_color), None),
                        _ => (Some(marker_color), None),
                    };
                    let closed = level != 3;
                    marker_prims.push(DrawPrim::VectorPath(VectorPath {
                        contours: vec![contour],
                        fill,
                        stroke: stroke.map(|(c, _)| c),
                        stroke_width: stroke.map(|(_, w)| w).unwrap_or(0.0),
                        closed,
                    }));
                }
            }
            for p in &mut item_lines[0].prims {
                *p = p.shifted(content_x, 0.0);
            }
            // 其余行给悬挂缩进。
            for line in item_lines.iter_mut().skip(1) {
                for p in &mut line.prims {
                    *p = p.shifted(content_x, 0.0);
                }
            }
            item_lines[0].prims.extend(marker_prims);
            lines.extend(item_lines);
        }
        FlowBlock {
            id,
            lines,
            width: self.content_width,
            space_before: 0.0,
            space_after: self.space_pt(),
            bg: None,
            constraints: Constraints::split_default(),
            outline: None,
            repeat_header_lines: 0,
            page_break_before: false,
        }
    }

    fn layout_code_group(&mut self, id: usize, items: &[ast::CodeGroupItem]) -> FlowBlock {
        let Some(first) = items.first() else {
            return FlowBlock {
                id,
                lines: vec![],
                width: self.content_width,
                space_before: 0.0,
                space_after: 0.0,
                bg: None,
                constraints: Constraints::default(),
                outline: None,
                repeat_header_lines: 0,
                page_break_before: false,
            };
        };
        let mut tabs: Vec<String> = items.iter().map(|i| i.lang.clone()).collect();
        if tabs.is_empty() {
            tabs.push("text".into());
        }
        let mut blk = self.layout_code(id, &first.lang, &first.code);
        // 代码组标签条：在顶部补一行标签胶囊（当前项高亮）。
        let mut tab_prims = Vec::new();
        let pad = 12.0;
        let h = self.style.mono_font_size_pt() * 1.6;
        let mut x = pad;
        let font_key = self.fonts.key_for_role(&FamilyRole::Monospace);
        for (i, tab) in tabs.iter().enumerate() {
            let label = tab.clone();
            let w = (label.chars().count() as f32 * self.style.mono_font_size_pt() * 0.62 + 16.0)
                .max(36.0);
            if x + w > blk.width - pad {
                break;
            }
            let active = i == 0;
            if active {
                tab_prims.push(DrawPrim::FillRect(FillRect {
                    rect: Rect::new(x, 3.0, w, h - 6.0),
                    color: StyleResolver::rgb(self.style.theme.accent).with_alpha(28),
                    radius: 5.0,
                    stroke: None,
                }));
            }
            tab_prims.push(DrawPrim::TextRun(TextRun {
                font: font_key,
                size: self.style.mono_font_size_pt() * 0.85,
                color: if active {
                    StyleResolver::rgb(self.style.theme.accent)
                } else {
                    StyleResolver::rgb(self.style.theme.dim)
                },
                origin: Point::new(x + 8.0, 3.0 + (h - 6.0) * 0.7),
                content: TextContent::Literal(label),
                underline: false,
                strike: false,
                letter_spacing: 0.0,
                link: None,
            }));
            x += w + 6.0;
        }
        if !tab_prims.is_empty() {
            blk.lines.insert(
                0,
                FlowLine {
                    height: h + 6.0,
                    prims: tab_prims,
                },
            );
        }
        blk
    }

    fn layout_code(&mut self, id: usize, lang: &str, code: &str) -> FlowBlock {
        let theme = &self.style.theme;
        let job = markd_ui_code::syntax::code_job(code, lang, theme);
        // 与编辑器 code_fmt 完全同口径：代码字号 13/16 正文、行高 22/16 正文，
        // 再按 PDF 的 CSS px → pt 换算，避免导出结果比编辑区大一圈。
        let size = self.style.pt(theme.code_font_size().max(8.0));
        let line_h = self.style.pt(theme.code_line_height().max(14.0));
        let dark = theme.kind.is_dark();

        // 将 LayoutJob 拆成按行的 (文本, 颜色, 是否粗体) 片段。
        let mut code_lines: Vec<Vec<(String, Rgba, bool)>> = vec![Vec::new()];
        for sec in &job.sections {
            let color = Rgba::from_color32(sec.format.color);
            let bold = sec
                .format
                .font_id
                .family
                .eq(&egui::FontFamily::Name("markd-code-bold".into()));
            let text = {
                let s = &sec.byte_range;
                job.text.get(s.start.0..s.end.0).unwrap_or("")
            };
            for (i, part) in text.split('\n').enumerate() {
                if i > 0 {
                    code_lines.push(Vec::new());
                }
                if !part.is_empty() {
                    code_lines
                        .last_mut()
                        .unwrap()
                        .push((part.to_string(), color, bold));
                }
            }
        }
        // 去掉末尾多余空行（与编辑器代码块保持一致的最小高度）。
        if code_lines.len() > 1 && code_lines.last().map(|l| l.is_empty()).unwrap_or(false) {
            code_lines.pop();
        }

        let show_nums = self.style.config.code_show_line_numbers;
        let wrap = self.style.config.code_wrap;
        let shell_pad = self.style.pt(6.0);
        let card_pad_y = self.style.pt(7.0);
        let text_x = if show_nums {
            shell_pad + self.style.pt(8.0 + 58.0)
        } else {
            shell_pad + self.style.pt(18.0)
        };
        let right_pad = shell_pad + self.style.pt(14.0);
        let max_avail = (self.content_width - text_x - right_pad).max(40.0);
        let dim = StyleResolver::rgb(theme.dim);
        let mono_key = self.fonts.key_for_role(&FamilyRole::Monospace);
        let num_digits = code_lines.len().to_string().len().max(2);
        let gutter_right = shell_pad + self.style.pt(8.0 + 48.0);

        let mut lines_for_out: Vec<FlowLine> = Vec::new();
        // 外层壳内边距 + 内层白卡上下内边距，用空行撑住，让背景覆盖完整卡片。
        lines_for_out.push(FlowLine {
            height: shell_pad + card_pad_y,
            prims: vec![],
        });

        for (li, spans) in code_lines.iter().enumerate() {
            let mut pieces: Vec<Piece> = Vec::new();
            for (txt, color, bold) in spans {
                let mut st = self.style.code_style("block", *bold);
                st.family = if *bold {
                    FamilyRole::Named("markd-code-bold".to_string())
                } else {
                    FamilyRole::Monospace
                };
                st.size = size;
                st.color = *color;
                st.bold = *bold;
                st.italic = false;
                st.underline = false;
                st.strike = false;
                st.highlight = None;
                st.background = None;
                st.link = None;
                st.baseline_shift = 0.0;
                st.letter_spacing = 0.0;
                pieces.push(Piece::Text {
                    text: txt.clone(),
                    style: st,
                });
            }
            let layout = if pieces.is_empty() {
                crate::text::RichTextLayout {
                    lines: vec![crate::text::LineBox {
                        height: line_h,
                        ascender: line_h * 0.8,
                        width: 0.0,
                        prims: vec![],
                    }],
                    width: 0.0,
                    height: line_h,
                }
            } else {
                let mut te = TextEngine::new(self.fcx, self.lcx, self.fonts);
                te.layout_pieces(
                    &pieces,
                    max_avail,
                    (line_h / size.max(0.1)).max(1.0),
                    AlignSpec::Left,
                    0.0,
                    wrap,
                )
            };
            let visual_lines = if layout.lines.is_empty() {
                vec![crate::text::LineBox {
                    height: line_h,
                    ascender: line_h * 0.8,
                    width: 0.0,
                    prims: vec![],
                }]
            } else {
                layout.lines
            };
            for (vi, line) in visual_lines.into_iter().enumerate() {
                let mut prims = Vec::new();
                let baseline = line
                    .prims
                    .iter()
                    .find_map(|p| match p {
                        DrawPrim::TextRun(t) => Some(t.origin.y),
                        _ => None,
                    })
                    .unwrap_or(line_h * 0.76);
                if show_nums && vi == 0 {
                    let label = format!("{:>width$}", li + 1, width = num_digits);
                    let label_w = label.chars().count() as f32 * size * 0.6;
                    prims.push(DrawPrim::TextRun(TextRun {
                        font: mono_key,
                        size: size * 0.9,
                        color: dim.with_alpha(190),
                        origin: Point::new((gutter_right - label_w).max(shell_pad + 2.0), baseline),
                        content: TextContent::Literal(label),
                        underline: false,
                        strike: false,
                        letter_spacing: 0.0,
                        link: None,
                    }));
                }
                for p in line.prims {
                    prims.push(p.shifted(text_x, 0.0));
                }
                lines_for_out.push(FlowLine {
                    height: if line.height > 0.1 {
                        line.height.max(line_h * 0.92)
                    } else {
                        line_h
                    },
                    prims,
                });
            }
        }

        lines_for_out.push(FlowLine {
            height: shell_pad + card_pad_y,
            prims: vec![],
        });

        // 原生代码块外观：外壳与内卡统一底色（浅色 #F6F7FF / 深色 #0D1427），
        // 与编辑区一致，避免双层盒子色差。
        let (shell_fill, inner_fill, shell_border) = if dark {
            (
                Rgba::rgb(13, 20, 39),
                Rgba::rgb(13, 20, 39),
                Some((Rgba::rgba(154, 162, 255, 46), 1.0)),
            )
        } else {
            (
                Rgba::rgb(246, 247, 255),
                Rgba::rgb(246, 247, 255),
                Some((Rgba::rgba(99, 102, 241, 41), 1.0)),
            )
        };

        FlowBlock {
            id,
            lines: lines_for_out,
            width: self.content_width,
            space_before: 2.0,
            space_after: self.space_pt(),
            bg: Some(BlockBg {
                fill: Some(shell_fill),
                border: shell_border,
                radius: self.style.pt(18.0),
                bar: None,
                bar_inset: 0.0,
                inner: Some(BlockInnerBg {
                    fill: inner_fill,
                    border: None,
                    radius: self.style.pt(12.0),
                    inset_x: shell_pad,
                    inset_y: shell_pad,
                }),
            }),
            constraints: Constraints {
                keep_together: false,
                orphan_lines: 2,
                widow_lines: 2,
                ..Default::default()
            },
            outline: None,
            repeat_header_lines: 0,
            page_break_before: false,
        }
    }

    fn layout_table(
        &mut self,
        id: usize,
        caption: &str,
        head: &[Vec<Inline>],
        rows: &[Vec<Vec<Inline>>],
        align: &[ast::Align],
    ) -> FlowBlock {
        let theme = &self.style.theme;
        let base = self.style.body_style();
        let pad = 8.0;
        let ncols = head
            .len()
            .max(rows.iter().map(|r| r.len()).max().unwrap_or(0))
            .max(1);
        // 列宽：按每列最大可见字符数加权，限幅后归一化。
        let mut weights = vec![1.0f32; ncols];
        for (ci, w) in weights.iter_mut().enumerate() {
            let mut max_len = 0usize;
            let mut consider = |cell: &Vec<Inline>| {
                max_len = max_len.max(inline_plain_len(cell));
            };
            if let Some(c) = head.get(ci) {
                consider(c);
            }
            for r in rows {
                if let Some(c) = r.get(ci) {
                    consider(c);
                }
            }
            *w = (max_len as f32 * 0.6 + 4.0).clamp(3.0, 26.0);
        }
        let sum: f32 = weights.iter().sum::<f32>().max(1.0);
        let mut col_w: Vec<f32> = weights
            .iter()
            .map(|w| (self.content_width * w / sum).clamp(24.0, self.content_width - 24.0))
            .collect();
        // 归一化到内容宽度。
        let total: f32 = col_w.iter().sum();
        if total > 0.0 {
            let k = self.content_width / total;
            for w in &mut col_w {
                *w *= k;
            }
        }
        let border = StyleResolver::rgb(theme.table_line);
        let head_bg = StyleResolver::rgb(theme.table_head);
        let zebra = if self.style.config.table_zebra {
            Some(StyleResolver::rgb(theme.panel).with_alpha(150))
        } else {
            None
        };

        let mut out_lines: Vec<FlowLine> = Vec::new();
        let mut header_count = 0usize;
        if !caption.trim().is_empty() {
            let cap = self.layout_pieces(
                &[Piece::Text {
                    text: caption.trim().to_string(),
                    style: TextStyleSpec {
                        size: base.size * 0.9,
                        color: StyleResolver::rgb(theme.dim),
                        ..base.clone()
                    },
                }],
                self.content_width,
                1.3,
                AlignSpec::Center,
                0.0,
            );
            for l in cap.lines {
                out_lines.push(FlowLine {
                    height: l.height,
                    prims: l.prims,
                });
            }
        }
        let make_row = |cells: &[Vec<Inline>],
                        is_head: bool,
                        row_idx: usize,
                        out: &mut Vec<FlowLine>,
                        eng: &mut Self| {
            let mut cell_lines: Vec<Vec<FlowLine>> = Vec::new();
            let mut row_h = 0.0f32;
            for ci in 0..ncols {
                let cell = cells.get(ci).cloned().unwrap_or_default();
                let mut st = base.clone();
                if is_head {
                    st.bold = true;
                }
                let pieces = eng.inline_pieces(&cell, &st);
                let w = (col_w[ci] - pad * 2.0).max(16.0);
                let al = align
                    .get(ci)
                    .map(|a| AlignSpec::from(*a))
                    .unwrap_or(AlignSpec::Left);
                let layout = eng.layout_pieces(&pieces, w, 1.35, al, 0.0);
                let mut ls = Self::lines_from_layout(layout);
                if ls.is_empty() {
                    ls.push(FlowLine {
                        height: base.size * 1.3,
                        prims: vec![],
                    });
                }
                let h: f32 = ls.iter().map(|l| l.height).sum();
                row_h = row_h.max(h);
                cell_lines.push(ls);
            }
            let row_h = row_h + pad * 2.0;
            let mut prims = Vec::new();
            // 行背景。
            if is_head {
                prims.push(DrawPrim::FillRect(FillRect {
                    rect: Rect::new(0.0, 0.0, eng.content_width, row_h),
                    color: head_bg,
                    radius: 0.0,
                    stroke: None,
                }));
            } else if let Some(z) = zebra {
                if row_idx % 2 == 1 {
                    prims.push(DrawPrim::FillRect(FillRect {
                        rect: Rect::new(0.0, 0.0, eng.content_width, row_h),
                        color: z,
                        radius: 0.0,
                        stroke: None,
                    }));
                }
            }
            // 单元格文字。
            let mut x = 0.0;
            for (ci, ls) in cell_lines.into_iter().enumerate() {
                let mut y = pad;
                for l in ls {
                    for p in &l.prims {
                        prims.push(p.shifted(x + pad, y));
                    }
                    y += l.height;
                }
                x += col_w[ci];
            }
            // 网格线：横线与竖线。
            prims.push(DrawPrim::StrokeLine(StrokeLine {
                from: Point::new(0.0, 0.0),
                to: Point::new(eng.content_width, 0.0),
                color: border,
                width: 0.75,
                dash: vec![],
            }));
            prims.push(DrawPrim::StrokeLine(StrokeLine {
                from: Point::new(0.0, row_h),
                to: Point::new(eng.content_width, row_h),
                color: border,
                width: 0.75,
                dash: vec![],
            }));
            let mut vx: f32 = 0.0;
            for ci in 0..=ncols {
                prims.push(DrawPrim::StrokeLine(StrokeLine {
                    from: Point::new(vx.min(eng.content_width), 0.0),
                    to: Point::new(vx.min(eng.content_width), row_h),
                    color: border,
                    width: 0.6,
                    dash: vec![],
                }));
                if ci < ncols {
                    vx += col_w[ci];
                }
            }
            out.push(FlowLine {
                height: row_h,
                prims,
            });
        };

        if !head.is_empty() {
            make_row(head, true, 0, &mut out_lines, self);
            header_count = 1;
        }
        for (ri, row) in rows.iter().enumerate() {
            make_row(row, false, ri, &mut out_lines, self);
        }
        // 表格底部边框（最后一行之外补一条，保证视觉闭合）。
        let btop: f32 = out_lines.iter().map(|l| l.height).sum();
        let _ = btop;
        let repeat_header_lines = if caption.trim().is_empty() && header_count > 0 {
            header_count
        } else {
            0
        };
        FlowBlock {
            id,
            lines: out_lines,
            width: self.content_width,
            space_before: 2.0,
            space_after: self.space_pt(),
            bg: None,
            constraints: Constraints {
                keep_together: false,
                orphan_lines: 2,
                widow_lines: 2,
                ..Default::default()
            },
            outline: None,
            repeat_header_lines,
            page_break_before: false,
        }
    }

    fn layout_rule(&mut self, id: usize) -> FlowBlock {
        let border = StyleResolver::rgb(self.style.theme.border);
        let line = FlowLine {
            height: 12.0,
            prims: vec![DrawPrim::StrokeLine(StrokeLine {
                from: Point::new(0.0, 6.0),
                to: Point::new(self.content_width, 6.0),
                color: border,
                width: 1.0,
                dash: vec![],
            })],
        };
        FlowBlock {
            id,
            lines: vec![line],
            width: self.content_width,
            space_before: 2.0,
            space_after: self.space_pt(),
            bg: None,
            constraints: Constraints::split_default(),
            outline: None,
            repeat_header_lines: 0,
            page_break_before: false,
        }
    }

    fn layout_math(&mut self, id: usize, tex: &str) -> FlowBlock {
        // 化学公式：与编辑器共用 `paint_display_chem`，整块栅格化为高分辨率位图嵌入，
        // 保证条件箭头 / 标注 / 编号等自绘样式与编辑态一致。
        if markd_core_math::is_chem_latex(tex) {
            let logical_w = self.content_width / self.style.px_to_pt;
            if let Some(img) = raster::rasterize_chem(tex, logical_w, &self.style.theme, 2.0) {
                let h = self.content_width * (img.height_px as f32 / img.width_px.max(1) as f32);
                let key = format!("chem:{id}");
                self.assets.insert_raster(&key, img);
                let prim = DrawPrim::Image(ImagePrim {
                    asset: key,
                    rect: Rect::new(0.0, 0.0, self.content_width, h),
                    opacity: 1.0,
                    alt: format!("chemistry: {tex}"),
                    link: None,
                });
                return FlowBlock {
                    id,
                    lines: vec![FlowLine {
                        height: h,
                        prims: vec![prim],
                    }],
                    width: self.content_width,
                    space_before: 3.0,
                    space_after: self.space_pt(),
                    bg: Some(BlockBg {
                        fill: Some(StyleResolver::rgb(self.style.theme.code_bg)),
                        border: Some((
                            StyleResolver::rgb(self.style.theme.border).with_alpha(140),
                            0.8,
                        )),
                        radius: 9.0,
                        bar: None,
                        bar_inset: 0.0,
                        inner: None,
                    }),
                    constraints: Constraints::keep_together(),
                    outline: None,
                    repeat_header_lines: 0,
                    page_break_before: false,
                };
            }
        }
        let size = self.style.body_size_pt() * 1.08;
        match markd_core_math::render_formula(tex, size, markd_core_math::MathDisplay::Display) {
            Some(rm) => {
                let prims = raster::shapes_to_prims(&rm.shapes, 0.0, 0.0);
                let width = rm.size.x.max(4.0);
                let height = rm.size.y.max(4.0);
                // 居中并限制宽度不溢出。
                let mut scale = 1.0f32;
                let max_w = self.content_width - 28.0;
                if width > max_w {
                    scale = max_w / width;
                }
                let pad = 12.0;
                let prims = scale_shift_prims(prims, scale, 0.0, 0.0);
                let box_w = width * scale;
                let box_h = height * scale;
                let dx = pad + ((max_w - box_w) * 0.5).max(0.0);
                let prims: Vec<DrawPrim> = prims.into_iter().map(|p| p.shifted(dx, pad)).collect();
                let mut lines = vec![FlowLine {
                    height: box_h + pad * 2.0,
                    prims,
                }];
                // 公式编号（若编辑器里有 tag 已直接排版在公式内，无需额外处理）。
                let _ = &mut lines;
                FlowBlock {
                    id,
                    lines,
                    width: self.content_width,
                    space_before: 3.0,
                    space_after: self.space_pt(),
                    bg: Some(BlockBg {
                        fill: Some(StyleResolver::rgb(self.style.theme.code_bg)),
                        border: Some((
                            StyleResolver::rgb(self.style.theme.border).with_alpha(140),
                            0.8,
                        )),
                        radius: 9.0,
                        bar: None,
                        bar_inset: 0.0,
                        inner: None,
                    }),
                    constraints: Constraints::keep_together(),
                    outline: None,
                    repeat_header_lines: 0,
                    page_break_before: false,
                }
            }
            None => {
                self.warnings.push(ExportWarning {
                    code: "math_parse".into(),
                    message: format!("公式解析失败，已按源码显示：{tex}"),
                    block: Some(id),
                });
                self.layout_code(id, "latex", tex)
            }
        }
    }

    fn layout_diagram(&mut self, id: usize, kind: DiagramKind, code: &str) -> FlowBlock {
        let (kind_str, render_code) = match kind {
            DiagramKind::Mermaid => (raster::mermaid_kind(code), code),
            DiagramKind::Flow => ("flowchart".to_string(), code),
            DiagramKind::Sequence => ("sequencediagram".to_string(), code),
            DiagramKind::Gantt => ("gantt".to_string(), code),
            DiagramKind::MindMap => ("mindmap".to_string(), code),
            DiagramKind::GitGraph => ("gitgraph".to_string(), code),
            DiagramKind::Architecture => ("architecture".to_string(), code),
            DiagramKind::LiveTable => {
                return self.layout_code(id, "json", code);
            }
        };
        let scale = 2.0;
        match raster::rasterize_diagram(
            &kind_str,
            render_code,
            self.content_width - 4.0,
            &self.style.theme,
            scale,
        ) {
            Some(img) => {
                let mut w = img.width_pt.min(self.content_width);
                let mut h = img.height_pt;
                let max_h = (self.content_height - 36.0).max(80.0);
                if h > max_h {
                    let k = max_h / h;
                    w *= k;
                    h = max_h;
                }
                let key = format!("diagram:{id}");
                self.assets.insert_raster(&key, img);
                let x = ((self.content_width - w) * 0.5).max(0.0);
                let prim = DrawPrim::Image(ImagePrim {
                    asset: key,
                    rect: Rect::new(x, 6.0, w, h),
                    opacity: 1.0,
                    alt: format!("{kind_str} diagram"),
                    link: None,
                });
                FlowBlock {
                    id,
                    lines: vec![FlowLine {
                        height: h + 12.0,
                        prims: vec![prim],
                    }],
                    width: self.content_width,
                    space_before: 3.0,
                    space_after: self.space_pt(),
                    bg: Some(BlockBg {
                        fill: Some(StyleResolver::rgb(self.style.theme.panel)),
                        border: Some((StyleResolver::rgb(self.style.theme.border), 0.75)),
                        radius: 9.0,
                        bar: None,
                        bar_inset: 0.0,
                        inner: None,
                    }),
                    constraints: Constraints::keep_together(),
                    outline: None,
                    repeat_header_lines: 0,
                    page_break_before: false,
                }
            }
            None => {
                self.warnings.push(ExportWarning {
                    code: "diagram_failed".into(),
                    message: format!("图表栅格化失败，已按代码显示：{kind_str}"),
                    block: Some(id),
                });
                self.layout_code(id, &kind_str, code)
            }
        }
    }

    fn layout_image_block(
        &mut self,
        id: usize,
        url: &str,
        alt: &str,
        width_px: Option<u32>,
        caption: Option<&str>,
        align: AlignSpec,
    ) -> FlowBlock {
        let mut lines: Vec<FlowLine> = Vec::new();
        let lines_width = self.content_width;
        let loaded = self.assets.load(url, self.base_dir, self.opts, Some(id));
        let (key, iw, ih) = match loaded {
            Some(v) => v,
            None => {
                let key = format!("placeholder:{id}");
                let key = self.assets.insert_placeholder(&key, 640, 260);
                (key, 640u32, 260u32)
            }
        };
        let max_w = self.content_width;
        let max_h = (self.content_height - 60.0).max(80.0);
        let mut w = width_px
            .map(|px| self.style.pt(px as f32))
            .unwrap_or(iw as f32 * 0.75);
        if w > max_w {
            w = max_w;
        }
        let mut h = w * (ih as f32 / iw.max(1) as f32);
        if h > max_h {
            let k = max_h / h;
            w *= k;
            h = max_h;
        }
        let x = match align {
            AlignSpec::Left => 0.0,
            AlignSpec::Center => (max_w - w) * 0.5,
            AlignSpec::Right => max_w - w,
        };
        lines.push(FlowLine {
            height: h,
            prims: vec![DrawPrim::Image(ImagePrim {
                asset: key,
                rect: Rect::new(x.max(0.0), 0.0, w, h),
                opacity: 1.0,
                alt: alt.to_string(),
                link: None,
            })],
        });
        if let Some(cap) = caption.filter(|c| !c.trim().is_empty()) {
            let base = self.style.body_style();
            let cap_style = TextStyleSpec {
                size: base.size * 0.9,
                color: StyleResolver::rgb(self.style.theme.dim),
                ..base
            };
            let lay = self.layout_pieces(
                &[Piece::Text {
                    text: cap.trim().to_string(),
                    style: cap_style,
                }],
                max_w,
                1.35,
                AlignSpec::Center,
                0.0,
            );
            for l in lay.lines {
                lines.push(FlowLine {
                    height: l.height,
                    prims: l.prims,
                });
            }
        }
        FlowBlock {
            id,
            lines,
            width: lines_width,
            space_before: 3.0,
            space_after: self.space_pt(),
            bg: None,
            constraints: Constraints::keep_together(),
            outline: None,
            repeat_header_lines: 0,
            page_break_before: false,
        }
    }

    fn layout_footnote(&mut self, id: usize, fid: &str, content: &[Inline]) -> FlowBlock {
        let base = self.style.body_style();
        let small = TextStyleSpec {
            size: base.size * 0.9,
            color: StyleResolver::rgb(self.style.theme.dim),
            ..base.clone()
        };
        let mut pieces = vec![Piece::Text {
            text: format!("[{fid}] "),
            style: small,
        }];
        pieces.extend(self.inline_pieces(content, &base));
        let layout = self.layout_pieces(
            &pieces,
            self.content_width - 12.0,
            1.45,
            AlignSpec::Left,
            0.0,
        );
        let mut lines = Self::pad_lines(Self::lines_from_layout(layout), 12.0, 2.0, 2.0);
        // 左侧细分隔线（页脚脚注区常见样式）。
        if let Some(first) = lines.first_mut() {
            first.prims.push(DrawPrim::StrokeLine(StrokeLine {
                from: Point::new(4.0, 0.0),
                to: Point::new(4.0, first.height),
                color: StyleResolver::rgb(self.style.theme.border),
                width: 0.8,
                dash: vec![],
            }));
        }
        FlowBlock {
            id,
            lines,
            width: self.content_width,
            space_before: 2.0,
            space_after: 2.0,
            bg: None,
            constraints: Constraints {
                keep_together: true,
                ..Constraints::default()
            },
            outline: None,
            repeat_header_lines: 0,
            page_break_before: false,
        }
    }

    fn layout_toc(&mut self, id: usize) -> FlowBlock {
        let base = self.style.body_style();
        let title = TextStyleSpec {
            bold: true,
            size: base.size * 1.15,
            ..base.clone()
        };
        let mut lines: Vec<FlowLine> = Vec::new();
        let tl = self.layout_pieces(
            &[Piece::Text {
                text: "目录".to_string(),
                style: title,
            }],
            self.content_width,
            1.4,
            AlignSpec::Left,
            0.0,
        );
        for l in tl.lines {
            lines.push(FlowLine {
                height: l.height,
                prims: l.prims,
            });
        }
        let toc = self.toc.clone();
        for (lv, title) in toc {
            let indent = (lv.saturating_sub(1) as f32) * 14.0;
            let st = TextStyleSpec {
                size: base.size * 0.96,
                color: if lv <= 1 {
                    base.color
                } else {
                    StyleResolver::rgb(self.style.theme.dim)
                },
                bold: lv <= 1,
                ..base.clone()
            };
            let lay = self.layout_pieces(
                &[Piece::Text {
                    text: title,
                    style: st,
                }],
                (self.content_width - indent).max(40.0),
                1.3,
                AlignSpec::Left,
                0.0,
            );
            for mut l in Self::lines_from_layout(lay) {
                for p in &mut l.prims {
                    *p = p.shifted(indent, 0.0);
                }
                lines.push(l);
            }
        }
        FlowBlock {
            id,
            lines,
            width: self.content_width,
            space_before: 3.0,
            space_after: self.space_pt(),
            bg: Some(BlockBg {
                fill: Some(StyleResolver::rgb(self.style.theme.panel)),
                border: Some((
                    StyleResolver::rgb(self.style.theme.border).with_alpha(140),
                    0.7,
                )),
                radius: 8.0,
                bar: None,
                bar_inset: 0.0,
                inner: None,
            }),
            constraints: Constraints {
                keep_together: true,
                ..Constraints::default()
            },
            outline: None,
            repeat_header_lines: 0,
            page_break_before: false,
        }
    }

    // ---------- 行内树 → 片段 ----------

    pub fn inline_pieces(&mut self, inlines: &[Inline], base: &TextStyleSpec) -> Vec<Piece> {
        let mut out = Vec::new();
        for inline in inlines {
            self.push_inline(inline, base, &mut out);
        }
        out
    }

    fn push_inline(&mut self, inline: &Inline, style: &TextStyleSpec, out: &mut Vec<Piece>) {
        if let Some(ext) = self.registry.resolve_inline(inline) {
            self.push_extension_inline(&ext, style, out);
            return;
        }
        match inline {
            Inline::Text(t) => self.push_text_with_emoji(t, style, out),
            Inline::Strong(c) => {
                let mut s = style.clone();
                s.bold = true;
                // 粗体走标题/粗体具名字族，保证中英文都真实加粗。
                if !matches!(s.family, FamilyRole::Monospace) {
                    s.family = bold_family_for(style, &self.style.config);
                }
                for i in c {
                    self.push_inline(i, &s, out);
                }
            }
            Inline::Emph(c) => {
                let mut s = style.clone();
                s.italic = true;
                for i in c {
                    self.push_inline(i, &s, out);
                }
            }
            Inline::Strike(c) => {
                let mut s = style.clone();
                s.strike = true;
                for i in c {
                    self.push_inline(i, &s, out);
                }
            }
            Inline::Underline { color, content } => {
                let mut s = style.clone();
                s.underline = true;
                if let Some(c) = color.as_deref().and_then(|h| self.style.html_color(h)) {
                    s.underline_color = Some(c);
                }
                for i in content {
                    self.push_inline(i, &s, out);
                }
            }
            Inline::Highlight(c) => {
                let mut s = style.clone();
                let hl = StyleResolver::rgb(self.style.theme.highlight);
                s.highlight = Some(hl);
                for i in c {
                    self.push_inline(i, &s, out);
                }
            }
            Inline::Sup(c) => {
                let mut s = style.clone();
                s.size *= 0.72;
                s.baseline_shift = -0.38;
                for i in c {
                    self.push_inline(i, &s, out);
                }
            }
            Inline::Sub(c) => {
                let mut s = style.clone();
                s.size *= 0.72;
                s.baseline_shift = 0.22;
                for i in c {
                    self.push_inline(i, &s, out);
                }
            }
            Inline::Code(t) => {
                let mut s = self.style.inline_code_style();
                s.size = style.size * 0.9;
                s.background = Some(StyleResolver::rgb(self.style.theme.code_bg));
                out.push(Piece::Text {
                    text: t.clone(),
                    style: s,
                });
            }
            Inline::CodeChip { text, .. } => {
                let mut s = self.style.inline_code_style();
                s.size = style.size * 0.9;
                s.background = Some(StyleResolver::rgb(self.style.theme.code_bg));
                out.push(Piece::Text {
                    text: text.clone(),
                    style: s,
                });
            }
            Inline::Link { label, url } => {
                let mut s = style.clone();
                s.color = StyleResolver::rgb(self.style.theme.link);
                s.link = Some(url.clone());
                s.underline = true;
                for i in label {
                    self.push_inline(i, &s, out);
                }
            }
            Inline::Image { alt, url, width } => {
                let loaded = self.assets.load(url, self.base_dir, self.opts, None);
                let (key, iw, ih) = match loaded {
                    Some((k, w, h)) => (k, w, h),
                    None => {
                        let k = format!("placeholder-inline:{}", short_url_hash(url));
                        let k = self.assets.insert_placeholder(&k, 320, 120);
                        (k, 320, 120)
                    }
                };
                let mut w = width
                    .map(|px| self.style.pt(px as f32))
                    .unwrap_or_else(|| (iw as f32 * 0.75).min(style.size * 2.2));
                // 行内图片保持安静尺寸；宽度属性可放大。
                let max_w = (self.content_width * 0.8).max(60.0);
                w = w.min(max_w);
                let h = w * (ih as f32 / iw.max(1) as f32);
                let prims = vec![DrawPrim::Image(ImagePrim {
                    asset: key,
                    rect: Rect::new(0.0, 0.0, w, h),
                    opacity: 1.0,
                    alt: alt.clone(),
                    link: None,
                })];
                out.push(Piece::Atom {
                    width: w,
                    height: h,
                    ascender: h.min(style.size * 1.8).max(h * 0.85),
                    prims,
                    description: alt.clone(),
                });
            }
            Inline::Math(tex) => {
                let size = style.size;
                match markd_core_math::render_formula(
                    tex,
                    size,
                    markd_core_math::MathDisplay::Inline,
                ) {
                    Some(rm) => {
                        let prims = raster::shapes_to_prims(&rm.shapes, 0.0, 0.0);
                        let w = rm.size.x.max(3.0);
                        let h = rm.size.y.max(size).max(4.0);
                        let asc = rm.baseline.clamp(2.0, h);
                        out.push(Piece::Atom {
                            width: w,
                            height: h,
                            ascender: asc,
                            prims,
                            description: tex.clone(),
                        });
                    }
                    None => {
                        // 降级为源码文本，不 panic。
                        out.push(Piece::Text {
                            text: format!("${tex}$"),
                            style: style.clone(),
                        });
                    }
                }
            }
            Inline::Wiki(target) => {
                let mut s = style.clone();
                s.color = StyleResolver::rgb(self.style.theme.accent);
                s.background = Some(StyleResolver::rgb(self.style.theme.accent).with_alpha(24));
                out.push(Piece::Text {
                    text: target.clone(),
                    style: s,
                });
            }
            Inline::Footnote(fid) => {
                let mut s = style.clone();
                s.size *= 0.72;
                s.baseline_shift = -0.38;
                s.color = StyleResolver::rgb(self.style.theme.accent);
                out.push(Piece::Text {
                    text: format!("[{fid}]"),
                    style: s,
                });
            }
            Inline::Span { tag, content } => {
                let styled = self.style.apply_span_css(style, tag);
                for i in content {
                    self.push_inline(i, &styled, out);
                }
            }
            Inline::Anchor(_) => {}
            Inline::Break => {
                out.push(Piece::Text {
                    text: "\n".to_string(),
                    style: style.clone(),
                });
            }
        }
    }

    fn push_extension_inline(
        &mut self,
        ext: &ExtensionInline,
        style: &TextStyleSpec,
        out: &mut Vec<Piece>,
    ) {
        let mut s = style.clone();
        s.background = ext.style.fill.or(Some(
            StyleResolver::rgb(self.style.theme.accent).with_alpha(28),
        ));
        if let Some(c) = ext.style.accent {
            s.color = c;
        }
        s.bold = true;
        let text = format!(" {} ", ext.text);
        out.push(Piece::Text { text, style: s });
    }

    fn push_text_with_emoji(&mut self, text: &str, style: &TextStyleSpec, out: &mut Vec<Piece>) {
        let mut buf = String::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if !raster::is_wide_emoji_base(c) {
                buf.push(c);
                continue;
            }
            // 收集 ZWJ / 变体选择符 / 肤色修饰等组成一个 emoji 簇。
            let mut emoji = String::new();
            emoji.push(c);
            while let Some(&next) = chars.peek() {
                if next == '\u{FE0F}'
                    || next == '\u{200D}'
                    || (0x1F3FB..=0x1F3FF).contains(&(next as u32))
                {
                    emoji.push(chars.next().unwrap());
                    if next == '\u{200D}' {
                        if let Some(after) = chars.next() {
                            emoji.push(after);
                        }
                    }
                } else {
                    break;
                }
            }
            if !buf.is_empty() {
                out.push(Piece::Text {
                    text: std::mem::take(&mut buf),
                    style: style.clone(),
                });
            }
            let cache_key = format!("emoji:{}", emoji);
            let (asset, side) = if let Some((asset, side)) = self.emoji_cache.get(&cache_key) {
                (asset.clone(), *side)
            } else {
                let side = style.size * 1.24;
                let asset = match raster::rasterize_emoji(&emoji, style.size * 1.1, 2.5) {
                    Some(img) => {
                        let key = cache_key.clone();
                        let img_w_pt = side;
                        let img_h_pt = img.height_pt * (side / img.width_pt.max(1.0));
                        let mut img = img;
                        img.width_pt = img_w_pt;
                        img.height_pt = img_h_pt;
                        self.assets.insert_raster(&key, img);
                        key
                    }
                    None => {
                        // 无法栅格化时降级为普通文本，不 panic。
                        out.push(Piece::Text {
                            text: emoji,
                            style: style.clone(),
                        });
                        continue;
                    }
                };
                self.emoji_cache.insert(cache_key, (asset.clone(), side));
                (asset, side)
            };
            let h = side;
            out.push(Piece::Atom {
                width: side,
                height: h,
                ascender: h * 0.88,
                prims: vec![DrawPrim::Image(ImagePrim {
                    asset,
                    rect: Rect::new(0.0, 0.0, side, h),
                    opacity: 1.0,
                    alt: "emoji".into(),
                    link: None,
                })],
                description: "emoji".into(),
            });
        }
        if !buf.is_empty() {
            out.push(Piece::Text {
                text: buf,
                style: style.clone(),
            });
        }
    }
}

// ---------- 辅助 ----------

fn standalone_attachment(
    inlines: &[Inline],
) -> Option<(&str, String, markd_core::attachment::Kind)> {
    if inlines.len() != 1 {
        return None;
    }
    if let Inline::Link { label, url } = &inlines[0] {
        let kind = markd_core::attachment::kind_of(url)?;
        Some((url.as_str(), ast::inline_plain(label), kind))
    } else {
        None
    }
}

fn attachment_kind_color(kind: markd_core::attachment::Kind) -> (u8, u8, u8) {
    use markd_core::attachment::Kind::*;
    match kind {
        Pdf => (198, 60, 52),
        Word => (44, 108, 196),
        Sheet => (20, 140, 90),
        Slide => (214, 122, 44),
        Ebook => (140, 96, 190),
        Archive => (146, 122, 60),
        Doc => (110, 118, 129),
        Data => (0, 140, 150),
        Audio => (196, 78, 140),
        Video => (80, 100, 200),
        Font => (120, 140, 60),
    }
}

fn standalone_image(inlines: &[Inline]) -> Option<(&str, &str, Option<u32>)> {
    if inlines.len() != 1 {
        return None;
    }
    if let Inline::Image { alt, url, width } = &inlines[0] {
        Some((alt.as_str(), url.as_str(), *width))
    } else {
        None
    }
}

fn align_from_paragraph(p: &markd_core::theme::ParagraphStyle) -> AlignSpec {
    p.align.into()
}

fn bold_family_for(style: &TextStyleSpec, config: &markd_core::workspace::Config) -> FamilyRole {
    match style.family {
        FamilyRole::Monospace => FamilyRole::Named("markd-code-bold".into()),
        _ => {
            let p = &config.paragraph;
            FamilyRole::Named(markd_core::theme::heading_family_name(
                &p.cjk, &p.latin, true,
            ))
        }
    }
}

fn callout_color(theme: &Theme, kind: CalloutKind) -> Rgba {
    let dark = theme.kind.is_dark();
    match kind {
        CalloutKind::Warning | CalloutKind::Caution => {
            if dark {
                Rgba::rgb(0xf5, 0x9e, 0x0b)
            } else {
                Rgba::rgb(0xd9, 0x77, 0x06)
            }
        }
        CalloutKind::Tip => {
            if dark {
                Rgba::rgb(0x34, 0xd3, 0x99)
            } else {
                Rgba::rgb(0x0d, 0x94, 0x88)
            }
        }
        CalloutKind::Important => {
            if dark {
                Rgba::rgb(0xa7, 0x8b, 0xfa)
            } else {
                Rgba::rgb(0x7c, 0x3a, 0xed)
            }
        }
        CalloutKind::Note => StyleResolver::rgb(theme.accent),
    }
}

fn title_of_inlines(inlines: &[Inline]) -> String {
    let mut s = String::new();
    collect_plain(inlines, &mut s);
    s.trim().to_string()
}

fn collect_plain(inlines: &[Inline], out: &mut String) {
    for i in inlines {
        match i {
            Inline::Text(t) | Inline::Code(t) | Inline::Math(t) | Inline::Wiki(t) => {
                out.push_str(t)
            }
            Inline::Strong(c)
            | Inline::Emph(c)
            | Inline::Strike(c)
            | Inline::Highlight(c)
            | Inline::Sup(c)
            | Inline::Sub(c)
            | Inline::Underline { content: c, .. }
            | Inline::Span { content: c, .. }
            | Inline::Link { label: c, .. } => collect_plain(c, out),
            Inline::Image { alt, .. } => out.push_str(alt),
            Inline::Footnote(f) => {
                out.push('[');
                out.push_str(f);
                out.push(']');
            }
            Inline::CodeChip { text, .. } => out.push_str(text),
            Inline::Break => out.push(' '),
            Inline::Anchor(_) => {}
        }
    }
}

fn inline_plain_len(inlines: &[Inline]) -> usize {
    let mut s = String::new();
    collect_plain(inlines, &mut s);
    // 中日韩字符宽度约 2 个西文字符。
    s.chars()
        .map(|c| if c as u32 > 0x2E80 { 2 } else { 1 })
        .sum()
}

fn circle_points_n(cx: f32, cy: f32, r: f32, n: usize) -> Vec<Point> {
    let mut pts = Vec::with_capacity(n);
    for i in 0..n {
        let a = std::f32::consts::TAU * i as f32 / n as f32;
        pts.push(Point::new(cx + r * a.cos(), cy + r * a.sin()));
    }
    pts
}

fn circle_points(cx: f32, cy: f32, r: f32, n: usize) -> Vec<Point> {
    (0..n)
        .map(|k| {
            let a = k as f32 / n as f32 * std::f32::consts::TAU;
            Point::new(cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

fn scale_shift_prims(prims: Vec<DrawPrim>, scale: f32, dx: f32, dy: f32) -> Vec<DrawPrim> {
    if (scale - 1.0).abs() < 1e-4 && dx == 0.0 && dy == 0.0 {
        return prims;
    }
    prims
        .into_iter()
        .map(|p| match p {
            DrawPrim::TextRun(mut t) => {
                t.origin.x = t.origin.x * scale + dx;
                t.origin.y = t.origin.y * scale + dy;
                t.size *= scale;
                DrawPrim::TextRun(t)
            }
            DrawPrim::FillRect(mut r) => {
                r.rect = Rect::new(
                    r.rect.x * scale + dx,
                    r.rect.y * scale + dy,
                    r.rect.w * scale,
                    r.rect.h * scale,
                );
                DrawPrim::FillRect(r)
            }
            DrawPrim::StrokeLine(mut l) => {
                l.from.x = l.from.x * scale + dx;
                l.from.y = l.from.y * scale + dy;
                l.to.x = l.to.x * scale + dx;
                l.to.y = l.to.y * scale + dy;
                l.width *= scale;
                DrawPrim::StrokeLine(l)
            }
            other => other.shifted(dx, dy),
        })
        .collect()
}

fn short_url_hash(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}
