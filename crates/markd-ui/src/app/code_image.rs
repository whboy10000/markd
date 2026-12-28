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

/// 纯函数：代码块 → PNG 字节（2x 清晰度）。便于单测不弹文件对话框。
pub(super) fn code_image_png(
    code: &str,
    lang: &str,
    theme: &Theme,
    show_line_numbers: bool,
    code_font: &str,
) -> Option<(u32, u32, Vec<u8>)> {
    let (svg, _, _) =
        crate::render::code_image_svg(code, lang, theme, show_line_numbers, code_font);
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
        let Some((_w, _h, png)) = code_image_png(
            &masked_code,
            lang,
            &self.theme,
            self.config.code_show_line_numbers,
            code_font,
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
            Ok(()) => self.notify(ctx, format!("已导出代码图片：{}", path.display())),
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
            let (w, h, png) =
                code_image_png(code, "rust", &theme, true, "JetBrains Mono").expect("应生成 PNG");
            assert!(w > 1000 && h > 240, "2x 导出尺寸应足够清晰: {w}x{h}");
            assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
            assert!(png.len() > 4_000, "PNG 不应是空白图");
        }
    }
}
