//! 图片内嵌管线：缩放 + 无损 WebP + Bbse64 data URI。
//!
//! 目标是「单个 .md 文件分发，别人打开仍能看到预览」：图片必须以 data URI
//! 内嵌进架构图源码，不能引用外部文件或图床。Base64 会膨胀 33%，所以先用
//! 无损 WebP（比 PNG 小很多）压缩，并把超宽截图缩到 `MAX_WIDTH`。
//!
//! 无损 WebP 由 `image` crate 0.25 的 `WebPEncoder::new_lossless` 提供，
//! 零新增依赖；同步处理，对常见截图/照片是毫秒级，不阻塞 UI。

use base64::Engine as _;
use std::io::Cursor;

/// 超过这个宽度的图片等比缩小：画布上 1080px 已足够清晰。
pub const MAX_WIDTH: u32 = 1080;

/// 图片处理结果：内嵌 data URI + 宽高比 + 字节数（供测试/提示）。
#[derive(Clone, Debug, PartialEq)]
pub struct ProcessedImage {
    pub data_uri: String,
    /// 高/宽比，供图片节点按宽高比定尺寸。
    pub aspect: f32,
    /// 缩放后宽度。
    pub width: u32,
    /// 缩放后高度。
    pub height: u32,
    /// WebP 编码后字节数。
    pub bytes: usize,
}

/// 把图片字节处理成可内嵌的 data URI：超宽等比缩小 → 无损 WebP → Base64。
///
/// 失败返回 `Err(消息)`，调用方据此提示用户。
pub fn process_image(bytes: &[u8]) -> Result<ProcessedImage, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("图片解码失败：{e}"))?;
    let (orig_w, orig_h) = (img.width(), img.height());
    if orig_w == 0 || orig_h == 0 {
        return Err("图片尺寸无效".to_string());
    }

    // thumbnail 是「只缩小」的快速路径，比 resize 快，适合大截图。
    let img = if orig_w > MAX_WIDTH {
        img.thumbnail(MAX_WIDTH, u32::MAX)
    } else {
        img
    };
    let (w, h) = (img.width(), img.height());

    let rgba = img.to_rgba8();
    let mut webp = Cursor::new(Vec::new());
    image::codecs::webp::WebPEncoder::new_lossless(&mut webp)
        .encode(rgba.as_raw(), w, h, image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("WebP 编码失败：{e}"))?;
    let webp_bytes = webp.into_inner();

    let encoded = base64::engine::general_purpose::STANDARD.encode(&webp_bytes);
    Ok(ProcessedImage {
        data_uri: format!("data:image/webp;base64,{encoded}"),
        aspect: h as f32 / w as f32,
        width: w,
        height: h,
        bytes: webp_bytes.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 造一张纯色 PNG（无需外部素材），验证管线输出合法 data URI。
    fn solid_png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 100, 50, 255]));
        let mut buf = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        buf.into_inner()
    }

    #[test]
    fn small_image_becomes_webp_data_uri() {
        let out = process_image(&solid_png(100, 50)).unwrap();
        assert!(out.data_uri.starts_with("data:image/webp;base64,"));
        assert_eq!(out.width, 100);
        assert_eq!(out.height, 50);
        assert!((out.aspect - 0.5).abs() < 0.01);
        assert!(out.bytes > 0);
    }

    #[test]
    fn wide_image_is_scaled_down_keeping_aspect() {
        let out = process_image(&solid_png(2000, 1000)).unwrap();
        assert_eq!(out.width, MAX_WIDTH);
        assert_eq!(out.height, MAX_WIDTH / 2);
        assert!((out.aspect - 0.5).abs() < 0.01);
        // Base64 部分应能解码回 WebP 字节。
        let b64 = out
            .data_uri
            .strip_prefix("data:image/webp;base64,")
            .unwrap();
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap();
        assert_eq!(decoded.len(), out.bytes);
        // 产物本身能被 image 解码（保证别人打开能看到）。
        let img = image::load_from_memory(&decoded).unwrap();
        assert_eq!(img.width(), MAX_WIDTH);
    }

    #[test]
    fn invalid_bytes_return_error() {
        assert!(process_image(b"not an image").is_err());
    }
}

