use crate::prelude::*;
use super::*;


/// 旧的预览接口：只要单击行号时用得上，新编辑器直接用 `mindmap_canvas`。
#[allow(dead_code)]
pub fn mindmap_preview(
    ui: &mut egui::Ui,
    code: &str,
    theme: &Theme,
    selected_line: Option<usize>,
) -> Option<usize> {
    mindmap_canvas(
        ui,
        code,
        theme,
        &parse_mind_style(code),
        selected_line,
        false,
        1.0,
        None,
        None,
    )
    .clicked
    .map(|h| h.line)
}

/// 系统字体只加载一次：导出弹窗的预览与 PNG / JPG 导出共用同一个字体库。
pub fn export_fontdb() -> Arc<resvg::usvg::fontdb::Database> {
    static FONTDB: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    FONTDB
        .get_or_init(|| {
            let mut db = resvg::usvg::fontdb::Database::new();
            db.load_system_fonts();
            Arc::new(db)
        })
        .clone()
}

/// 把 SVG 栅格化为预乘 RGBA。`scale` 是相对 SVG 尺寸的倍率。
/// 返回 (宽, 高, 像素)；解析或渲染失败时返回 None。
pub fn rasterize_svg(svg: &str, scale: f32) -> Option<(u32, u32, Vec<u8>)> {
    let options = resvg::usvg::Options {
        fontdb: export_fontdb(),
        ..Default::default()
    };
    let tree = resvg::usvg::Tree::from_data(svg.as_bytes(), &options).ok()?;
    let scale = scale.clamp(0.1, 8.0);
    let w = (tree.size().width() * scale).round().max(1.0) as u32;
    let h = (tree.size().height() * scale).round().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some((w, h, pixmap.data().to_vec()))
}

/// resvg 输出预乘 RGBA，编码 / 剪贴板需要未预乘的直通 RGBA。
pub fn straight_rgba(data: &[u8]) -> Vec<u8> {
    let mut out = data.to_vec();
    for px in out.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            px[0] = ((px[0] as u32 * 255) / a).min(255) as u8;
            px[1] = ((px[1] as u32 * 255) / a).min(255) as u8;
            px[2] = ((px[2] as u32 * 255) / a).min(255) as u8;
        }
    }
    out
}

/// 把预乘 RGBA 编码成 PNG。
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let img = image::RgbaImage::from_raw(width, height, straight_rgba(rgba))?;
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut out, image::ImageFormat::Png)
        .ok()?;
    Some(out.into_inner())
}

/// 把预乘 RGBA 合成到白底后编码成 JPEG（JPEG 不支持透明通道）。
pub fn encode_jpeg(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    use image::ImageEncoder;
    let mut rgb = Vec::with_capacity((width as usize) * (height as usize) * 3);
    for px in rgba.chunks_exact(4) {
        let a = px[3] as u32;
        if a == 0 {
            rgb.extend_from_slice(&[255, 255, 255]);
            continue;
        }
        let r = ((px[0] as u32 * 255) / a).min(255);
        let g = ((px[1] as u32 * 255) / a).min(255);
        let b = ((px[2] as u32 * 255) / a).min(255);
        let blend = |v: u32| ((v * a + 255 * (255 - a)) / 255) as u8;
        rgb.extend_from_slice(&[blend(r), blend(g), blend(b)]);
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)
        .write_image(
            &rgb,
            width,
            height,
            image::ExtendedColorType::Rgb8,
        )
        .ok()?;
    Some(out)
}
