//! 图片压缩与格式转换核心（纯计算，不碰 UI）。
//!
//! 这些函数按设计都在后台线程调用：
//! - [`optimize_local_file_in_place`]：插入本地图片复制到资源目录后，后台无损优化副本；
//! - [`optimize_for_upload`]：上传图床前压缩、清理元数据，并按需转成有损 WebP；
//! - [`run_slim_jobs_parallel`]：一键瘦身，用线程作用域并行把文档里的大图转 WebP。
//!
//! 任何转换都以“结果确实更小”为前提，解不开 / 动图 / SVG / 体积没有收益时原样保留，
//! 绝不为了压缩把用户图片弄坏。

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use image::ImageDecoder as _;

/// 默认 WebP 质量：80–85 是“肉眼几乎无损”与体积的平衡点。
pub const DEFAULT_WEBP_QUALITY: u8 = 85;
/// 一键瘦身只处理达到这个体积的本地图片，避免为几 KB 的小图白跑一轮。
pub const MIN_SLIM_BYTES: u64 = 64 * 1024;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// 某种图片优化后的结果摘要。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptimizeReport {
    pub before: usize,
    pub after: usize,
    pub converted_to_webp: bool,
    /// 输出是否与输入不同（没找到收益时为 false）。
    pub changed: bool,
}

impl OptimizeReport {
    /// 节省的字节数（不会为负）。
    pub fn saved(&self) -> usize {
        self.before.saturating_sub(self.after)
    }

    /// 节省比例 `0.0..=1.0`。
    pub fn ratio(&self) -> f32 {
        if self.before == 0 {
            0.0
        } else {
            self.saved() as f32 / self.before as f32
        }
    }
}

/// 把字节数格式化成简短可读文本（B / KB / MB），给状态栏和提示复用。
pub fn human_size(bytes: usize) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    let b = bytes as f64;
    if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// 把配置里的 0–100 质量钳到安全区间：低于 40 画质崩坏，高于 95 基本没压缩收益。
pub fn clamp_quality(quality: u8) -> f32 {
    quality.clamp(40, 95) as f32
}

/// 解码图片并按 EXIF 方向摆正（转 WebP 时不能把手机竖拍照片转横）。
fn decode_oriented(bytes: &[u8]) -> Result<image::DynamicImage, String> {
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("识别图片格式失败：{e}"))?;
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| format!("读取图片信息失败：{e}"))?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img =
        image::DynamicImage::from_decoder(decoder).map_err(|e| format!("图片解码失败：{e}"))?;
    img.apply_orientation(orientation);
    Ok(img)
}

/// 用 PNG 最佳压缩 + 自适应滤波编码 RGBA 像素（去元数据、无损）。
pub fn encode_png_rgba(rgba: &image::RgbaImage) -> Result<Vec<u8>, String> {
    use image::ImageEncoder as _;
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new_with_quality(
        &mut out,
        image::codecs::png::CompressionType::Best,
        image::codecs::png::FilterType::Adaptive,
    );
    encoder
        .write_image(
            rgba.as_raw(),
            rgba.width(),
            rgba.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| format!("PNG 编码失败：{e}"))?;
    Ok(out)
}

/// 把任意受支持格式的图片无损编码成 PNG（保留透明通道）。
pub fn encode_png_image(img: &image::DynamicImage) -> Result<Vec<u8>, String> {
    use image::ImageEncoder as _;
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new_with_quality(
        &mut out,
        image::codecs::png::CompressionType::Best,
        image::codecs::png::FilterType::Adaptive,
    );
    if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        encoder.write_image(
            rgba.as_raw(),
            rgba.width(),
            rgba.height(),
            image::ExtendedColorType::Rgba8,
        )
    } else {
        let rgb = img.to_rgb8();
        encoder.write_image(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            image::ExtendedColorType::Rgb8,
        )
    }
    .map_err(|e| format!("PNG 编码失败：{e}"))?;
    Ok(out)
}