/// 把位图字节矢量化成 SVG 字符串（纯 Rust vtracer）。
/// 同步版本供测试/小图使用；UI 层会包到后台线程里异步调用。
pub fn raster_to_svg(bytes: &[u8], preset: vtracer::Preset) -> Result<String, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("图片解码失败：{e}"))?;
    let rgba = img.to_rgba8();
    let (w, h) = (rgba.width(), rgba.height());
    let color_image = vtracer::ColorImage {
        pixels: rgba.as_raw().clone(),
        width: w as usize,
        height: h as usize,
    };
    let config = vtracer::Config::from_preset(preset);
    let pipeline = config
        .build()
        .map_err(|e| format!("矢量化管道构建失败：{e}"))?;
    pipeline
        .to_svg(&color_image)
        .map_err(|e| format!("矢量化失败：{e}"))
}

/// 把 SVG 字符串包成可内嵌的 data URI（沿用 ArchImage 的单文件机制）。
pub fn svg_to_data_uri(svg: &str) -> String {
    let encoded = base64::engine::general_purpose::STANDARD.encode(svg.as_bytes());
    format!("data:image/svg+xml;base64,{encoded}")
}

#[cfg(test)]
mod svg_tests {
    use super::*;

    fn solid_png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 100, 50, 255]));
        let mut buf = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        buf.into_inner()
    }

    #[test]
    fn raster_to_svg_produces_valid_svg() {
        let svg = raster_to_svg(&solid_png(60, 40), vtracer::Preset::Poster).unwrap();
        assert!(
            svg.contains("<svg"),
            "输出应是 SVG：{}",
            &svg[..svg.len().min(100)]
        );
        let uri = svg_to_data_uri(&svg);
        assert!(uri.starts_with("data:image/svg+xml;base64,"));
        // 解码回来应等于原 SVG。
        let b64 = uri.strip_prefix("data:image/svg+xml;base64,").unwrap();
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap();
        assert_eq!(String::from_utf8(decoded).unwrap(), svg);
    }
}

/// 把内嵌 data URI 解码成 egui 可直接上传的 ColorImage。
/// 支持 WebP（image crate）和 SVG（resvg 栅格化到合理分辨率）。
pub fn decode_image_uri(uri: &str) -> Option<egui::ColorImage> {
    use base64::Engine as _;
    if let Some(b64) = uri.strip_prefix("data:image/webp;base64,") {
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
        let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
        let (w, h) = (img.width(), img.height());
        return Some(egui::ColorImage::from_rgba_unmultiplied(
            [w as usize, h as usize],
            img.as_raw(),
        ));
    }
    if let Some(b64) = uri.strip_prefix("data:image/svg+xml;base64,") {
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
        let svg = String::from_utf8(bytes).ok()?;
        let tree =
            resvg::usvg::Tree::from_data(svg.as_bytes(), &resvg::usvg::Options::default()).ok()?;
        let size = tree.size();
        // 栅格化到最多 1024px，兼顾清晰度与显存/速度。
        let scale = (1024.0_f32 / size.width().max(size.height()).max(1.0)).min(2.0);
        let px_w = (size.width() * scale).round().max(1.0) as u32;
        let px_h = (size.height() * scale).round().max(1.0) as u32;
        let mut pixmap = resvg::tiny_skia::Pixmap::new(px_w, px_h)?;
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        return Some(egui::ColorImage::from_rgba_premultiplied(
            [px_w as usize, px_h as usize],
            pixmap.data(),
        ));
    }
    None
}

/// 后台矢量化任务：主线程读 progress 显示进度、取 result 插入节点。
/// 用 Arc 跨线程共享，egui 每帧轮询即可，无需 channel。
#[derive(Clone, Debug)]
pub struct SvgConvertJob {
    pub progress: std::sync::Arc<std::sync::atomic::AtomicU32>,
    pub result: std::sync::Arc<std::sync::Mutex<Option<Result<(String, f32), String>>>>,
}

