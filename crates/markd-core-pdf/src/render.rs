//! 渲染层：把 LayoutTree 的 7 种 DrawPrim 翻成 printpdf Op。
//! 这里只做坐标转换（左上原点 → PDF 左下原点）与 printpdf 调用，不再感知 Markdown 语法。

use std::collections::HashMap;

use printpdf::{
    Actions, Color, Line, LineCapStyle, LineDashPattern, LineJoinStyle, LinePoint, LinkAnnotation,
    Mm, Op, PaintMode, ParsedFont, PdfDocument, PdfFontHandle, PdfPage, PdfSaveOptions, Polygon,
    PolygonRing, Pt, RawImage, RawImageData, RawImageFormat, Rgb, TextItem, TextMatrix,
    WindingOrder, XObjectId, XObjectTransform,
};

use crate::assets::AssetStore;
use crate::config::{ExportReport, ExportWarning, SelfPdfOptions};
use crate::font::FontTable;
use crate::tree::{
    DrawPrim, FillRect, ImagePrim, LayoutTree, LinkAnnot, Point as TreePoint, Rect as TreeRect,
    Rgba, StrokeLine, TextContent, TextRun, VectorPath, WatermarkPrim,
};

pub struct RenderOutput {
    pub bytes: Vec<u8>,
    pub report: ExportReport,
    pub warnings: Vec<ExportWarning>,
}

pub fn render_pdf(
    tree: &LayoutTree,
    fonts: &FontTable,
    assets: &AssetStore,
    opts: &SelfPdfOptions,
    title: &str,
    mut warnings: Vec<ExportWarning>,
) -> Result<RenderOutput, String> {
    let mut doc = PdfDocument::new(title);
    doc.metadata.info.document_title = title.to_string();
    if let Some(a) = &opts.author {
        doc.metadata.info.author = a.clone();
    }
    if let Some(s) = &opts.subject {
        doc.metadata.info.subject = s.clone();
    }
    doc.metadata.info.keywords = opts.keywords.clone();
    doc.metadata.info.creator = "Markd · 自研 PDF 引擎".to_string();
    doc.metadata.info.producer = "Markd self-pdf (printpdf)".to_string();
    let _ = opts.fixed_date;

    let mut ctx = RenderCtx {
        doc: &mut doc,
        fonts,
        assets,
        font_cache: HashMap::new(),
        image_cache: HashMap::new(),
        warnings: &mut warnings,
        fonts_fallback: 0,
        images_embedded: 0,
    };

    let mut pages: Vec<PdfPage> = Vec::new();
    let (fonts_embedded, fonts_fallback, images_embedded);
    {
        for page in tree.pages.iter() {
            let mut ops: Vec<Op> = Vec::new();
            // 页面背景（始终铺一层，保证主题背景/白底确定）。
            ctx.push_fill_rect(
                &mut ops,
                &FillRect {
                    rect: TreeRect::new(0.0, 0.0, page.width, page.height),
                    color: page.background,
                    radius: 0.0,
                    stroke: None,
                },
                page.width,
                page.height,
                page.background,
            );
            for p in page
                .bands
                .header
                .iter()
                .chain(page.bands.prims.iter())
                .chain(page.bands.footer.iter())
            {
                ctx.emit_prim(&mut ops, p, page.width, page.height, page.background)?;
            }
            pages.push(PdfPage::new(
                Mm(page.width * 25.4 / 72.0),
                Mm(page.height * 25.4 / 72.0),
                ops,
            ));
        }
        fonts_embedded = ctx.font_cache.len();
        fonts_fallback = ctx.fonts_fallback;
        images_embedded = ctx.images_embedded;
    }
    doc.with_pages(pages);
    for o in &tree.outline {
        if o.page < tree.pages.len() {
            doc.add_bookmark(&o.title, o.page + 1);
        }
    }

    let save_opts = PdfSaveOptions {
        optimize: true,
        subset_fonts: true,
        ..Default::default()
    };
    let mut save_warnings = Vec::new();
    let bytes = doc.save(&save_opts, &mut save_warnings);
    for w in &save_warnings {
        warnings.push(ExportWarning {
            code: "pdf_writer".into(),
            message: format!("{w:?}"),
            block: None,
        });
    }
    if !bytes.starts_with(b"%PDF") {
        return Err("PDF 生成失败：输出不是合法 PDF".to_string());
    }
    Ok(RenderOutput {
        bytes,
        report: ExportReport {
            pages: tree.pages.len(),
            warnings: warnings.clone(),
            fonts_embedded,
            fonts_fallback,
            images_embedded,
        },
        warnings,
    })
}

