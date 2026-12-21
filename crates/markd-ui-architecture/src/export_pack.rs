//! 架构图多格式导出：SVG 选项、位图（PNG/JPG）、HTML、POS、Word/PPT/Visio 包。
//!
//! Office / Visio 包都是最小可用的 OOXML（ZIP_STORED）结构，不依赖额外的压缩库。

use crate::{ArchitectureGraph, ArchitectureStyle};

/// SVG 导出选项。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SvgExportOptions {
    /// 是否把 Markdown 源码写进 `<metadata>`。
    pub embed_source: bool,
    /// 画布四周留白（世界坐标像素）。
    pub padding: f32,
    /// 是否使用透明背景（不画底色矩形）。
    pub transparent: bool,
}

impl Default for SvgExportOptions {
    fn default() -> Self {
        Self {
            embed_source: true,
            padding: 24.0,
            transparent: false,
        }
    }
}

/// 位图导出格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
}

/// 位图导出选项。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageOptions {
    /// 导出倍率（1x~4x）。
    pub scale: f32,
    /// 透明背景（JPG 不支持，自动忽略）。
    pub transparent: bool,
    /// 四周留白（世界坐标像素）。
    pub padding: f32,
    /// JPEG 质量（1~100）。
    pub quality: u8,
}

impl Default for ImageOptions {
    fn default() -> Self {
        Self {
            scale: 2.0,
            transparent: false,
            padding: 24.0,
            quality: 92,
        }
    }
}

/// HTML 导出选项。
#[derive(Clone, Debug, PartialEq)]
pub struct HtmlExportOptions {
    pub title: String,
    pub padding: f32,
    pub embed_source: bool,
    pub transparent: bool,
}

impl Default for HtmlExportOptions {
    fn default() -> Self {
        Self {
            title: "架构图".to_string(),
            padding: 24.0,
            embed_source: true,
            transparent: false,
        }
    }
}

/// 把图渲染成位图字节（PNG 或 JPEG）。
pub fn export_image(
    graph: &ArchitectureGraph,
    style: &ArchitectureStyle,
    format: ImageFormat,
    options: &ImageOptions,
) -> Option<Vec<u8>> {
    let transparent = options.transparent && matches!(format, ImageFormat::Png);
    let svg = graph.to_svg_with(
        style,
        SvgExportOptions {
            embed_source: false,
            padding: options.padding,
            transparent,
        },
    );
    rasterize_image(&svg, format, options.scale, options.quality)
}

/// 位图尺寸：(宽, 高) 像素，按 SVG 的 width/height 与倍率估算。
pub fn image_pixel_size(svg: &str, scale: f32) -> (u32, u32) {
    let (w, h) = svg_dimensions(svg);
    (
        (w * scale).round().max(1.0) as u32,
        (h * scale).round().max(1.0) as u32,
    )
}

/// 从 SVG 根元素的 width/height 属性读出逻辑尺寸。
pub fn svg_dimensions(svg: &str) -> (f32, f32) {
    let attr = |name: &str| -> Option<f32> {
        let key = format!("{name}=\"");
        let start = svg.find(&key)? + key.len();
        let end = svg[start..].find('"')? + start;
        svg[start..end].trim().parse::<f32>().ok()
    };
    (
        attr("width").unwrap_or(320.0),
        attr("height").unwrap_or(200.0),
    )
}

/// 用 resvg 把 SVG 栅格化并按格式编码。
pub fn rasterize_image(svg: &str, format: ImageFormat, scale: f32, quality: u8) -> Option<Vec<u8>> {
    use std::sync::{Arc, OnceLock};
    static FONTDB: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    let fontdb = FONTDB
        .get_or_init(|| {
            let mut db = resvg::usvg::fontdb::Database::new();
            db.load_system_fonts();
            Arc::new(db)
        })
        .clone();
    let options = resvg::usvg::Options {
        fontdb,
        ..Default::default()
    };
    let tree = resvg::usvg::Tree::from_data(svg.as_bytes(), &options).ok()?;
    let scale = scale.clamp(0.25, 4.0);
    let w = (tree.size().width() * scale).round().max(1.0) as u32;
    let h = (tree.size().height() * scale).round().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let mut rgba = pixmap.data().to_vec();
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            px[0] = ((px[0] as u32 * 255) / a).min(255) as u8;
            px[1] = ((px[1] as u32 * 255) / a).min(255) as u8;
            px[2] = ((px[2] as u32 * 255) / a).min(255) as u8;
        }
    }
    let mut out = std::io::Cursor::new(Vec::new());
    match format {
        ImageFormat::Png => {
            let img = image::RgbaImage::from_raw(w, h, rgba)?;
            image::DynamicImage::ImageRgba8(img)
                .write_to(&mut out, image::ImageFormat::Png)
                .ok()?;
        }
        ImageFormat::Jpeg => {
            // JPG 没有透明通道：透明区域铺白底。
            let mut rgb = Vec::with_capacity((w * h * 3) as usize);
            for px in rgba.chunks_exact(4) {
                let a = px[3] as u32;
                let blend = |c: u8| -> u8 { ((c as u32 * a + 255 * (255 - a)) / 255) as u8 };
                rgb.push(blend(px[0]));
                rgb.push(blend(px[1]));
                rgb.push(blend(px[2]));
            }
            let img = image::RgbImage::from_raw(w, h, rgb)?;
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                &mut out,
                quality.clamp(30, 100),
            );
            enc.encode_image(&image::DynamicImage::ImageRgb8(img))
                .ok()?;
        }
    }
    Some(out.into_inner())
}

