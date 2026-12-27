//! 行内公式：在 `LayoutJob` 里用透明占位字符预留精确宽度，拿到 galley 后把
//! RaTeX 原生形状画到占位字符的基线上。
//!
//! 设计口径与渲染层一致：
//! - 占位宽度按真实墨迹包围盒预留，左右各留 1px 呼吸位；
//! - 短公式保持正文行高，墨迹中心与所在行正文文字的垂直中心对齐；
//!   多行/高公式才撑高行高并在行内垂直居中；
//! - 形状变换走 [`crate::engine::transform_shapes`]，在绘制期吸附物理像素。

use egui::text::LayoutJob;
use egui::{Color32, Pos2};
use markd_core_theme::theme::Theme;

use crate::cache::FormulaCache;
use crate::engine::{MathDisplay, RenderedMath, transform_shapes};

/// 行内公式占位段左右各留的呼吸位（px），让公式不像素级贴死相邻正文。
const MATH_PAD: f32 = 1.0;

/// 行内公式在 galley 里占用的位置信息。排版时先放一段透明占位字符，
/// 拿到 galley 后再把 RaTeX 原生形状画到占位字符的基线上。
pub struct InlineMathRun {
    pub marker: char,
    /// 原生显示列表形状（已按正文字号渲染）。
    pub math: Option<RenderedMath>,
    /// 缩放后的显示尺寸。
    pub size: egui::Vec2,
    /// 缩放后基线到公式顶部的距离。
    pub baseline: f32,
    /// 墨迹左缘相对占位段左端的偏移：以段内第一个占位字符为基准，
    /// 已扣掉 `extra_letter_spacing` 的首字符位移与 RaTeX 的左侧影。
    pub ink_dx: f32,
    /// 应用的缩放比例。
    pub scale: f32,
    /// 这一行的行高是否为这条公式特意撑高过：撑高过就在行内垂直居中；
    /// 否则公式墨迹中心对齐所在行正文文字的垂直中心，避免公式整体偏低。
    pub tall: bool,
}

/// 行内公式排版上下文：负责取原生形状、算显示尺寸并记录占位字符。
pub struct MathBuild<'a> {
    pub ctx: &'a egui::Context,
    pub cache: &'a mut FormulaCache,
    pub max_width: f32,
    pub runs: Vec<InlineMathRun>,
    /// 占位字符在当前字号下的真实推进量：`(字号, 推进量)`。
    pub unit: Option<(f32, f32)>,
}

impl<'a> MathBuild<'a> {
    pub fn new(ctx: &'a egui::Context, cache: &'a mut FormulaCache, max_width: f32) -> Self {
        Self {
            ctx,
            cache,
            max_width,
            runs: Vec::new(),
            unit: None,
        }
    }

    /// 量出一个占位字符排版时真正占掉的宽度。
    ///
    /// 占位用的是私用区字符，正文字体里没有它的字形。而 epaint 两条 API 对
    /// 「缺字形」的处理不一致：`Fonts::glyph_width` 直接返回 `0`，真正排版走的
    /// `glyph_info` 则退回该字体的 `.notdef` 豆腐块（约 0.5–0.6em）。按
    /// `glyph_width` 算个数就会得到「一像素一个字符」，每个再按豆腐块宽推进，
    /// 占位被撑成公式宽度的 6–9 倍。所以用一次真实排版量。
    fn marker_unit(&mut self, sample: char, font_id: &egui::FontId, size: f32) -> f32 {
        if let Some((s, u)) = self.unit
            && (s - size).abs() < 0.01
        {
            return u;
        }
        let probe = format!("{sample}{sample}");
        let unit = self.ctx.fonts_mut(|f| {
            f.layout_no_wrap(probe, font_id.clone(), Color32::TRANSPARENT)
                .size()
                .x
        }) / 2.0;
        // 字体真给了个零宽字形时按 0.5px 兜底，免得占位彻底塌掉、正文压在公式上。
        let unit = if unit.is_finite() { unit.max(0.5) } else { 0.5 };
        self.unit = Some((size, unit));
        unit
    }