struct RenderCtx<'a> {
    doc: &'a mut PdfDocument,
    fonts: &'a FontTable,
    assets: &'a AssetStore,
    font_cache: HashMap<usize, printpdf::FontId>,
    image_cache: HashMap<String, (XObjectId, usize, usize)>,
    warnings: &'a mut Vec<ExportWarning>,
    fonts_fallback: usize,
    images_embedded: usize,
}

impl<'a> RenderCtx<'a> {
    fn emit_prim(
        &mut self,
        ops: &mut Vec<Op>,
        prim: &DrawPrim,
        page_w: f32,
        page_h: f32,
        page_bg: Rgba,
    ) -> Result<(), String> {
        match prim {
            DrawPrim::TextRun(t) => self.push_text(ops, t, page_h, page_bg),
            DrawPrim::FillRect(r) => {
                self.push_fill_rect(ops, r, page_w, page_h, page_bg);
                Ok(())
            }
            DrawPrim::StrokeLine(l) => {
                self.push_stroke_line(ops, l, page_h, page_bg, page_w);
                Ok(())
            }
            DrawPrim::Image(img) => self.push_image(ops, img, page_h),
            DrawPrim::VectorPath(p) => {
                self.push_vector_path(ops, p, page_w, page_h, page_bg);
                Ok(())
            }
            DrawPrim::LinkAnnot(a) => {
                self.push_link(ops, a, page_h);
                Ok(())
            }
            DrawPrim::Outline(_) => Ok(()),
            DrawPrim::Watermark(w) => {
                self.push_watermark(ops, w, page_h, page_bg);
                Ok(())
            }
        }
    }

    fn ensure_font(&mut self, key: usize) -> Option<printpdf::FontId> {
        if let Some(id) = self.font_cache.get(&key) {
            return Some(id.clone());
        }
        let entry = self.fonts.entry(key)?;
        let mut parse_warn = Vec::new();
        let parsed = match ParsedFont::from_bytes(
            entry.bytes.as_slice(),
            entry.index as usize,
            &mut parse_warn,
        ) {
            Some(p) => p,
            None => {
                self.warnings.push(ExportWarning {
                    code: "font_parse".into(),
                    message: format!("字体无法解析，已回退内置字体：{}", entry.egui_key),
                    block: None,
                });
                self.fonts_fallback += 1;
                return None;
            }
        };
        let id = self.doc.add_font(&parsed);
        self.font_cache.insert(key, id.clone());
        Some(id)
    }

    fn push_text(
        &mut self,
        ops: &mut Vec<Op>,
        t: &TextRun,
        page_h: f32,
        page_bg: Rgba,
    ) -> Result<(), String> {
        let text = match &t.content {
            TextContent::Literal(s) => s.clone(),
            TextContent::Glyphs(g) => {
                // 目前LayoutTree 只用 Literal；Glyphs 直接拼 cid 文本兜底。
                g.iter().map(|x| x.cid.clone()).collect::<String>()
            }
            TextContent::Deferred(s) => s.clone(),
        };
        if text.is_empty() {
            return Ok(());
        }
        let color = pdf_color(t.color, page_bg);
        let font_handle = match self.ensure_font(t.font) {
            Some(id) => PdfFontHandle::External(id),
            None => {
                self.fonts_fallback += 1;
                PdfFontHandle::Builtin(printpdf::BuiltinFont::Helvetica)
            }
        };
        let y = page_h - t.origin.y;
        ops.push(Op::SaveGraphicsState);
        ops.push(Op::StartTextSection);
        ops.push(Op::SetFillColor { col: color });
        ops.push(Op::SetFont {
            font: font_handle,
            size: Pt(t.size.max(0.5)),
        });
        if t.letter_spacing.abs() > 0.001 {
            ops.push(Op::SetCharacterSpacing {
                multiplier: t.letter_spacing,
            });
        }
        ops.push(Op::SetTextCursor {
            pos: printpdf::Point {
                x: Pt(t.origin.x),
                y: Pt(y),
            },
        });
        ops.push(Op::ShowText {
            items: vec![TextItem::Text(text.clone())],
        });
        ops.push(Op::EndTextSection);
        ops.push(Op::RestoreGraphicsState);
        if let Some(link) = &t.link {
            let est_w = text
                .chars()
                .map(|c| if c as u32 > 0x2E80 { 1.0 } else { 0.58 })
                .sum::<f32>()
                * t.size;
            let rect = TreeRect::new(
                t.origin.x,
                t.origin.y - t.size * 0.95,
                est_w.max(8.0),
                t.size * 1.35,
            );
            self.push_link(
                ops,
                &LinkAnnot {
                    rect,
                    url: link.clone(),
                },
                page_h,
            );
        }
        Ok(())
    }