/// 导出单文件 HTML（内嵌 SVG，可选标题与源码注释）。
pub fn export_html(
    graph: &ArchitectureGraph,
    style: &ArchitectureStyle,
    options: &HtmlExportOptions,
) -> String {
    let svg = graph.to_svg_with(
        style,
        SvgExportOptions {
            embed_source: options.embed_source,
            padding: options.padding,
            transparent: options.transparent,
        },
    );
    let title = xml_escape(options.title.trim());
    let title = if title.is_empty() {
        "架构图".to_string()
    } else {
        title
    };
    let bg = if options.transparent {
        "transparent".to_string()
    } else {
        color_hex(style.background)
    };
    format!(
        "<!doctype html>\n<html lang=\"zh-CN\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n<style>\nhtml,body{{margin:0;padding:0;background:{bg};}}\nbody{{min-height:100vh;display:flex;align-items:center;justify-content:center;}}\n.diagram{{padding:16px;max-width:100vw;box-sizing:border-box;}}\n.diagram svg{{display:block;max-width:100%;height:auto;}}\n</style>\n</head>\n<body>\n<div class=\"diagram\">\n{svg}\n</div>\n</body>\n</html>\n"
    )
}

/// 导出 POS 文件（Markd 自己的 .pos 包，JSON 内保存源码与 SVG 预览）。
pub fn export_pos(graph: &ArchitectureGraph, style: &ArchitectureStyle) -> String {
    let svg = graph.to_svg(style, false);
    let source = graph.to_source();
    format!(
        "{{\n  \"format\": \"markd-pos\",\n  \"version\": 1,\n  \"app\": \"Markd\",\n  \"source\": {},\n  \"svg\": {}\n}}\n",
        json_string(&source),
        json_string(&svg)
    )
}

/// Word 导出选项。
#[derive(Clone, Debug, PartialEq)]
pub struct OfficeExportOptions {
    pub title: String,
    pub scale: f32,
    pub padding: f32,
}

impl Default for OfficeExportOptions {
    fn default() -> Self {
        Self {
            title: "架构图".to_string(),
            scale: 2.0,
            padding: 24.0,
        }
    }
}

/// 生成 .docx：页面居中放一张架构图 PNG。
pub fn export_docx(
    graph: &ArchitectureGraph,
    style: &ArchitectureStyle,
    options: &OfficeExportOptions,
) -> Option<Vec<u8>> {
    let svg = graph.to_svg_with(
        style,
        SvgExportOptions {
            embed_source: false,
            padding: options.padding,
            transparent: false,
        },
    );
    let png = rasterize_image(&svg, ImageFormat::Png, options.scale, 92)?;
    let (w_px, h_px) = image_pixel_size(&svg, options.scale);
    // 1px = 9525 EMU；限制最大宽度 6 英寸（5486400 EMU），按比例缩放。
    let mut cx = w_px as i64 * 9525;
    let mut cy = h_px as i64 * 9525;
    let max_w = 5_486_400_i64;
    let max_h = 7_315_200_i64;
    if cx > max_w {
        cy = cy * max_w / cx;
        cx = max_w;
    }
    if cy > max_h {
        cx = cx * max_h / cy;
        cy = max_h;
    }
    let title = xml_escape(options.title.trim());
    let title_para = if title.is_empty() {
        String::new()
    } else {
        format!(
            "<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr><w:t>{title}</w:t></w:r></w:p>"
        )
    };
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><w:body>{title_para}<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"1\" name=\"架构图\"/><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"1\" name=\"image1.png\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"rId1\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p><w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\"/></w:sectPr></w:body></w:document>"
    );
    let mut zip = ZipWriter::new();
    zip.add(
        "[Content_Types].xml",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>",
    );
    zip.add(
        "_rels/.rels",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>",
    );
    zip.add("word/document.xml", document);
    zip.add(
        "word/_rels/document.xml.rels",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image1.png\"/></Relationships>",
    );
    zip.add("word/media/image1.png", png);
    Some(zip.finish())
}