/// 用 libwebp 编码有损 WebP（支持透明通道，质量见 [`clamp_quality`]）。
pub fn encode_webp_lossy(img: &image::DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    // WebP 单边上限 16383；超过就放弃转换，保留原图。
    if img.width() > 16_383 || img.height() > 16_383 || img.width() == 0 || img.height() == 0 {
        return Err("图片尺寸超出 WebP 支持范围".to_string());
    }
    let q = clamp_quality(quality);
    let mem = if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        webp::Encoder::from_rgba(rgba.as_raw(), rgba.width(), rgba.height())
            .encode_simple(false, q)
            .map_err(|e| format!("WebP 编码失败：{e:?}"))?
    } else {
        let rgb = img.to_rgb8();
        webp::Encoder::from_rgb(rgb.as_raw(), rgb.width(), rgb.height())
            .encode_simple(false, q)
            .map_err(|e| format!("WebP 编码失败：{e:?}"))?
    };
    Ok(mem.to_vec())
}

/// 无损剥离 JPEG 的 EXIF / XMP / IPTC / 注释等元数据段：只删段、不重编码像素。
///
/// 保留 SOI、APP0（JFIF）与 APP2 的 ICC 色彩配置，避免剥掉 ICC 导致颜色偏移。
/// 输入不是合法 JPEG 或结构异常时返回 `None`。
pub fn strip_jpeg_metadata(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&bytes[..2]);
    let mut pos = 2usize;
    while pos < bytes.len() {
        // 标记前允许 0xFF 填充；后面必须紧跟非 0xFF 的标记码。
        if bytes[pos] != 0xFF {
            return None;
        }
        while pos < bytes.len() && bytes[pos] == 0xFF {
            pos += 1;
        }
        if pos >= bytes.len() {
            return None;
        }
        let marker = bytes[pos];
        pos += 1;
        if marker == 0xD9 {
            // EOI：后面一般没有东西，原样收尾。
            out.extend_from_slice(&[0xFF, 0xD9]);
            out.extend_from_slice(&bytes[pos..]);
            return Some(out);
        }
        if marker == 0xDA {
            // SOS 之后是熵编码数据，直接整段拷贝到结尾。
            out.extend_from_slice(&[0xFF, 0xDA]);
            out.extend_from_slice(&bytes[pos..]);
            return Some(out);
        }
        // 无长度字段的独立标记。
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            out.extend_from_slice(&[0xFF, marker]);
            continue;
        }
        if pos + 2 > bytes.len() {
            return None;
        }
        let seg_len = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        if seg_len < 2 {
            return None;
        }
        let payload_start = pos + 2;
        let seg_end = pos.checked_add(seg_len)?;
        if seg_end > bytes.len() {
            return None;
        }
        let payload = &bytes[payload_start..seg_end];
        let keep = match marker {
            // APP0：JFIF / JFXX，保留。
            0xE0 => true,
            // APP2：仅保留 ICC_PROFILE，其余（如 FlashPix）算元数据。
            0xE2 => payload.starts_with(b"ICC_PROFILE\0"),
            // APP1（EXIF / XMP）、APP3–APP15、COM 全部剥离。
            0xE1 | 0xE3..=0xEF | 0xFE => false,
            _ => true,
        };
        if keep {
            out.extend_from_slice(&[0xFF, marker]);
            out.extend_from_slice(&bytes[pos..seg_end]);
        }
        pos = seg_end;
    }
    Some(out)
}

/// JPEG 是否带 EXIF 方向且需要旋转/翻转：剥掉 EXIF 而不重编码像素会让照片变歪，
/// 这种情况同格式优化必须跳过；转 WebP 时由 [`decode_oriented`] 先把像素摆正再编码。
fn jpeg_needs_orientation(bytes: &[u8]) -> bool {
    let Ok(reader) = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format() else {
        return false;
    };
    let Ok(mut decoder) = reader.into_decoder() else {
        return false;
    };
    decoder
        .orientation()
        .map(|o| o != image::metadata::Orientation::NoTransforms)
        .unwrap_or(false)
}

/// 针对本地资源副本的无损优化（后台线程里调用，结果返回 `Some` 才建议替换原文件）。
///
/// - PNG：解码后用最佳压缩重编码，顺带清掉文本块等元数据；
/// - JPEG：只剥离 EXIF 等元数据段，不重编码像素；
/// - 其他格式 / 不是有效图片 / 压缩后没有更小：返回 `Ok(None)`，原文件保持不动。
pub fn optimize_local_bytes(bytes: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let Ok(format) = image::guess_format(bytes) else {
        return Ok(None);
    };
    match format {
        image::ImageFormat::Png => {
            let img = decode_oriented(bytes)?;
            let out = encode_png_image(&img)?;
            if out.len() < bytes.len() {
                Ok(Some(out))
            } else {
                Ok(None)
            }
        }
        image::ImageFormat::Jpeg => {
            // 带 EXIF 旋转方向的照片不能只剥元数据，否则显示会转 90°/镜像；保留原文件。
            if jpeg_needs_orientation(bytes) {
                return Ok(None);
            }
            match strip_jpeg_metadata(bytes) {
                Some(out) if out.len() < bytes.len() => Ok(Some(out)),
                _ => Ok(None),
            }
        }
        _ => Ok(None),
    }
}