    fn push_watermark(&mut self, ops: &mut Vec<Op>, w: &WatermarkPrim, page_h: f32, page_bg: Rgba) {
        if w.text.is_empty() {
            return;
        }
        let font_handle = match self.ensure_font(w.font) {
            Some(id) => PdfFontHandle::External(id),
            None => {
                self.fonts_fallback += 1;
                PdfFontHandle::Builtin(printpdf::BuiltinFont::Helvetica)
            }
        };
        // 估算文本宽度用于围绕页面中心旋转摆放；CJK 按全角近似，拉丁按 0.6 em。
        let est_w = w
            .text
            .chars()
            .map(|c| if c as u32 > 0x2E80 { 1.0 } else { 0.6 })
            .sum::<f32>()
            * w.size;
        let theta = w.angle_deg.to_radians();
        let (sin, cos) = theta.sin_cos();
        let cx = w.center_x;
        let cy = page_h - w.center_y;
        // 从中心沿文字方向回退半宽，并沿垂直方向下移约 0.35 em 让视觉中心贴近页面中心。
        let start_x = cx - cos * est_w * 0.5 + sin * w.size * 0.35;
        let start_y = cy - sin * est_w * 0.5 - cos * w.size * 0.35;
        let color = pdf_color(w.color, page_bg);
        ops.push(Op::SaveGraphicsState);
        ops.push(Op::StartTextSection);
        ops.push(Op::SetFillColor { col: color });
        ops.push(Op::SetFont {
            font: font_handle,
            size: Pt(w.size.max(0.5)),
        });
        ops.push(Op::SetTextMatrix {
            matrix: TextMatrix::TranslateRotate(Pt(start_x), Pt(start_y), w.angle_deg),
        });
        ops.push(Op::ShowText {
            items: vec![TextItem::Text(w.text.clone())],
        });
        ops.push(Op::EndTextSection);
        ops.push(Op::RestoreGraphicsState);
    }

    fn push_link(&mut self, ops: &mut Vec<Op>, a: &LinkAnnot, page_h: f32) {
        let rect = printpdf::Rect::from_xywh(
            Pt(a.rect.x),
            Pt(page_h - a.rect.y - a.rect.h),
            Pt(a.rect.w),
            Pt(a.rect.h),
        );
        let link = LinkAnnotation::new(rect, Actions::uri(a.url.clone()), None, None, None);
        ops.push(Op::LinkAnnotation { link });
    }

