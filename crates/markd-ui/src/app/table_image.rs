//! 表格「表格转图片」：把表格画成带主题样式的 SVG，再栅格化成 2x PNG。
//!
//! SVG 生成在 `markd-ui-render::table_image_svg`；这里复用代码块导出的字体库
//! （系统字体兜底中文 + 代码等宽字体）、栅格化、保存对话框与结果提示。

use super::*;
use crate::ast::{Align, Block, Inline};

/// 纯函数：表格 → PNG 字节（2x 清晰度）。便于单测不弹文件对话框。
pub(super) fn table_image_png(
    caption: &str,
    head: &[Vec<Inline>],
    rows: &[Vec<Vec<Inline>>],
    align: &[Align],
    theme: &Theme,
    display: &markd_ui_table::TableDisplayConfig,
    watermark: bool,
) -> Option<(u32, u32, Vec<u8>)> {
    let (svg, _, _) = markd_ui_table::table_image_svg(caption, head, rows, align, theme, display);
    let svg = super::code_image::watermark_svg(&svg, watermark);
    let (w, h, rgba) = super::code_image::rasterize_svg(&svg, 2.0)?;
    let png = crate::render::encode_png(w, h, &rgba)?;
    Some((w, h, png))
}

impl MarkdApp {
    /// 表格齿轮浮层里的「表格转图片」：生成主题样式 PNG 并让用户保存。
    pub(super) fn export_table_image(&mut self, ctx: &egui::Context, idx: usize) {
        let Some(Block::Table {
            caption,
            head,
            rows,
            align,
            ..
        }) = self.doc.blocks.get(idx)
        else {
            self.notify(ctx, "当前块不是表格，无法导出图片".to_string());
            return;
        };
        let caption = caption.clone();
        let head = head.clone();
        let rows = rows.clone();
        let align = align.clone();
        let display = markd_ui_table::table_display(ctx);
        // 会员权益 `export.image.no_watermark`：非会员导出时叠加「Markd 免费版」水印。
        let watermark = !self.membership_has("export.image.no_watermark");
        let Some((_w, _h, png)) = table_image_png(
            &caption,
            &head,
            &rows,
            &align,
            &self.theme,
            &display,
            watermark,
        ) else {
            self.notify(ctx, "表格转图片失败：无法生成图片".to_string());
            return;
        };
        let stem = self
            .doc
            .path
            .as_deref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "table".to_string());
        let default_name = format!("{stem}-table.png");
        let mut dialog = rfd::FileDialog::new()
            .set_title("表格转图片")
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
                self.notify(ctx, format!("已导出表格图片：{}{suffix}", path.display()))
            }
            Err(e) => self.notify(ctx, format!("保存表格图片失败：{e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inlines(s: &str) -> Vec<Inline> {
        vec![Inline::Text(s.to_string())]
    }

    #[test]
    fn table_image_png_renders_light_and_dark() {
        let head = vec![inlines("列一"), inlines("列二")];
        let rows = vec![
            vec![
                inlines("中文单元格"),
                vec![Inline::Strong(vec![Inline::Text("粗体".into())])],
            ],
            vec![indices_code(), inlines("第二行")],
        ];
        let align = vec![Align::Left, Align::Center];
        let display = markd_ui_table::TableDisplayConfig::default();
        for kind in [ThemeKind::Light, ThemeKind::Dark] {
            let theme = Theme::get(kind);
            let png = table_image_png("示例表格", &head, &rows, &align, &theme, &display, false);
            let (w, h, bytes) = png.expect("表格应能栅格化为 PNG");
            assert!(w > 400 && h > 120, "导出尺寸过小：{w}x{h}");
            assert!(
                bytes.starts_with(&[0x89, b'P', b'N', b'G']),
                "必须是合法 PNG"
            );
        }
    }

    fn indices_code() -> Vec<Inline> {
        vec![Inline::Code("fn main()".to_string())]
    }
}
