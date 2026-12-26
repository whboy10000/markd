//! 图片 → Pix2Text-MFR 输入张量。
//!
//! 与模型自带 `preprocessor_config.json`（DeiTImageProcessor）一致：
//! EXIF 方向校正 → 透明背景铺白 → RGB 拉伸缩放到 384×384（bicubic）
//! → `(v / 255 - 0.5) / 0.5` → NCHW。

use std::io::Cursor;

use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};

use super::OcrError;

pub const INPUT_SIZE: usize = 384;
pub const CHANNELS: usize = 3;

/// 预处理后的推理输入。
#[derive(Clone)]
pub struct PreparedImage {
    /// NCHW，形状 [1, 3, 384, 384]，已归一化到 [-1, 1]。
    pub tensor: Vec<f32>,
    /// 方向校正后的原始 RGBA，供界面预览。
    pub source: RgbaImage,
}

/// 解码任意常见图片（PNG/JPEG/GIF/WebP）并做 EXIF 方向校正。
pub fn decode_image(bytes: &[u8]) -> Result<RgbaImage, OcrError> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| OcrError::Image(format!("无法读取图片：{e}")))?;
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| OcrError::Image(format!("不支持的图片格式：{e}")))?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder)
        .map_err(|e| OcrError::Image(format!("图片解码失败：{e}")))?;
    img.apply_orientation(orientation);
    Ok(img.to_rgba8())
}

/// 从编码后的文件字节生成推理输入。
pub fn prepare_image_bytes(bytes: &[u8]) -> Result<PreparedImage, OcrError> {
    let rgba = decode_image(bytes)?;
    prepare_rgba(&rgba)
}

/// 从界面剪贴板/拖放得到的 RGBA 生成推理输入。
pub fn prepare_rgba(rgba: &RgbaImage) -> Result<PreparedImage, OcrError> {
    if rgba.width() == 0 || rgba.height() == 0 {
        return Err(OcrError::Image("图片尺寸为空".into()));
    }
    // 透明背景先铺白，避免深色公式在透明图上和背景混在一起。
    let mut rgb = image::RgbImage::new(rgba.width(), rgba.height());
    for (dst, src) in rgb.pixels_mut().zip(rgba.pixels()) {
        let a = src[3] as u32;
        let blend = |c: u8| -> u8 {
            ((c as u32 * a + 255 * (255 - a)) / 255) as u8
        };
        *dst = image::Rgb([blend(src[0]), blend(src[1]), blend(src[2])]);
    }
    let resized = DynamicImage::ImageRgb8(rgb).resize_exact(
        INPUT_SIZE as u32,
        INPUT_SIZE as u32,
        FilterType::CatmullRom,
    );
    let rgb = resized.to_rgb8();

    let plane = INPUT_SIZE * INPUT_SIZE;
    let mut tensor = vec![0.0_f32; CHANNELS * plane];
    for (x, y, px) in rgb.enumerate_pixels() {
        let i = y as usize * INPUT_SIZE + x as usize;
        for c in 0..CHANNELS {
            let v = px[c] as f32 / 255.0;
            tensor[c * plane + i] = (v - 0.5) / 0.5;
        }
    }
    Ok(PreparedImage {
        tensor,
        source: rgba.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tensor_shape_and_range_follow_config() {
        let img = RgbaImage::from_pixel(12, 7, image::Rgba([255, 255, 255, 255]));
        let prepared = prepare_rgba(&img).unwrap();
        assert_eq!(prepared.tensor.len(), 3 * INPUT_SIZE * INPUT_SIZE);
        assert!(prepared.tensor.iter().all(|v| (*v - 1.0).abs() < 1e-6));

        let black = RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 0, 255]));
        let prepared = prepare_rgba(&black).unwrap();
        assert!(prepared.tensor.iter().all(|v| (*v + 1.0).abs() < 1e-6));
    }

    #[test]
    fn transparent_pixels_composite_on_white() {
        let transparent = RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 0, 0]));
        let prepared = prepare_rgba(&transparent).unwrap();
        assert!(prepared.tensor.iter().all(|v| (*v - 1.0).abs() < 1e-6));
    }
}