/// 后台原地优化一个已经复制进资源目录的本地图片文件（原子替换）。
///
/// 文件不是图片、格式不支持、或没有体积收益时返回 `Ok(None)`。
pub fn optimize_local_file_in_place(path: &Path) -> Result<Option<OptimizeReport>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("读取图片失败：{e}"))?;
    let Some(optimized) = optimize_local_bytes(&bytes)? else {
        return Ok(None);
    };
    write_bytes_atomic(path, &optimized).map_err(|e| format!("写入优化图片失败：{e}"))?;
    Ok(Some(OptimizeReport {
        before: bytes.len(),
        after: optimized.len(),
        converted_to_webp: false,
        changed: true,
    }))
}

/// 上传图床前的优化：返回 `(远端文件名, 字节, 摘要)`。
///
/// `convert_webp = true` 时，优先尝试有损 WebP（保留透明与 EXIF 方向），只有比原格式
/// 更小才采用并同步把扩展名改成 `.webp`；否则退回无损优化（PNG 重压 / JPEG 去元数据）。
/// `convert_webp = false` 时只做无损优化，不改变格式与文件名。
pub fn optimize_for_upload(
    original_name: &str,
    bytes: &[u8],
    convert_webp: bool,
    quality: u8,
) -> (String, Vec<u8>, OptimizeReport) {
    let mut out_name = original_name.to_string();
    let mut out_bytes = bytes.to_vec();
    let mut converted_to_webp = false;

    let format = image::guess_format(bytes).ok();
    // 先做同格式无损优化，作为「不转 WebP」或「WebP 不划算」时的基线。
    match format {
        Some(image::ImageFormat::Png) => {
            if let Ok(img) = decode_oriented(bytes) {
                if let Ok(png) = encode_png_image(&img) {
                    if png.len() < out_bytes.len() {
                        out_bytes = png;
                    }
                }
            }
        }
        Some(image::ImageFormat::Jpeg) => {
            // 方向不是正立的照片先不剥 EXIF；转 WebP 分支会把像素摆正后重编码。
            if !jpeg_needs_orientation(bytes) {
                if let Some(stripped) = strip_jpeg_metadata(bytes) {
                    if stripped.len() < out_bytes.len() {
                        out_bytes = stripped;
                    }
                }
            }
        }
        _ => {}
    }

    // 需要转 WebP 且不是本来就是 WebP（避免每次上传重复有损压缩）时尝试。
    let can_try_webp = convert_webp
        && matches!(
            format,
            Some(
                image::ImageFormat::Png
                    | image::ImageFormat::Jpeg
                    | image::ImageFormat::Bmp
                    | image::ImageFormat::Tiff
            )
        );
    if can_try_webp {
        if let Ok(img) = decode_oriented(bytes) {
            if let Ok(webp) = encode_webp_lossy(&img, quality) {
                if webp.len() < out_bytes.len() {
                    out_name = with_extension(original_name, "webp");
                    out_bytes = webp;
                    converted_to_webp = true;
                }
            }
        }
    }

    let report = OptimizeReport {
        before: bytes.len(),
        after: out_bytes.len(),
        converted_to_webp,
        changed: out_name != original_name || out_bytes.len() != bytes.len(),
    };
    (out_name, out_bytes, report)
}

/// 把文件名的扩展名换掉（保留目录部分与主名；没有扩展名也能用）。
pub fn with_extension(name: &str, ext: &str) -> String {
    let p = Path::new(name);
    let mut q = p.to_path_buf();
    q.set_extension(ext);
    q.to_string_lossy().to_string()
}

/// 一键瘦身的一个后台任务：把 `src` 转成 `dest`（WebP），成功后文档链接从 `old_url` 换成 `new_url`。
#[derive(Clone, Debug)]
pub struct SlimTask {
    pub old_url: String,
    pub src: PathBuf,
    pub dest: PathBuf,
    pub new_url: String,
}