/// 生成 .pptx：单页幻灯片，按比例居中放一张架构图 PNG。
pub fn export_pptx(
    graph: &ArchitectureGraph,
    style: &ArchitectureStyle,
    options: &OfficeExportOptions,
) -> Option<Vec<u8>> {
    let svg = graph.to_svg_with(
        style,
        SvgExportOptions {
            embed_source: false,
            padding: options.padding,
            transparent: false,
        },
    );
    let png = rasterize_image(&svg, ImageFormat::Png, options.scale, 92)?;
    let (w_px, h_px) = image_pixel_size(&svg, options.scale);
    let slide_w: i64 = 9_144_000;
    let slide_h: i64 = 6_858_000;
    let margin: i64 = 320_000;
    let max_w = slide_w - margin * 2;
    let max_h = slide_h - margin * 2;
    let mut cx = w_px as i64 * 9525;
    let mut cy = h_px as i64 * 9525;
    if cx > max_w {
        cy = cy * max_w / cx;
        cx = max_w;
    }
    if cy > max_h {
        cx = cx * max_h / cy;
        cy = max_h;
    }
    let off_x = (slide_w - cx) / 2;
    let off_y = (slide_h - cy) / 2;
    let ns_a = "http://schemas.openxmlformats.org/drawingml/2006/main";
    let ns_r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let ns_p = "http://schemas.openxmlformats.org/presentationml/2006/main";
    let mut zip = ZipWriter::new();
    zip.add(
        "[Content_Types].xml",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/><Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/><Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml\"/><Override PartName=\"/ppt/slides/slide1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/><Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/></Types>",
    );
    zip.add(
        "_rels/.rels",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/></Relationships>",
    );
    zip.add(
        "ppt/presentation.xml",
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:presentation xmlns:a=\"{ns_a}\" xmlns:r=\"{ns_r}\" xmlns:p=\"{ns_p}\"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId2\"/></p:sldIdLst><p:sldSz cx=\"{slide_w}\" cy=\"{slide_h}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>"
        ),
    );
    zip.add(
        "ppt/_rels/presentation.xml.rels",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide1.xml\"/></Relationships>",
    );
    zip.add(
        "ppt/slideMasters/slideMaster1.xml",
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:sldMaster xmlns:a=\"{ns_a}\" xmlns:r=\"{ns_r}\" xmlns:p=\"{ns_p}\"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst></p:sldMaster>"
        ),
    );
    zip.add(
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"../theme/theme1.xml\"/></Relationships>",
    );
    zip.add(
        "ppt/slideLayouts/slideLayout1.xml",
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:sldLayout xmlns:a=\"{ns_a}\" xmlns:r=\"{ns_r}\" xmlns:p=\"{ns_p}\" type=\"blank\" preserve=\"1\"><p:cSld name=\"Blank\"><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"
        ),
    );
    zip.add(
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"../slideMasters/slideMaster1.xml\"/></Relationships>",
    );
    zip.add(
        "ppt/theme/theme1.xml",
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<a:theme xmlns:a=\"{ns_a}\" name=\"Markd\"><a:themeElements><a:clrScheme name=\"Markd\"><a:dk1><a:sysClr val=\"windowText\" lastClr=\"000000\"/></a:dk1><a:lt1><a:sysClr val=\"window\" lastClr=\"FFFFFF\"/></a:lt1><a:dk2><a:srgbClr val=\"1F2937\"/></a:dk2><a:lt2><a:srgbClr val=\"F9FAFB\"/></a:lt2><a:accent1><a:srgbClr val=\"2563EB\"/></a:accent1><a:accent2><a:srgbClr val=\"10B981\"/></a:accent2><a:accent3><a:srgbClr val=\"F59E0B\"/></a:accent3><a:accent4><a:srgbClr val=\"EF4444\"/></a:accent4><a:accent5><a:srgbClr val=\"8B5CF6\"/></a:accent5><a:accent6><a:srgbClr val=\"06B6D4\"/></a:accent6><a:hlink><a:srgbClr val=\"0563C1\"/></a:hlink><a:folHlink><a:srgbClr val=\"954F72\"/></a:folHlink></a:clrScheme><a:fontScheme name=\"Markd\"><a:majorFont><a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:majorFont><a:minorFont><a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:minorFont></a:fontScheme><a:fmtScheme name=\"Markd\"><a:fillStyleLst><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"
        ),
    );
    zip.add(
        "ppt/slides/slide1.xml",
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:sld xmlns:a=\"{ns_a}\" xmlns:r=\"{ns_r}\" xmlns:p=\"{ns_p}\"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr><p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"架构图\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"rId2\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x=\"{off_x}\" y=\"{off_y}\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"
        ),
    );
    zip.add(
        "ppt/slides/_rels/slide1.xml.rels",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image1.png\"/></Relationships>",
    );
    zip.add("ppt/media/image1.png", png);
    Some(zip.finish())
}

