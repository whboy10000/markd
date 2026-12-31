//! 代码块「代码转图片」：把代码块画成带主题样式的 SVG，再用代码字体栅格化成 PNG。
//!
//! SVG 生成在 `markd-ui-code::code_image_svg`；这里负责补上字体库（系统字体兜底中文 +
//! 按需下载到本地缓存的 JetBrains Mono Regular/Bold）、2x 栅格化、保存对话框与结果提示。

use super::*;
use std::sync::{Arc, OnceLock};

/// 代码导出专用字体库：系统字体用于中文/界面文字兜底，再叠加本地缓存里的 JetBrains Mono。
/// 只初始化一次，避免每次导出都扫描系统字体目录。
fn code_export_fontdb() -> Arc<resvg::usvg::fontdb::Database> {
    static FONTDB: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    FONTDB
        .get_or_init(|| {
            let mut db = resvg::usvg::fontdb::Database::new();
            db.load_system_fonts();
            // JetBrains Mono 没下载时返回空，导出图里的代码退回系统等宽体。
            for data in markd_core_font::fonts::code_font_bytes() {
                db.load_font_data(data);
            }
            Arc::new(db)
        })
        .clone()
}

/// 把 SVG 按给定倍率栅格化成 RGBA 像素（表格转图片等导出共用同一字体库）。
pub(super) fn rasterize_svg(svg: &str, scale: f32) -> Option<(u32, u32, Vec<u8>)> {
    let options = resvg::usvg::Options {
        fontdb: code_export_fontdb(),
        ..Default::default()
    };
    let tree = resvg::usvg::Tree::from_data(svg.as_bytes(), &options).ok()?;
    let scale = scale.clamp(0.5, 4.0);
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

/// 免费版导出图片水印：在 SVG 末尾（`</svg>` 前）追加右下角「Markd 免费版」字样。
///
/// `enabled=false` 时原样返回；尺寸从根 `<svg width="…" height="…">` 解析，解析失败
/// 时直接不加水印（不影响导出本身）。
pub(super) fn watermark_svg(svg: &str, enabled: bool) -> String {
    if !enabled {
        return svg.to_string();
    }
    let attr = |key: &str| -> Option<f32> {
        let pat = format!("{key}=\"");
        let i = svg.find(&pat)? + pat.len();
        let rest = &svg[i..];
        let end = rest.find('"')?;
        rest[..end].parse::<f32>().ok()
    };
    let (Some(w), Some(h)) = (attr("width"), attr("height")) else {
        return svg.to_string();
    };
    let font_size = (h * 0.032).clamp(11.0, 20.0);
    let pad = (font_size * 0.7).max(8.0);
    let mark = format!(
        "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"Helvetica, Arial, 'PingFang SC', 'Microsoft YaHei', sans-serif\" \
         font-size=\"{:.1}\" fill=\"#808080\" fill-opacity=\"0.78\" text-anchor=\"end\" \
         letter-spacing=\"0.4\">Markd 免费版</text></svg>",
        w - pad,
        h - pad,
        font_size
    );
    match svg.rfind("</svg>") {
        Some(i) => format!("{}{}", &svg[..i], mark),
        None => svg.to_string(),
    }
}

/// 纯函数：代码块 → PNG 字节（2x 清晰度）。便于单测不弹文件对话框。
///
/// `watermark=true` 时为免费版，在图片右下角叠加「Markd 免费版」水印。
pub(super) fn code_image_png(
    code: &str,
    lang: &str,
    theme: &Theme,
    show_line_numbers: bool,
    code_font: &str,
    watermark: bool,
) -> Option<(u32, u32, Vec<u8>)> {
    let (svg, _, _) =
        crate::render::code_image_svg(code, lang, theme, show_line_numbers, code_font);
    let svg = watermark_svg(&svg, watermark);
    let (w, h, rgba) = rasterize_svg(&svg, 2.0)?;
    let png = crate::render::encode_png(w, h, &rgba)?;
    Some((w, h, png))
}

fn export_file_stem(lang: &str) -> String {
    let slug: String = lang
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let slug = slug.trim_matches('-');
    if slug.is_empty() {
        "code".to_string()
    } else {
        slug.chars().take(24).collect()
    }
}

impl MarkdApp {
    /// 代码块设置浮层里的「代码转图片」：生成主题样式 PNG 并让用户保存。
    pub(super) fn export_code_image(
        &mut self,
        ctx: &egui::Context,
        _idx: usize,
        lang: &str,
        code: &str,
    ) {
        // 代码转图片属于分享产物：先按遮蔽设置把敏感内容换成圆点，避免图片泄漏密钥。
        let masked_code = crate::code_mask::masked_display_text(
            code,
            crate::code_mask::MaskOptions {
                enabled: self.config.code_mask_enabled,
                auto_detect: self.config.code_mask_auto,
            },
        );
        // 导出图跟随「设置 → 高级 → 代码块字体」。
        let code_font = markd_core_font::fonts::CODE_FONTS
            .iter()
            .find(|f| f.id == self.config.code_font_block.as_str())
            .map(|f| f.label)
            .unwrap_or("JetBrains Mono");
        // 会员权益 `export.image.no_watermark`：非会员导出时叠加「Markd 免费版」水印。
        let watermark = !self.membership_has("export.image.no_watermark");
        let Some((_w, _h, png)) = code_image_png(
            &masked_code,
            lang,
            &self.theme,
            self.config.code_show_line_numbers,
            code_font,
            watermark,
        ) else {
            self.notify(ctx, "代码转图片失败：无法生成图片".to_string());
            return;
        };
        let stem = self
            .doc
            .path
            .as_deref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "code".to_string());
        let default_name = format!("{stem}-{}.png", export_file_stem(lang));
        let mut dialog = rfd::FileDialog::new()
            .set_title("代码转图片")
            .add_filter("PNG 图片", &["png"])
            .set_file_name(&default_name);
        if let Some(dir) = self.doc.path.as_deref().and_then(|p| p.parent())
            && dir.is_dir()
        {
            dialog = dialog.set_directory(dir);
        }
        let Some(mut path) = dialog.save_file() else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("png");
        }
        match std::fs::write(&path, png) {
            Ok(()) => {
                let suffix = if watermark {
                    "（免费版已添加水印，开通会员可导出无水印图片）"
                } else {
                    ""
                };
                self.notify(ctx, format!("已导出代码图片：{}{suffix}", path.display()))
            }
            Err(e) => self.notify(ctx, format!("保存代码图片失败：{e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_image_png_renders_light_and_dark() {
        let code = "fn main() {\n    let s = \"你好，Markd\";\n    println!(\"{s}\");\n}";
        for kind in [ThemeKind::Light, ThemeKind::Dark] {
            let theme = Theme::get(kind);
            let (w, h, png) = code_image_png(code, "rust", &theme, true, "JetBrains Mono", false)
                .expect("应生成 PNG");
            assert!(w > 1000 && h > 240, "2x 导出尺寸应足够清晰: {w}x{h}");
            assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
            assert!(png.len() > 4_000, "PNG 不应是空白图");
        }
    }
    #[test]
    fn watermark_svg_appends_free_label_only_when_enabled() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="200" viewBox="0 0 400 200"></svg>"#;
        let plain = watermark_svg(svg, false);
        assert_eq!(plain, svg);
        let marked = watermark_svg(svg, true);
        assert!(marked.contains("Markd 免费版"));
        assert!(marked.contains("text-anchor=\"end\""));
        assert!(marked.ends_with("</svg>"));
        assert_eq!(marked.matches("</svg>").count(), 1);
    }

    #[test]
    fn code_image_png_with_watermark_still_valid_png() {
        let theme = Theme::get(ThemeKind::Light);
        let (w, h, png) =
            code_image_png("fn main() {}", "rust", &theme, true, "JetBrains Mono", true)
                .expect("应生成带水印 PNG");
        assert!(w > 100 && h > 60);
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    }
}