    fn push_fill_rect(
        &mut self,
        ops: &mut Vec<Op>,
        r: &FillRect,
        page_w: f32,
        page_h: f32,
        page_bg: Rgba,
    ) {
        let _ = page_w;
        let fill = r.color;
        let stroke = r.stroke;
        if fill.is_transparent() && stroke.is_none() {
            return;
        }
        if r.radius > 0.2 {
            let mut contour = rounded_rect_contour(r.rect, r.radius);
            // 转 PDF 坐标。
            for p in &mut contour {
                p.y = page_h - p.y;
            }
            if !fill.is_transparent() {
                let poly = Polygon {
                    rings: vec![PolygonRing {
                        points: contour
                            .iter()
                            .map(|p| LinePoint {
                                p: printpdf::Point {
                                    x: Pt(p.x),
                                    y: Pt(p.y),
                                },
                                bezier: false,
                            })
                            .collect(),
                    }],
                    mode: PaintMode::Fill,
                    winding_order: WindingOrder::NonZero,
                };
                ops.push(Op::SetFillColor {
                    col: pdf_color(fill, page_bg),
                });
                ops.push(Op::DrawPolygon { polygon: poly });
            }
            if let Some((sc, sw)) = stroke {
                ops.push(Op::SetOutlineColor {
                    col: pdf_color(sc, page_bg),
                });
                ops.push(Op::SetOutlineThickness {
                    pt: Pt(sw.max(0.2)),
                });
                let poly = Polygon {
                    rings: vec![PolygonRing {
                        points: contour
                            .iter()
                            .map(|p| LinePoint {
                                p: printpdf::Point {
                                    x: Pt(p.x),
                                    y: Pt(p.y),
                                },
                                bezier: false,
                            })
                            .collect(),
                    }],
                    mode: PaintMode::Stroke,
                    winding_order: WindingOrder::NonZero,
                };
                ops.push(Op::DrawPolygon { polygon: poly });
            }
            return;
        }
        let rect = printpdf::Rect::from_xywh(
            Pt(r.rect.x),
            Pt(page_h - r.rect.y - r.rect.h),
            Pt(r.rect.w),
            Pt(r.rect.h),
        );
        if !fill.is_transparent() {
            ops.push(Op::SetFillColor {
                col: pdf_color(fill, page_bg),
            });
            ops.push(Op::DrawRectangle {
                rectangle: printpdf::Rect {
                    mode: Some(PaintMode::Fill),
                    ..rect.clone()
                },
            });
        }
        if let Some((sc, sw)) = stroke {
            ops.push(Op::SetOutlineColor {
                col: pdf_color(sc, page_bg),
            });
            ops.push(Op::SetOutlineThickness {
                pt: Pt(sw.max(0.2)),
            });
            ops.push(Op::DrawRectangle {
                rectangle: printpdf::Rect {
                    mode: Some(PaintMode::Stroke),
                    ..rect
                },
            });
        }
    }

    fn push_stroke_line(
        &mut self,
        ops: &mut Vec<Op>,
        l: &StrokeLine,
        page_h: f32,
        page_bg: Rgba,
        _page_w: f32,
    ) {
        if l.color.is_transparent() || l.width <= 0.0 {
            return;
        }
        ops.push(Op::SaveGraphicsState);
        ops.push(Op::SetOutlineColor {
            col: pdf_color(l.color, page_bg),
        });
        ops.push(Op::SetOutlineThickness { pt: Pt(l.width) });
        ops.push(Op::SetLineCapStyle {
            cap: LineCapStyle::Round,
        });
        ops.push(Op::SetLineJoinStyle {
            join: LineJoinStyle::Round,
        });
        if !l.dash.is_empty() {
            ops.push(Op::SetLineDashPattern {
                dash: LineDashPattern::new(0.0, &l.dash),
            });
        }
        let line = Line {
            points: vec![
                LinePoint {
                    p: printpdf::Point {
                        x: Pt(l.from.x),
                        y: Pt(page_h - l.from.y),
                    },
                    bezier: false,
                },
                LinePoint {
                    p: printpdf::Point {
                        x: Pt(l.to.x),
                        y: Pt(page_h - l.to.y),
                    },
                    bezier: false,
                },
            ],
            is_closed: false,
        };
        ops.push(Op::DrawLine { line });
        ops.push(Op::RestoreGraphicsState);
    }

    fn push_vector_path(
        &mut self,
        ops: &mut Vec<Op>,
        p: &VectorPath,
        page_w: f32,
        page_h: f32,
        page_bg: Rgba,
    ) {
        let _ = page_w;
        let rings: Vec<PolygonRing> = p
            .contours
            .iter()
            .filter(|c| c.len() >= 2)
            .map(|c| PolygonRing {
                points: c
                    .iter()
                    .map(|pt| LinePoint {
                        p: printpdf::Point {
                            x: Pt(pt.x),
                            y: Pt(page_h - pt.y),
                        },
                        bezier: false,
                    })
                    .collect(),
            })
            .collect();
        if rings.is_empty() {
            return;
        }
        if let Some(fill) = p.fill.filter(|c| !c.is_transparent()) {
            ops.push(Op::SetFillColor {
                col: pdf_color(fill, page_bg),
            });
            ops.push(Op::DrawPolygon {
                polygon: Polygon {
                    rings: rings.clone(),
                    mode: PaintMode::Fill,
                    winding_order: WindingOrder::NonZero,
                },
            });
        }
        if let Some(stroke) = p
            .stroke
            .filter(|c| !c.is_transparent() && p.stroke_width > 0.0)
        {
            ops.push(Op::SaveGraphicsState);
            ops.push(Op::SetOutlineColor {
                col: pdf_color(stroke, page_bg),
            });
            ops.push(Op::SetOutlineThickness {
                pt: Pt(p.stroke_width),
            });
            ops.push(Op::SetLineCapStyle {
                cap: LineCapStyle::Round,
            });
            ops.push(Op::SetLineJoinStyle {
                join: LineJoinStyle::Round,
            });
            ops.push(Op::DrawPolygon {
                polygon: Polygon {
                    rings,
                    mode: PaintMode::Stroke,
                    winding_order: WindingOrder::NonZero,
                },
            });
            ops.push(Op::RestoreGraphicsState);
        }
    }