    /// 把一条行内公式排进 `job`：透明占位字符 + 记录到 `runs`。
    pub fn push(&mut self, tex: &str, job: &mut LayoutJob, theme: &Theme, size: f32) {
        // 行内公式用正文字号渲染，绘制时与所在行正文文字垂直居中。
        let Some(math) = self.cache.shapes(tex, size, MathDisplay::Inline) else {
            return;
        };
        // 宽公式不能撑出版心。高度不再压扁到 1.45em——行列式 / 分段函数这类
        // 多行结构压扁后既看不清，又会盖住上下行：改成让占位段的行高陪着
        // 公式一起长，公式就待在自己那一行里。上限 3em：再高（十几行的矩阵）
        // 就等比缩，否则整段行距会被一条公式撑得没法看。
        let max_w = (self.max_width * 0.92).max(24.0);
        let max_h = size * 3.0;
        let scale = (max_h / math.size.y.max(1.0))
            .min(max_w / math.size.x.max(1.0))
            .min(1.0);
        let display = math.size * scale;
        let baseline = math.baseline * scale;

        let marker = char::from_u32(0xE000 + self.runs.len() as u32).unwrap_or('\u{FFFC}');
        let font_id = theme.fmt(size).font_id;
        let unit = self.marker_unit(marker, &font_id, size);
        let natural = self
            .ctx
            .fonts_mut(|f| f.row_height(&font_id))
            .max(size * 1.2);
        // 占位段宽 = 公式真实墨迹宽 + 左右各 PAD 呼吸位。RaTeX 报的 `width` 不含
        // 左侧影，墨迹会从 x=0 以左开始，照它预留会把正文挤到公式底下；用墨迹
        // 左缘反推偏移，公式就正好待在占位段里，与 `行内代码` 一样贴着正文——
        // 源文里公式两侧怎么写空格就留多少，不额外塞空隙。
        let (ink_w, ink_left) = if math.ink.is_positive() {
            (math.ink.width() * scale, math.ink.min.x * scale)
        } else {
            (display.x, 0.0)
        };
        let reserved = (ink_w + 2.0 * MATH_PAD).max(unit);

        let mut f = theme.fmt(size);
        f.color = Color32::TRANSPARENT;
        // epaint 的 `extra_letter_spacing` 加在段内**每个**字符之前（含第一个，
        // 实测 epaint 0.37），所以 n 个占位字符的总推进量是 `n·(u + s)`，第一个
        // 字符还整体右移了 s。要让占位段正好等于 reserved 并把墨迹摆正：
        //     s = reserved/n − u                      段宽 = reserved
        //     墨迹左缘 = 段左端 + (reserved − 墨迹宽)/2
        // 占位字符本身透明，靠负间距重叠在一起也看不见。
        let count = ((reserved / unit).round() as usize).clamp(2, 256);
        let spacing = reserved / count as f32 - unit;
        f.extra_letter_spacing = spacing;
        let ink_dx = (reserved - ink_w) * 0.5 - spacing - ink_left;
        // 只有当公式比正常行高还高时才撑行（上下各留 1px 净空）；
        // 普通短公式保持原行高，否则整段文字的行距会被它带松。
        let tall = display.y + 2.0 > natural;
        if tall {
            f.line_height = Some(display.y + 2.0);
        }
        job.append(&marker.to_string().repeat(count), 0.0, f);
        self.runs.push(InlineMathRun {
            marker,
            math: Some(math),
            size: display,
            baseline,
            ink_dx,
            scale,
            tall,
        });
    }
}

/// 把记录的行内公式形状变换到 galley 坐标。
///
/// 两种竖向摆法：
///
/// - 普通短公式（`tall == false`）：按公式真实墨迹的垂直中心对齐所在行正文
///   文字的垂直中心（字体框中心：基线 − 上升高度 + 行高/2）。行内公式常带
///   上下标，深度与高度不对称，按基线对齐会让整个公式看起来偏低；
/// - 撑高了行高的多行公式（行列式、分段函数）：在整行里垂直居中。它的行高是
///   专门为它腾出来的。
///
/// 水平方向按 `ink_dx` 摆：占位段就是按真实墨迹宽度留的，墨迹左缘落在段内。
pub fn math_image_shapes(
    galley: &egui::Galley,
    origin: Pos2,
    runs: &[InlineMathRun],
    tint: Color32,
    ppp: f32,
) -> Vec<egui::Shape> {
    let mut shapes = Vec::new();
    for run in runs {
        let Some(math) = &run.math else { continue };
        'rows: for row in &galley.rows {
            let Some(glyph) = row.glyphs.iter().find(|g| g.chr == run.marker) else {
                continue;
            };
            let row_top = origin.y + row.pos.y;
            let band = row.row.size.y;
            let x = origin.x + row.pos.x + glyph.pos.x + run.ink_dx;
            let top = if run.tall {
                row_top + (band - run.size.y) * 0.5
            } else {
                // 正文文字中心取同行的真实正文字形（跳过公式占位等私用区字形），
                // 用字体框中心：基线 − 上升高度 + 行高/2。
                let text_glyph = row
                    .glyphs
                    .iter()
                    .find(|g| {
                        !(MATH_MARKER_BASE..=MATH_MARKER_BASE + 0xFF).contains(&(g.chr as u32))
                    })
                    .unwrap_or(glyph);
                let text_center = row_top + text_glyph.pos.y - text_glyph.font_ascent
                    + text_glyph.font_height * 0.5;
                // 公式以真实墨迹的垂直中心对齐文字中心；没有有效墨迹时退回逻辑框中心。
                let ink_center = if math.ink.is_positive() {
                    (math.ink.min.y + math.ink.max.y) * 0.5 * run.scale
                } else {
                    run.size.y * 0.5
                };
                text_center - ink_center
            };
            let top_left = Pos2::new(x, top);
            for s in transform_shapes(&math.shapes, top_left, run.scale, tint, ppp) {
                shapes.push(s);
            }
            break 'rows;
        }
    }
    shapes
}

/// 编译期占位字符常量的文档说明：实际值由 [`MathBuild::push`] 在 0xE000 起分配。
pub const MATH_MARKER_BASE: u32 = 0xE000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_build_reserves_marker_and_run() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
        let mut cache = FormulaCache::new();
        let mut build = MathBuild::new(&ctx, &mut cache, 600.0);
        let mut job = LayoutJob::default();
        build.push("x^2 + y^2", &mut job, &theme, 14.0);
        assert_eq!(build.runs.len(), 1, "应记录一条行内公式");
        assert!(!job.sections.is_empty(), "应写入透明占位段");
        assert_eq!(
            build.runs[0].marker,
            char::from_u32(MATH_MARKER_BASE).unwrap()
        );
        assert!(build.runs[0].size.x > 0.0 && build.runs[0].size.y > 0.0);
    }

    #[test]
    fn broken_formula_does_not_panic_and_does_not_reserve() {
        let ctx = egui::Context::default();
        let theme = Theme::get(markd_core_theme::theme::ThemeKind::Light);
        let mut cache = FormulaCache::new();
        let mut build = MathBuild::new(&ctx, &mut cache, 600.0);
        let mut job = LayoutJob::default();
        build.push("\\frac{", &mut job, &theme, 14.0);
        // 解析失败时保留空实现：不 panic，不写入占位段（渲染层会显示原文）。
        assert!(build.runs.is_empty() || job.sections.is_empty());
    }
}
