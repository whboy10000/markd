//! 旧版 PNG 栅格化公式路径（仅保留给缓存回归与兼容调用）。
//!
//! 新的公式渲染统一走 [`crate::engine`] 的原生显示列表 → epaint 网格，
//! 这里把原有的 RaTeX 栅格化实现收拢到公式 crate，渲染层只保留薄缓存适配。

/// RaTeX 栅格化得到的公式 PNG 及其尺寸信息。
#[derive(Clone)]
pub struct LegacyPng {
    pub png: Vec<u8>,
    pub size: egui::Vec2,
    pub baseline: f32,
}

const MATH_FONT_SIZE: f32 = 22.0;
const MATH_PADDING: f32 = 4.0;
const MATH_DPR: f32 = 2.0;

/// 用 RaTeX 把 LaTeX 排版并栅格化成透明底 PNG。
/// 黑色字形 + 透明背景，绘制时再按主题 tint，这样浅色/深色可以共用同一份缓存。
pub fn render_math_png(tex: &str) -> Option<LegacyPng> {
    let ast = ratex_parser::parse(tex).ok()?;
    let layout_options = ratex_layout::LayoutOptions {
        color: ratex_types::color::Color::BLACK,
        ..Default::default()
    };
    let layout = ratex_layout::layout(&ast, &layout_options);
    let display_list = ratex_layout::to_display_list(&layout);
    let png = ratex_render::render_to_png(
        &display_list,
        &ratex_render::RenderOptions {
            font_size: MATH_FONT_SIZE,
            padding: MATH_PADDING,
            background_color: ratex_types::color::Color::new(0.0, 0.0, 0.0, 0.0),
            font_dir: String::new(),
            device_pixel_ratio: MATH_DPR,
        },
    )
    .ok()?;

    // RaTeX 的 height 是基线以上高度，depth 是基线以下深度。
    let width_px = (layout.width as f32 * MATH_FONT_SIZE + MATH_PADDING * 2.0) * MATH_DPR;
    let height_px =
        ((layout.height + layout.depth) as f32 * MATH_FONT_SIZE + MATH_PADDING * 2.0) * MATH_DPR;
    let baseline_px = (layout.height as f32 * MATH_FONT_SIZE + MATH_PADDING) * MATH_DPR;
    Some(LegacyPng {
        png,
        size: egui::vec2(width_px / MATH_DPR, height_px / MATH_DPR),
        baseline: baseline_px / MATH_DPR,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RaTeX + 内嵌字体必须真的产出一张可解码的 PNG。
    #[test]
    fn ratex_renders_png() {
        let math = render_math_png("\\frac{a}{b} = c").expect("RaTeX 渲染失败");
        assert!(math.png.starts_with(b"\x89PNG"), "输出不是 PNG");
        let img = image::load_from_memory(&math.png).expect("PNG 解码失败");
        assert!(img.width() > 0 && img.height() > 0);
        assert!(math.size.x > 0.0 && math.size.y > 0.0);
        assert!(math.baseline > 0.0 && math.baseline < math.size.y);
    }

    /// 块级公式提取出的字符串带首尾换行，RaTeX 也必须能渲染。
    #[test]
    fn ratex_accepts_multiline_formula() {
        assert!(
            render_math_png("\nE = mc^2\n").is_some(),
            "块级公式渲染失败"
        );
    }
}