    fn push_image(
        &mut self,
        ops: &mut Vec<Op>,
        img: &ImagePrim,
        page_h: f32,
    ) -> Result<(), String> {
        let Some(asset) = self.assets.get(&img.asset) else {
            self.warnings.push(ExportWarning {
                code: "image_missing_asset".into(),
                message: format!("图片资源缺失：{}", img.asset),
                block: None,
            });
            return Ok(());
        };
        let entry = if let Some(e) = self.image_cache.get(&img.asset) {
            Some(e.clone())
        } else {
            let raw = RawImage {
                pixels: RawImageData::U8(asset.rgba.clone()),
                width: asset.width_px as usize,
                height: asset.height_px as usize,
                data_format: RawImageFormat::RGBA8,
                tag: Vec::new(),
            };
            let id = self.doc.add_image(&raw);
            self.images_embedded += 1;
            self.image_cache.insert(
                img.asset.clone(),
                (
                    id.clone(),
                    asset.width_px as usize,
                    asset.height_px as usize,
                ),
            );
            Some((id, asset.width_px as usize, asset.height_px as usize))
        };
        let Some((id, w_px, h_px)) = entry else {
            return Ok(());
        };
        if img.rect.w <= 0.0 || img.rect.h <= 0.0 || w_px == 0 || h_px == 0 {
            return Ok(());
        }
        let transform = XObjectTransform {
            translate_x: Some(Pt(img.rect.x)),
            translate_y: Some(Pt(page_h - img.rect.y - img.rect.h)),
            rotate: None,
            scale_x: Some(img.rect.w / w_px as f32),
            scale_y: Some(img.rect.h / h_px as f32),
            dpi: Some(72.0),
            no_auto_scale: false,
        };
        ops.push(Op::UseXobject { id, transform });
        Ok(())
    }
}

fn pdf_color(c: Rgba, bg: Rgba) -> Color {
    // PDF 设备 RGB 没有 alpha 通道：按页面底色把半透明色预先混合，保持 WYSIWYG 的柔和度。
    let a = c.a as f32 / 255.0;
    let bg_a = bg.a as f32 / 255.0;
    let bg_eff = if bg_a > 0.0 { bg_a } else { 1.0 };
    let blend = |fg: u8, under: u8| -> f32 {
        let fg = fg as f32 / 255.0;
        let under = under as f32 / 255.0 * bg_eff;
        ((fg * a + under * (1.0 - a)) / bg_eff).clamp(0.0, 1.0)
    };
    Color::Rgb(Rgb {
        r: blend(c.r, bg.r),
        g: blend(c.g, bg.g),
        b: blend(c.b, bg.b),
        icc_profile: None,
    })
}

fn rounded_rect_contour(rect: TreeRect, radius: f32) -> Vec<TreePoint> {
    let r = radius.min(rect.w * 0.5).min(rect.h * 0.5).max(0.0);
    let steps = 6usize;
    let mut pts = Vec::new();
    let corners = [
        (
            rect.x + r,
            rect.y + r,
            std::f32::consts::PI,
            1.5 * std::f32::consts::PI,
        ),
        (
            rect.right() - r,
            rect.y + r,
            1.5 * std::f32::consts::PI,
            2.0 * std::f32::consts::PI,
        ),
        (
            rect.right() - r,
            rect.bottom() - r,
            0.0,
            0.5 * std::f32::consts::PI,
        ),
        (
            rect.x + r,
            rect.bottom() - r,
            0.5 * std::f32::consts::PI,
            std::f32::consts::PI,
        ),
    ];
    for (cx, cy, a0, a1) in corners {
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let a = a0 + (a1 - a0) * t;
            pts.push(TreePoint::new(cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    pts
}