/// 生成 .vsdx：单页 Visio 文档，页面里嵌入架构图 PNG。
pub fn export_vsdx(
    graph: &ArchitectureGraph,
    style: &ArchitectureStyle,
    options: &OfficeExportOptions,
) -> Option<Vec<u8>> {
    let svg = graph.to_svg_with(
        style,
        SvgExportOptions {
            embed_source: false,
            padding: options.padding,
            transparent: false,
        },
    );
    let png = rasterize_image(&svg, ImageFormat::Png, options.scale, 92)?;
    let (w_px, h_px) = image_pixel_size(&svg, options.scale);
    // 页面尺寸按图片像素换算成英寸（96 DPI），限制在 5~20 英寸内。
    let page_w = (w_px as f32 / 96.0).clamp(5.0, 20.0);
    let page_h = (h_px as f32 / 96.0).clamp(3.0, 20.0);
    let mut zip = ZipWriter::new();
    zip.add(
        "[Content_Types].xml",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Override PartName=\"/visio/document.xml\" ContentType=\"application/vnd.ms-visio.drawing.main+xml\"/><Override PartName=\"/visio/pages/pages.xml\" ContentType=\"application/vnd.ms-visio.pages+xml\"/><Override PartName=\"/visio/pages/page1.xml\" ContentType=\"application/vnd.ms-visio.page+xml\"/></Types>",
    );
    zip.add(
        "_rels/.rels",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/document\" Target=\"visio/document.xml\"/></Relationships>",
    );
    zip.add(
        "visio/document.xml",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<VisioDocument xmlns=\"http://schemas.microsoft.com/office/visio/2012/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xml:space=\"preserve\"><DocumentSettings TopPage=\"0\" DefaultTextStyle=\"0\" DefaultLineStyle=\"0\" DefaultFillStyle=\"0\" DefaultGuideStyle=\"0\"><GlueSettings>9</GlueSettings><SnapSettings>65847</SnapSettings><SnapExtensions>34</SnapExtensions><DynamicGridEnabled>1</DynamicGridEnabled><ProtectStyles>0</ProtectStyles><ProtectShapes>0</ProtectShapes><ProtectMasters>0</ProtectMasters><ProtectBkgnds>0</ProtectBkgnds></DocumentSettings><Colors><ColorEntry IX=\"0\" RGB=\"#000000\"/><ColorEntry IX=\"1\" RGB=\"#FFFFFF\"/></Colors><FaceNames><FaceName NameU=\"Calibri\" UnicodeRanges=\"-536859905 -1073732485 9 0\" CharSets=\"536871423 0\" Panos=\"2 15 5 2 2 2 4 3 2 4\" Flags=\"325\"/></FaceNames><StyleSheets><StyleSheet ID=\"0\" NameU=\"No Style\" Name=\"No Style\"><Cell N=\"LineWeight\" V=\"0.01041666666666667\"/><Cell N=\"FillForegnd\" V=\"#FFFFFF\"/></StyleSheet></StyleSheets></VisioDocument>",
    );
    zip.add(
        "visio/_rels/document.xml.rels",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/pages\" Target=\"pages/pages.xml\"/></Relationships>",
    );
    zip.add(
        "visio/pages/pages.xml",
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Pages xmlns=\"http://schemas.microsoft.com/office/visio/2012/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xml:space=\"preserve\"><Page ID=\"0\" Name=\"Page-1\" NameU=\"Page-1\" ViewScale=\"-1\" ViewCenterX=\"{cx:.4}\" ViewCenterY=\"{cy:.4}\"><PageSheet LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\"><Cell N=\"PageWidth\" V=\"{pw:.4}\"/><Cell N=\"PageHeight\" V=\"{ph:.4}\"/><Cell N=\"ShdwOffsetX\" V=\"0.1181\"/><Cell N=\"ShdwOffsetY\" V=\"-0.1181\"/><Cell N=\"PageScale\" V=\"1\" U=\"IN\"/><Cell N=\"DrawingScale\" V=\"1\" U=\"IN\"/><Cell N=\"DrawingSizeType\" V=\"0\"/><Cell N=\"DrawingScaleType\" V=\"0\"/><Cell N=\"InhibitSnap\" V=\"0\"/><Cell N=\"PageLockReplace\" V=\"0\" U=\"BOOL\"/><Cell N=\"PageLockDuplicate\" V=\"0\" U=\"BOOL\"/><Cell N=\"UIVisibility\" V=\"0\"/><Cell N=\"ShdwType\" V=\"0\"/><Cell N=\"PrintPageOrientation\" V=\"{orient}\"/></PageSheet><Rel r:id=\"rId1\"/></Page></Pages>",
            cx = page_w / 2.0,
            cy = page_h / 2.0,
            pw = page_w,
            ph = page_h,
            orient = if page_w >= page_h { 2 } else { 1 },
        ),
    );
    zip.add(
        "visio/pages/_rels/pages.xml.rels",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/page\" Target=\"page1.xml\"/></Relationships>",
    );
    zip.add(
        "visio/pages/page1.xml",
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<PageContents xmlns=\"http://schemas.microsoft.com/office/visio/2012/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xml:space=\"preserve\"><Shapes><Shape ID=\"1\" NameU=\"Sheet.1\" Name=\"Sheet.1\" Type=\"Foreign\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\"><Cell N=\"PinX\" V=\"{cx:.4}\"/><Cell N=\"PinY\" V=\"{cy:.4}\"/><Cell N=\"Width\" V=\"{pw:.4}\"/><Cell N=\"Height\" V=\"{ph:.4}\"/><Cell N=\"LocPinX\" V=\"{lx:.4}\"/><Cell N=\"LocPinY\" V=\"{ly:.4}\"/><Cell N=\"Angle\" V=\"0\"/><Cell N=\"FlipX\" V=\"0\"/><Cell N=\"FlipY\" V=\"0\"/><Cell N=\"ResizeMode\" V=\"0\"/><ForeignData ForeignDataId=\"{{D5E1A1B2-1111-4A2B-9C3D-000000000001}}\" Compressed=\"0\"><Rel r:id=\"rId1\"/></ForeignData></Shape></Shapes></PageContents>",
            cx = page_w / 2.0,
            cy = page_h / 2.0,
            pw = page_w,
            ph = page_h,
            lx = page_w / 2.0,
            ly = page_h / 2.0,
        ),
    );
    zip.add(
        "visio/pages/_rels/page1.xml.rels",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image1.png\"/></Relationships>",
    );
    zip.add("visio/media/image1.png", png);
    Some(zip.finish())
}

