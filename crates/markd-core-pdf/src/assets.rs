//! 图片资源表：本地图片 / data URI / 已缓存远程图解码为位图并供 PDF 嵌入。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::config::{ExportWarning, SelfPdfOptions};
use crate::raster::RasterImage;

#[derive(Clone)]
pub struct AssetImage {
    pub width_px: u32,
    pub height_px: u32,
    pub rgba: Vec<u8>,
    pub png: Vec<u8>,
}

#[derive(Default)]
pub struct AssetStore {
    pub images: HashMap<String, AssetImage>,
    /// 资源缺失/解析失败时画的占位盒信息。
    pub warnings: Vec<ExportWarning>,
    /// 最大嵌入深度保护（data URI 嵌套等）。
    pub depth_guard: usize,
}

impl AssetStore {
    pub fn insert_raster(&mut self, key: &str, r: RasterImage) {
        self.images.insert(
            key.to_string(),
            AssetImage {
                width_px: r.width_px,
                height_px: r.height_px,
                rgba: r.rgba,
                png: r.png,
            },
        );
    }

    pub fn get(&self, key: &str) -> Option<&AssetImage> {
        self.images.get(key)
    }

    /// 解析并缓存图片；返回资源 key 与像素尺寸。失败返回 None 并记 warning。
    pub fn load(
        &mut self,
        url: &str,
        base_dir: Option<&Path>,
        opts: &SelfPdfOptions,
        block: Option<usize>,
    ) -> Option<(String, u32, u32)> {
        let url = url.trim();
        if url.is_empty() {
            return None;
        }
        let key = format!("img:{}", short_hash(url.as_bytes()));
        if let Some(img) = self.images.get(&key) {
            return Some((key, img.width_px, img.height_px));
        }
        if self.depth_guard > opts.max_embed_depth {
            self.warnings.push(ExportWarning {
                code: "image_depth".into(),
                message: "图片嵌套层数超过上限，已跳过".into(),
                block,
            });
            return None;
        }
        let bytes: Option<Vec<u8>> = if markd_core::data_uri::is_data_image(url) {
            let decoded = markd_core::data_uri::decode_data_uri(url);
            match decoded {
                Some(d) => Some(d.bytes),
                None => None,
            }
        } else if url.starts_with("http://") || url.starts_with("https://") {
            let cached: PathBuf = markd_core::attachment::cached_path(url);
            if cached.exists() {
                std::fs::read(cached).ok()
            } else {
                // 远程图片不在后台线程里做阻塞网络请求：优先用附件缓存，没有就占位。
                self.warnings.push(ExportWarning {
                    code: "remote_image_missing".into(),
                    message: format!("远程图片未缓存，已用占位框代替：{url}"),
                    block,
                });
                return None;
            }
        } else {
            let path = if url.starts_with("file://") {
                PathBuf::from(url.trim_start_matches("file://"))
            } else {
                markd_core::workspace::resolve(base_dir, url)
                    .or_else(|| {
                        base_dir
                            .map(|b| b.join(url))
                            .filter(|p| p.exists())
                    })
                    .unwrap_or_else(|| PathBuf::from(url))
            };
            let data = std::fs::read(&path);
            match data {
                Ok(b) => Some(b),
                Err(_) => {
                    self.warnings.push(ExportWarning {
                        code: "image_missing".into(),
                        message: format!("图片文件不存在：{}", path.display()),
                        block,
                    });
                    return None;
                }
            }
        };

        let Some(bytes) = bytes else {
            self.warnings.push(ExportWarning {
                code: "image_decode".into(),
                message: format!("图片无法解码：{url}"),
                block,
            });
            return None;
        };
        let decoded = image::load_from_memory(&bytes).ok()?;
        let mut rgba_img = decoded.to_rgba8();
        let (mut w, mut h) = (rgba_img.width(), rgba_img.height());
        if w == 0 || h == 0 {
            return None;
        }
        if w > opts.max_image_px || h > opts.max_image_px {
            let ratio = opts.max_image_px as f32 / w.max(h) as f32;
            let nw = ((w as f32 * ratio).round() as u32).max(1);
            let nh = ((h as f32 * ratio).round() as u32).max(1);
            rgba_img = image::imageops::resize(
                &rgba_img,
                nw,
                nh,
                image::imageops::FilterType::Lanczos3,
            );
            w = nw;
            h = nh;
        }
        let rgba = rgba_img.as_raw().clone();
        let mut png = Vec::new();
        {
            let mut cur = std::io::Cursor::new(&mut png);
            image::DynamicImage::ImageRgba8(rgba_img)
                .write_to(&mut cur, image::ImageFormat::Png)
                .ok()?;
        }
        self.images.insert(
            key.clone(),
            AssetImage {
                width_px: w,
                height_px: h,
                rgba,
                png,
            },
        );
        Some((key, w, h))
    }

    /// 未知/缺失图片的占位图（浅灰边框 + 斜线），保证排版不崩。
    pub fn insert_placeholder(&mut self, key: &str, w: u32, h: u32) -> String {
        if self.images.contains_key(key) {
            return key.to_string();
        }
        let w = w.clamp(8, 2048);
        let h = h.clamp(8, 2048);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let edge = x < 2 || y < 2 || x + 2 >= w || y + 2 >= h;
                let diag = ((x as i64 - y as i64).abs() < 2)
                    || ((x as i64 + y as i64 - w as i64).abs() < 2);
                let c: [u8; 4] = if edge {
                    [180, 184, 194, 255]
                } else if diag {
                    [228, 231, 237, 255]
                } else {
                    [248, 249, 251, 255]
                };
                let idx = ((y * w + x) * 4) as usize;
                rgba[idx..idx + 4].copy_from_slice(&c);
            }
        }
        let img = image::RgbaImage::from_raw(w, h, rgba.clone()).unwrap();
        let mut png = Vec::new();
        let mut cur = std::io::Cursor::new(&mut png);
        let _ = image::DynamicImage::ImageRgba8(img).write_to(&mut cur, image::ImageFormat::Png);
        self.images.insert(
            key.to_string(),
            AssetImage {
                width_px: w,
                height_px: h,
                rgba,
                png,
            },
        );
        key.to_string()
    }
}

fn short_hash(bytes: &[u8]) -> String {
    // FNV-1a 64：只用于资源 key，不用于安全场景。
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}