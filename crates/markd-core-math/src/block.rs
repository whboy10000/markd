//! 块级公式：独立成行、居中，用 RaTeX 原生显示列表绘制，超宽时等比缩放。

use egui::Sense;
use markd_core_theme::theme::Theme;

use crate::cache::FormulaCache;
use crate::engine::{MathDisplay, transform_shapes};

/// 块级公式默认字号（与旧渲染层保持一致）。
pub const DISPLAY_FONT_SIZE: f32 = 22.0;

/// 化学公式右侧编号与块右缘的留白，避免斜体字形外探被裁剪。
const CHEM_TAG_RIGHT_PAD: f32 = 6.0;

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
    // 干净的公式，编号 `(tag)` 独立放在块最右侧并垂直居中；公式本身仍以块中心居中。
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
    let full_w = ui.available_width().min(max_width.max(1.0)).max(1.0);
    let tag_reserve = tag_galley.as_ref().map_or(0.0, |g| g.size().x + 16.0);
    // 左右各预留编号宽度，保证公式中心始终与块中心重合，长公式也不会压到编号。
    let max_formula_w = (full_w - tag_reserve * 2.0).max(40.0);
    let scale = (max_formula_w / rendered.size.x.max(1.0)).min(1.0);
    let draw_size = rendered.size * scale;
    let row_h = draw_size.y.max(54.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(full_w, row_h), Sense::hover());
    let painter = ui.painter().clone();
    let origin = egui::pos2(
        rect.center().x - draw_size.x * 0.5,
        rect.center().y - draw_size.y * 0.5,
    );
    for shape in transform_shapes(
        &rendered.shapes,
        origin,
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
    let full_w = ui.available_width().min(max_width.max(1.0)).max(1.0);
    let tag_reserve = tag_galley.as_ref().map_or(0.0, |g| g.size().x + 16.0);
    // 对称预留编号宽度：化学式保持块居中，编号固定贴块最右侧且垂直居中。
    let avail_w = (full_w - tag_reserve * 2.0).max(60.0);

    let max_line_len = inner
        .lines()
        .map(|line| line.trim().chars().count())
        .max()
        .unwrap_or(0);
    let mut fs = if max_line_len > 38 { 16.0 } else { 20.0 };
    let mut layout = crate::chem_render::chem_layout(ui.ctx(), &inner, fs, &pal);
    while layout.flow_width > avail_w && fs > 11.0 {
        fs -= 1.0;
        layout = crate::chem_render::chem_layout(ui.ctx(), &inner, fs, &pal);
    }
    let line_h = layout.base_size * 1.35;
    let draw_h = layout.bounds.height().max(line_h).max(1.0);
    let row_h = draw_h.max(54.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(full_w, row_h), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    // `paint_centered` 以流程行盒中心对齐，而分配高度用的是含上下条件胶囊的
    // 视觉包围盒；这里补偿两者差值，避免顶部「点燃」胶囊被裁掉半截。
    let line_center_y = rect.center().y - layout.bounds.center().y + layout.line_center_y;
    let formula_center = egui::pos2(rect.center().x, line_center_y);
    layout.paint_centered(&painter, formula_center);
    if let Some(g) = tag_galley {
        // 编号稍微往左收一点：绘制区 painter 按 rect 裁剪，斜体编号的右括号
        // 会有一点点字形外探，贴齐 rect 右缘时会被裁掉/看起来被卡片边框遮住。
        let pos = egui::pos2(
            rect.right() - g.size().x - CHEM_TAG_RIGHT_PAD,
            rect.center().y - g.size().y * 0.5,
        );
        painter.galley(pos, g, theme.dim);
    }
    Some(resp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use markd_core_theme::theme::ThemeKind;

    #[test]
    fn display_math_tag_sits_at_block_right_and_vertically_centered() {
        let ctx = egui::Context::default();
        let theme = Theme::get(ThemeKind::Light);
        let mut cache = FormulaCache::new();
        let mut out_rect = None;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(720.0, 200.0),
                )),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    ui.set_width(600.0);
                    out_rect =
                        paint_display_math(ui, "E = mc^2 \\tag{2.1}", &mut cache, &theme, 600.0)
                            .map(|r| r.rect);
                });
            },
        );
        out.textures_delta.clear();
        let rect = out_rect.expect("公式应成功绘制");
        assert!(
            (rect.width() - 600.0).abs() < 1.0,
            "公式行应占满块宽，实际 {:?}",
            rect
        );
        let tag = out.shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "(2.1)" => Some(t),
            _ => None,
        });
        let tag = tag.expect("应绘制自定义编号 (2.1)");
        assert!(
            (tag.pos.x + tag.galley.size().x - rect.right()).abs() < 0.5,
            "编号应贴齐块最右侧：tag_right={}, block_right={}",
            tag.pos.x + tag.galley.size().x,
            rect.right()
        );
        assert!(
            (tag.pos.y + tag.galley.size().y * 0.5 - rect.center().y).abs() < 0.5,
            "编号应垂直居中：tag_center={}, block_center={}",
            tag.pos.y + tag.galley.size().y * 0.5,
            rect.center().y
        );
    }

    #[test]
    fn display_chem_tag_sits_at_block_right_and_vertically_centered() {
        let ctx = egui::Context::default();
        let theme = Theme::get(ThemeKind::Light);
        let mut out_rect = None;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(720.0, 200.0),
                )),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    ui.set_width(600.0);
                    out_rect =
                        paint_display_chem(ui, "\\ce{2H2 + O2 -> 2H2O} \\tag{3-a}", &theme, 600.0)
                            .map(|r| r.rect);
                });
            },
        );
        out.textures_delta.clear();
        let rect = out_rect.expect("化学公式应成功绘制");
        assert!(
            (rect.width() - 600.0).abs() < 1.0,
            "化学公式行应占满块宽，实际 {:?}",
            rect
        );
        let tag = out.shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "(3-a)" => Some(t),
            _ => None,
        });
        let tag = tag.expect("应绘制自定义编号 (3-a)");
        assert!(
            (tag.pos.x + tag.galley.size().x - (rect.right() - CHEM_TAG_RIGHT_PAD)).abs() < 0.5,
            "化学编号应靠右但留出小间距：tag_right={}, want={}",
            tag.pos.x + tag.galley.size().x,
            rect.right() - CHEM_TAG_RIGHT_PAD
        );
        assert!(
            (tag.pos.y + tag.galley.size().y * 0.5 - rect.center().y).abs() < 0.5,
            "化学编号应垂直居中：tag_center={}, block_center={}",
            tag.pos.y + tag.galley.size().y * 0.5,
            rect.center().y
        );
    }
}
