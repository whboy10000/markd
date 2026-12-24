//! 高级选项卡「公式」弹出框里的分学段常用公式选择器。
//!
//! 结构：顶部保留「行内 / LaTeX 块 / math 代码块」三种基础插入；分隔线下是
//! 「小学 / 初中 / 高中 / 大学 / 研究生 / 博士」六个学段标签，下面是当前学段
//! 的常用公式卡片（中文名 + RaTeX 实时排版预览），点卡片即可把该公式以块级
//! `$$...$$` 插入到光标所在块之后。

use egui::{Align2, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::theme::Theme;

use super::paint::lerp_color;
use crate::render::{
    CommonFormula, FormulaCache, FormulaStage, MathDisplay, common_formulas, transform_shapes,
};

/// 公式选择区总宽度：两列卡片 + 列间距正好放下。
pub(super) const POPUP_WIDTH: f32 = 560.0;
const CARD_W: f32 = 266.0;
const CARD_H: f32 = 64.0;
const CARD_GAP: f32 = 8.0;
const LIST_MAX_H: f32 = 280.0;
const STAGE_TAB_H: f32 = 30.0;
const STAGE_GAP: f32 = 5.0;
const PREVIEW_FONT: f32 = 14.5;

/// 画出完整的学段分类选择器；返回点选的公式 LaTeX 源码。
pub(super) fn show(
    ui: &mut egui::Ui,
    theme: &Theme,
    stage: &mut FormulaStage,
    cache: &mut FormulaCache,
) -> Option<&'static str> {
    let mut picked: Option<&'static str> = None;
    ui.set_min_width(POPUP_WIDTH);

    // 标题行：左侧「常用公式」，右侧显示当前学段与公式数量。
    // 用固定宽度矩形自绘，避免 right_to_left 在弹层测量阶段把宽度撑到屏幕宽。
    let (header, _) = ui.allocate_exact_size(Vec2::new(POPUP_WIDTH, 22.0), Sense::hover());
    ui.painter().text(
        header.left_center(),
        Align2::LEFT_CENTER,
        "常用公式",
        FontId::proportional(12.5),
        theme.text,
    );
    ui.painter().text(
        header.right_center(),
        Align2::RIGHT_CENTER,
        format!(
            "{} · 共 {} 个",
            stage.label(),
            common_formulas(*stage).len()
        ),
        FontId::proportional(11.5),
        theme.dim,
    );
    ui.add_space(2.0);

    // 学段标签行：六个标签等宽排一行，激活项用强调色浅底 + 描边。
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = STAGE_GAP;
        let tab_w = (POPUP_WIDTH - STAGE_GAP * 5.0) / 6.0;
        for item in FormulaStage::ALL {
            if stage_tab(ui, theme, item, *stage == item, tab_w) {
                *stage = item;
            }
        }
    });
    ui.add_space(8.0);

    // 当前学段的公式卡片网格：两列，超出高度可滚动。
    let list = common_formulas(*stage);
    egui::ScrollArea::vertical()
        .id_salt(("formula_picker_scroll", stage.label()))
        .max_height(LIST_MAX_H)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, CARD_GAP);
            for chunk in list.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = CARD_GAP;
                    for item in chunk {
                        ui.push_id(("formula_card", stage.label(), item.name), |ui| {
                            if let Some(tex) = formula_card(ui, theme, item, cache) {
                                picked = Some(tex);
                            }
                        });
                    }
                });
            }
        });

    picked
}

/// 单个学段标签：激活态强调色浅底 + 描边，悬停有淡底过渡。
fn stage_tab(
    ui: &mut egui::Ui,
    theme: &Theme,
    stage: FormulaStage,
    active: bool,
    width: f32,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, STAGE_TAB_H), Sense::click());
    let hover_t = ui.ctx().animate_bool_with_time(
        resp.id.with("formula_stage_hover"),
        resp.hovered() && !active,
        0.12,
    );
    let base_bg = lerp_color(theme.panel, theme.bg, 0.65);
    let bg = if active {
        lerp_color(base_bg, theme.accent, 0.20)
    } else {
        lerp_color(base_bg, theme.accent, 0.10 * hover_t)
    };
    let border_t = if active { 0.65 } else { 0.30 * hover_t };
    let border = lerp_color(theme.border, theme.accent, border_t);
    let fg = if active {
        theme.accent
    } else {
        lerp_color(theme.dim, theme.text, hover_t)
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        stage.label(),
        FontId::proportional(12.5),
        fg,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// 单条公式卡片：上行中文名，下行实时排版预览；悬停时底色与描边向强调色过渡。
fn formula_card(
    ui: &mut egui::Ui,
    theme: &Theme,
    item: &CommonFormula,
    cache: &mut FormulaCache,
) -> Option<&'static str> {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(CARD_W, CARD_H), Sense::click());
    let hover_t = ui.ctx().animate_bool_with_time(
        resp.id.with("formula_card_hover"),
        resp.hovered(),
        0.12,
    );
    let draw_rect = rect.translate(Vec2::new(0.0, -hover_t));
    let painter = ui.painter().clone();
    let base_bg = lerp_color(theme.panel, theme.bg, 0.65);
    let bg = lerp_color(base_bg, theme.accent, 0.12 * hover_t);
    let border = lerp_color(theme.border, theme.accent, 0.55 * hover_t);
    painter.rect_filled(draw_rect, CornerRadius::same(8), bg);
    painter.rect_stroke(
        draw_rect,
        CornerRadius::same(8),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );

    // 公式名称（过长时省略，避免压到卡片外）。
    let name_color = lerp_color(theme.text, theme.accent, 0.45 * hover_t);
    let name = truncate_to_width(item.name, CARD_W - 24.0, 12.5);
    let galley = painter.layout(
        name,
        FontId::proportional(12.5),
        name_color,
        CARD_W - 24.0,
    );
    painter.galley(
        Pos2::new(draw_rect.left() + 12.0, draw_rect.top() + 6.0),
        galley,
        name_color,
    );

    // 公式实时预览：按卡片可用宽高等比缩放，居中绘制；失败时降级显示源码。
    let preview = Rect::from_min_max(
        Pos2::new(draw_rect.left() + 12.0, draw_rect.top() + 27.0),
        Pos2::new(draw_rect.right() - 12.0, draw_rect.bottom() - 7.0),
    );
    let preview_color = lerp_color(theme.text, theme.accent, 0.30 * hover_t);
    let rendered = cache.shapes(item.tex, PREVIEW_FONT, MathDisplay::Display);
    if let Some(r) = rendered {
        let scale = (preview.width() / r.size.x.max(1.0))
            .min(preview.height() / r.size.y.max(1.0))
            .min(1.0);
        let size = r.size * scale;
        let origin = Pos2::new(
            preview.center().x - size.x * 0.5,
            preview.center().y - size.y * 0.5,
        );
        for shape in transform_shapes(
            &r.shapes,
            origin,
            scale,
            preview_color,
            ui.ctx().pixels_per_point(),
        ) {
            painter.add(shape);
        }
    } else {
        painter.text(
            preview.left_center(),
            Align2::LEFT_CENTER,
            truncate_to_width(item.tex, preview.width(), 11.0),
            FontId::monospace(11.0),
            theme.dim,
        );
    }

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
        .then_some(item.tex)
}

/// 按字符近似裁剪到给定像素宽（预览兜底与卡片标题共用，避免过长撑破卡片）。
fn truncate_to_width(text: &str, max_width: f32, size: f32) -> String {
    let approx_char_w = size * 0.62;
    let max_chars = ((max_width / approx_char_w).floor() as usize).max(1);
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}