impl SvgConvertJob {
    pub fn progress(&self) -> f32 {
        self.progress.load(std::sync::atomic::Ordering::Relaxed) as f32 / 100.0
    }

    pub fn take_result(&self) -> Option<Result<(String, f32), String>> {
        self.result.lock().ok()?.take()
    }
}

/// 启动后台线程把位图字节矢量化成 SVG。立即返回任务句柄供 UI 轮询。
pub fn start_svg_convert(bytes: Vec<u8>) -> SvgConvertJob {
    let preset = vtracer::Preset::Poster;
    use std::sync::atomic::{AtomicU32, Ordering};
    let job = SvgConvertJob {
        progress: std::sync::Arc::new(AtomicU32::new(0)),
        result: std::sync::Arc::new(std::sync::Mutex::new(None)),
    };
    let progress = job.progress.clone();
    let result = job.result.clone();
    std::thread::spawn(move || {
        let run = || -> Result<(String, f32), String> {
            let img = image::load_from_memory(&bytes).map_err(|e| format!("图片解码失败：{e}"))?;
            let rgba = img.to_rgba8();
            let (w, h) = (rgba.width(), rgba.height());
            let aspect = h as f32 / w as f32;
            let color_image = vtracer::ColorImage {
                pixels: rgba.as_raw().clone(),
                width: w as usize,
                height: h as usize,
            };
            let config = vtracer::Config::from_preset(preset);
            let pipeline = config
                .build()
                .map_err(|e| format!("矢量化管道构建失败：{e}"))?;
            let cancel = vtracer::CancelToken::new();
            let seg = pipeline
                .segment_with_progress(&color_image, &cancel, &mut |p| {
                    let v = (p.fraction.clamp(0.0, 1.0) * 60.0) as u32;
                    progress.fetch_max(v, Ordering::Relaxed);
                })
                .map_err(|e| format!("矢量化失败：{e}"))?;
            let doc = pipeline
                .finish_with_progress(&seg, &cancel, &mut |p| {
                    let base = match p.phase {
                        vtracer::Phase::Compose => 60.0,
                        vtracer::Phase::Optimize => 90.0,
                        vtracer::Phase::Segment => 0.0,
                    };
                    let span = match p.phase {
                        vtracer::Phase::Compose => 30.0,
                        vtracer::Phase::Optimize => 10.0,
                        vtracer::Phase::Segment => 60.0,
                    };
                    let v = (base + p.fraction.clamp(0.0, 1.0) * span) as u32;
                    progress.fetch_max(v, Ordering::Relaxed);
                })
                .map_err(|e| format!("矢量化失败：{e}"))?;
            let svg = pipeline.writer.write(&doc);
            Ok((svg, aspect))
        };
        if let Ok(mut slot) = result.lock() {
            *slot = Some(run());
        }
        progress.store(100, Ordering::Relaxed);
    });
    job
}

#[cfg(test)]
mod async_svg_tests {
    use super::*;

    #[test]
    fn background_svg_convert_delivers_result() {
        let img = image::RgbaImage::from_pixel(80, 60, image::Rgba([30, 120, 200, 255]));
        let mut buf = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        let job = start_svg_convert(buf.into_inner());
        // 轮询等待后台完成（最多 5 秒）。
        let mut result = None;
        for _ in 0..500 {
            if let Some(r) = job.take_result() {
                result = Some(r);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let (svg, aspect) = result.expect("后台矢量化应在 5 秒内完成").unwrap();
        assert!(svg.contains("<svg"));
        assert!(
            (aspect - 0.75).abs() < 0.01,
            "高/宽比应约 0.75，实际 {aspect}"
        );
        assert_eq!(job.progress(), 1.0, "完成后进度应为 100%");

        // 产出的 SVG data URI 能被解码成纹理数据。
        let uri = svg_to_data_uri(&svg);
        assert!(
            decode_image_uri(&uri).is_some(),
            "SVG data URI 应可被栅格化"
        );
    }
}
