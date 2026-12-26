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
    let tag_galley = tag.as_deref().filter(|t| !t.is_empty()).map(|t| {
        ui.painter().layout_no_wrap(
            format!("({t})"),
            egui::FontId::proportional(15.0),
            theme.text,
        )
    });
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

/// 是否为化学公式块（`\ce{...}` 起始）。
pub fn is_chem_latex(latex: &str) -> bool {
    let (clean, _) = crate::studio::split_tag(latex);
    clean.trim_start().starts_with("\\ce{")
}

/// 块级化学公式：按参考页 `md-fx-chem` 规则原生绘制（字号 20px，长式 16px），
/// 条件胶囊、收放箭头、电荷与焓变徽章都走 [`crate::chem_render`]。
pub fn paint_display_chem(
    ui: &mut egui::Ui,
    latex: &str,
    theme: &Theme,
    max_width: f32,
) -> Option<egui::Response> {
    let (clean, tag) = crate::studio::split_tag(latex);
    if !clean.trim_start().starts_with("\\ce{") {
        return None;
    }
    let inner = crate::studio::normalize_chem(clean.trim());
    if inner.is_empty() {
        return None;
    }
    let pal = crate::chem_render::ChemPalette::from_theme(theme);
    let tag = tag.as_deref().map(str::trim).filter(|t| !t.is_empty());
    let tag_galley = tag.map(|t| {
        let mut job = egui::text::LayoutJob::default();
        job.append(
            &format!("({t})"),
            0.0,
            egui::text::TextFormat {
                font_id: egui::FontId::new(15.0, egui::FontFamily::Proportional),
                color: theme.dim,
                italics: true,
                ..Default::default()
            },
        );
        ui.painter().layout_job(job)
    });
    let tag_w = tag_galley.as_ref().map_or(0.0, |g| g.size().x + 16.0);
    let avail_w = (max_width - tag_w).max(60.0);

    let mut fs = if inner.chars().count() > 38 {
        16.0
    } else {
        20.0
    };
    let mut layout = crate::chem_render::chem_layout(ui.ctx(), &inner, fs, &pal);
    while layout.flow_width > avail_w && fs > 10.0 {
        fs -= 0.5;
        layout = crate::chem_render::chem_layout(ui.ctx(), &inner, fs, &pal);
    }
    let line_h = fs * 1.35;
    let draw_h = layout.bounds.height().max(line_h).max(1.0);
    let total_w = (layout.flow_width + tag_w).max(1.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(total_w, draw_h), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    // `paint_centered` 以流程行盒中心对齐，而分配高度用的是含上下条件胶囊的
    // 视觉包围盒；这里补偿两者差值，避免顶部「点燃」胶囊被裁掉半截。
    let line_center_y = rect.center().y - layout.bounds.center().y + layout.line_center_y;
    let formula_center = egui::pos2(rect.left() + layout.flow_width * 0.5, line_center_y);
    layout.paint_centered(&painter, formula_center);
    if let Some(g) = tag_galley {
        let pos = egui::pos2(
            rect.left() + layout.flow_width + 16.0,
            rect.center().y - g.size().y * 0.5,
        );
        painter.galley(pos, g, theme.dim);
    }
    Some(resp)
}