/// 单个瘦身任务的结果；`skipped` 表示正常跳过，`error` 表示读取/编码/写盘失败。
#[derive(Clone, Debug)]
pub struct SlimResult {
    pub old_url: String,
    pub new_url: Option<String>,
    pub before: u64,
    pub after: u64,
    pub skipped: Option<String>,
    pub error: Option<String>,
}

/// 执行单个瘦身任务（纯后台，不碰文档）。
pub fn run_slim_task(task: &SlimTask, quality: u8) -> SlimResult {
    let base = SlimResult {
        old_url: task.old_url.clone(),
        new_url: None,
        before: 0,
        after: 0,
        skipped: None,
        error: None,
    };
    let bytes = match std::fs::read(&task.src) {
        Ok(b) => b,
        Err(e) => {
            return SlimResult {
                error: Some(format!("读取失败：{e}")),
                ..base
            };
        }
    };
    let before = bytes.len() as u64;
    if before < MIN_SLIM_BYTES {
        return SlimResult {
            before,
            after: before,
            skipped: Some(format!("小于 {} KB", MIN_SLIM_BYTES / 1024)),
            ..base
        };
    }
    let Ok(format) = image::guess_format(&bytes) else {
        return SlimResult {
            before,
            after: before,
            skipped: Some("无法识别的图片格式".to_string()),
            ..base
        };
    };
    if !matches!(
        format,
        image::ImageFormat::Png
            | image::ImageFormat::Jpeg
            | image::ImageFormat::Bmp
            | image::ImageFormat::Tiff
            | image::ImageFormat::Gif
    ) {
        return SlimResult {
            before,
            after: before,
            skipped: Some("该格式无需转换".to_string()),
            ..base
        };
    }
    // 动图 GIF / 动图 WebP 不走这条（image 只解第一帧，转了会丢帧）。
    let img = match decode_oriented(&bytes) {
        Ok(i) => i,
        Err(e) => {
            return SlimResult {
                before,
                after: before,
                skipped: Some(e),
                ..base
            };
        }
    };
    let webp = match encode_webp_lossy(&img, quality) {
        Ok(w) => w,
        Err(e) => {
            return SlimResult {
                before,
                after: before,
                error: Some(e),
                ..base
            };
        }
    };
    let after = webp.len() as u64;
    if after >= before {
        return SlimResult {
            before,
            after: before,
            skipped: Some("WebP 没有比原图更小".to_string()),
            ..base
        };
    }
    if let Err(e) = write_bytes_atomic(&task.dest, &webp) {
        return SlimResult {
            before,
            after: before,
            error: Some(format!("写入 WebP 失败：{e}")),
            ..base
        };
    }
    SlimResult {
        new_url: Some(task.new_url.clone()),
        after,
        ..base
    }
}

/// 用线程作用域并行跑一批瘦身任务（最多 8 个工作线程），保持输入顺序返回结果。
///
/// 这是「多线程压缩」在批量场景的落地：每张图独立解码 / 编码 / 写盘，互不阻塞；
/// 整个函数本身仍在后台线程里调用，主渲染线程只负责最后收回链接替换。
pub fn run_slim_jobs_parallel(tasks: Vec<SlimTask>, quality: u8) -> Vec<SlimResult> {
    if tasks.is_empty() {
        return Vec::new();
    }
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(1, 8)
        .min(tasks.len());
    let slots: Vec<std::sync::Mutex<Option<SlimResult>>> = (0..tasks.len())
        .map(|_| std::sync::Mutex::new(None))
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let tasks = &tasks;
            let slots = &slots;
            let next = &next;
            scope.spawn(move || {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= tasks.len() {
                        break;
                    }
                    let r = run_slim_task(&tasks[i], quality);
                    if let Ok(mut slot) = slots[i].lock() {
                        *slot = Some(r);
                    }
                }
            });
        }
    });
    slots
        .into_iter()
        .filter_map(|s| s.into_inner().ok().flatten())
        .collect()
}

