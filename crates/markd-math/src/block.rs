//! 块级公式：独立成行、居中，用 RaTeX 原生显示列表绘制，超宽时等比缩放。

use egui::Sense;
use markd_core_theme::theme::Theme;

use crate::cache::FormulaCache;
use crate::engine::{MathDisplay, transform_shapes};

/// 块级公式默认字号（与旧渲染层保持一致）。
pub const DISPLAY_FONT_SIZE: f32 = 22.0;

/// 在 `ui` 的当前居中列里排一条块级公式。
///
/// 成功时分配与公式尺寸一致的绘制区域并返回响应；解析失败或为空时返回 `None`，
/// 由调用方决定降级显示（例如把 LaTeX 原文按代码样式画出来）。
pub fn paint_display_math(
    ui: &mut egui::Ui,
    latex: &str,
    cache: &mut FormulaCache,
    theme: &Theme,
    max_width: f32,
) -> Option<egui::Response> {
    // `\tag{...}` 由 Markdown 公式块携带，RaTeX 不管编号：拆出来后正文只渲染
    // 干净的公式，编号 `(tag)` 画在公式右侧（参考页公式工作室的编号显示）。
    let (clean, tag) = crate::studio::split_tag(latex);
    let clean = clean.trim();
    if clean.is_empty() {
        return None;
    }
    let rendered = cache.shapes(clean, DISPLAY_FONT_SIZE, MathDisplay::Display)?;
    let tag_galley = tag
        .as_deref()
        .filter(|t| !t.is_empty())
        .map(|t| ui.painter().layout_no_wrap(format!("({t})"), egui::FontId::proportional(15.0), theme.text));
    let tag_w = tag_galley.as_ref().map_or(0.0, |g| g.size().x + 16.0);
    let max_w = (max_width - 16.0 - tag_w).max(40.0);
    let scale = (max_w / rendered.size.x.max(1.0)).min(1.0);
    let draw_size = rendered.size * scale;
    let total_w = draw_size.x + tag_w;
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(total_w.max(1.0), draw_size.y.max(1.0)),
        Sense::hover(),
    );
    let painter = ui.painter().clone();
    for shape in transform_shapes(
        &rendered.shapes,
        rect.min,
        scale,
        theme.text,
        ui.ctx().pixels_per_point(),
    ) {
        painter.add(shape);
    }
    if let Some(g) = tag_galley {
        let pos = egui::pos2(
            rect.right() - g.size().x,
            rect.center().y - g.size().y * 0.5,
        );
        painter.galley(pos, g, theme.text);
    }
    Some(resp)
}