/// 仅含 STORED 条目的最小 ZIP 写入器（Office / Visio 包足够用）。
struct ZipWriter {
    entries: Vec<(String, Vec<u8>)>,
}

impl ZipWriter {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    fn add(&mut self, name: impl Into<String>, data: impl Into<Vec<u8>>) {
        self.entries.push((name.into(), data.into()));
    }

    fn finish(self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        let dos_time: u16 = 0;
        let dos_date: u16 = 0x21; // 1980-01-01
        for (name, data) in &self.entries {
            let offset = out.len() as u32;
            let crc = crc32(data);
            let len = data.len() as u32;
            let name_bytes = name.as_bytes();
            // Local file header
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 文件名
            out.extend_from_slice(&0u16.to_le_bytes()); // stored
            out.extend_from_slice(&dos_time.to_le_bytes());
            out.extend_from_slice(&dos_date.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(data);
            // Central directory entry
            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0x0800u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&dos_time.to_le_bytes());
            central.extend_from_slice(&dos_date.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&len.to_le_bytes());
            central.extend_from_slice(&len.to_le_bytes());
            central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes()); // extra
            central.extend_from_slice(&0u16.to_le_bytes()); // comment
            central.extend_from_slice(&0u16.to_le_bytes()); // disk
            central.extend_from_slice(&0u16.to_le_bytes()); // internal attr
            central.extend_from_slice(&0u32.to_le_bytes()); // external attr
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name_bytes);
        }
        let central_offset = out.len() as u32;
        let central_size = central.len() as u32;
        out.extend_from_slice(&central);
        // End of central directory
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(self.entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(self.entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&central_size.to_le_bytes());
        out.extend_from_slice(&central_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn color_hex(c: egui::Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