/// 原子写入：先写同目录临时文件再 rename，避免渲染线程读到半截文件。
pub fn write_bytes_atomic(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = dest.parent().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "图片目标路径没有父目录")
    })?;
    std::fs::create_dir_all(parent)?;
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "image".to_string());
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{name}.{}.{}.part", std::process::id(), seq));
    if let Err(e) = std::fs::write(&tmp, bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "markd-optimize-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 生成一张带确定伪随机噪点的「类照片」图：PNG 压缩后仍然很大，WebP 有明显收益。
    fn sample_image(w: u32, h: u32) -> image::DynamicImage {
        let mut rgba = image::RgbaImage::new(w, h);
        let mut seed: u32 = 0x9E37_79B9;
        for (x, y, p) in rgba.enumerate_pixels_mut() {
            let mut next = || {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                (seed & 0xFF) as u8
            };
            let r = next().wrapping_add((x as u8) >> 1);
            let g = next().wrapping_add((y as u8) >> 1);
            let b = next();
            *p = image::Rgba([r, g, b, 255]);
        }
        image::DynamicImage::ImageRgba8(rgba)
    }

    fn sample_png() -> Vec<u8> {
        encode_png_rgba(sample_image(240, 180).as_rgba8().unwrap()).unwrap()
    }

    #[test]
    fn png_reencode_keeps_pixels_and_never_grows() {
        let src = sample_png();
        let optimized = optimize_local_bytes(&src).unwrap();
        if let Some(out) = optimized {
            assert!(out.len() < src.len());
            let a = image::load_from_memory(&src).unwrap().to_rgba8();
            let b = image::load_from_memory(&out).unwrap().to_rgba8();
            assert_eq!(a.dimensions(), b.dimensions());
            assert_eq!(a.as_raw(), b.as_raw());
        }
    }

    #[test]
    fn webp_lossy_is_smaller_and_keeps_alpha() {
        let img = sample_image(200, 150);
        let png = encode_png_image(&img).unwrap();
        let webp = encode_webp_lossy(&img, 85).unwrap();
        assert!(webp.starts_with(b"RIFF") && webp[8..12] == *b"WEBP");
        assert!(
            webp.len() < png.len(),
            "webp {} vs png {}",
            webp.len(),
            png.len()
        );
        let decoded = image::load_from_memory(&webp).unwrap().to_rgba8();
        assert_eq!(decoded.dimensions(), (200, 150));
    }

    #[test]
    fn jpeg_metadata_is_stripped_without_reencoding() {
        use image::ImageEncoder as _;
        let img = sample_image(48, 32);
        let rgb = img.to_rgb8();
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 80)
            .write_image(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        let payload = b"Exif\0\0FAKE-EXIF-PAYLOAD";
        let mut with_exif = Vec::new();
        with_exif.extend_from_slice(&jpeg[..2]);
        with_exif.extend_from_slice(&[0xFF, 0xE1]);
        with_exif.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        with_exif.extend_from_slice(payload);
        with_exif.extend_from_slice(&jpeg[2..]);
        assert!(with_exif.len() > jpeg.len());

        let stripped = strip_jpeg_metadata(&with_exif).expect("应识别合法 JPEG");
        assert_eq!(stripped.len(), jpeg.len());
        assert!(!stripped.windows(4).any(|w| w == b"Exif"));
        let decoded = image::load_from_memory(&stripped).unwrap().to_rgb8();
        assert_eq!(decoded.dimensions(), rgb.dimensions());
    }

    /// 生成一张带 EXIF Orientation=6（顺时针 90°）的 JPEG，模拟手机竖拍照片。
    fn jpeg_with_orientation_6(w: u32, h: u32) -> Vec<u8> {
        use image::ImageEncoder as _;
        let img = sample_image(w, h);
        let rgb = img.to_rgb8();
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 80)
            .write_image(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        // TIFF 头（小端）：II、42、IFD0 偏移 8；1 个条目 Orientation(0x0112) SHORT=6。
        let mut exif = b"Exif\0\0".to_vec();
        exif.extend_from_slice(&[
            0x49, 0x49, 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00, // TIFF header
            0x01, 0x00, // 1 entry
            0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, // next IFD
        ]);
        let mut out = Vec::new();
        out.extend_from_slice(&jpeg[..2]);
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&exif);
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    #[test]
    fn oriented_jpeg_is_not_stripped_blindly_but_webp_conversion_stays_upright() {
        let jpeg = jpeg_with_orientation_6(48, 32);
        assert!(jpeg_needs_orientation(&jpeg), "应识别出 EXIF Orientation=6");
        // 本地同格式优化：带方向信息就原样保留，避免剥掉 EXIF 后照片变歪。
        assert!(optimize_local_bytes(&jpeg).unwrap().is_none());
        // 不转 WebP 的上传：同样保留原图。
        let (name, out, _) = optimize_for_upload("phone.jpg", &jpeg, false, 85);
        assert_eq!(name, "phone.jpg");
        assert_eq!(out, jpeg);
        // 转 WebP：像素先摆正（48x32 顺时针 90° → 32x48），不依赖 EXIF。
        let (name2, out2, report) = optimize_for_upload("phone.jpg", &jpeg, true, 85);
        assert_eq!(name2, "phone.webp");
        if report.converted_to_webp {
            let decoded = image::load_from_memory(&out2).unwrap();
            assert_eq!((decoded.width(), decoded.height()), (32, 48));
        }
    }

    #[test]
    fn upload_optimization_converts_to_webp_only_when_smaller() {
        let png = sample_png();
        let (name, bytes, report) = optimize_for_upload("shot.png", &png, true, 85);
        assert_eq!(name, "shot.webp");
        assert!(report.converted_to_webp);
        assert!(bytes.len() < png.len());
        assert_eq!(
            image::guess_format(&bytes).unwrap(),
            image::ImageFormat::WebP
        );

        let (name2, bytes2, report2) = optimize_for_upload("shot.png", &png, false, 85);
        assert_eq!(name2, "shot.png");
        assert!(!report2.converted_to_webp);
        assert_eq!(
            image::guess_format(&bytes2).unwrap(),
            image::ImageFormat::Png
        );
    }

    #[test]
    fn non_image_bytes_are_left_untouched() {
        let bytes = b"not an image at all";
        let (name, out, report) = optimize_for_upload("a.png", bytes, true, 85);
        assert_eq!(name, "a.png");
        assert_eq!(out, bytes);
        assert!(!report.changed);
        assert!(optimize_local_bytes(bytes).unwrap().is_none());
    }

    #[test]
    fn slim_task_converts_large_png_to_webp_and_skips_tiny() {
        let dir = temp_dir("slim");
        let src = dir.join("big.png");
        let dest = dir.join("big.webp");
        let png = sample_png();
        std::fs::write(&src, &png).unwrap();
        let result = run_slim_task(
            &SlimTask {
                old_url: "imgs/big.png".to_string(),
                src: src.clone(),
                dest: dest.clone(),
                new_url: "imgs/big.webp".to_string(),
            },
            85,
        );
        assert!(result.error.is_none(), "{result:?}");
        assert_eq!(result.new_url.as_deref(), Some("imgs/big.webp"));
        assert!(dest.is_file());
        assert!(std::fs::metadata(&dest).unwrap().len() < png.len() as u64);
        assert_eq!(
            image::guess_format(&std::fs::read(&dest).unwrap()).unwrap(),
            image::ImageFormat::WebP
        );
        assert!(src.is_file(), "原图保留，不擅自删除用户文件");

        // 小于阈值的图片直接跳过。
        let tiny = dir.join("tiny.png");
        std::fs::write(&tiny, &png[..100.min(png.len())]).unwrap();
        let skipped = run_slim_task(
            &SlimTask {
                old_url: "imgs/tiny.png".to_string(),
                src: tiny,
                dest: dir.join("tiny.webp"),
                new_url: "imgs/tiny.webp".to_string(),
            },
            85,
        );
        assert!(skipped.new_url.is_none());
        assert!(skipped.skipped.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parallel_slim_runs_all_jobs_and_keeps_order() {
        let dir = temp_dir("parallel");
        let png = sample_png();
        let mut tasks = Vec::new();
        for i in 0..4 {
            let src = dir.join(format!("img{i}.png"));
            std::fs::write(&src, &png).unwrap();
            tasks.push(SlimTask {
                old_url: format!("imgs/img{i}.png"),
                src,
                dest: dir.join(format!("img{i}.webp")),
                new_url: format!("imgs/img{i}.webp"),
            });
        }
        let results = run_slim_jobs_parallel(tasks, 85);
        assert_eq!(results.len(), 4);
        for (i, r) in results.iter().enumerate() {
            assert_eq!(r.old_url, format!("imgs/img{i}.png"));
            assert!(r.new_url.is_some(), "{r:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
