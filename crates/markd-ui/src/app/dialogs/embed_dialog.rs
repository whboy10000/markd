//! 「插入块嵌入」弹窗：按 `markdown-toolbar.html` 的 `embModal` / `.emb-picker`
//! 结构与尺寸 1:1 复现：720 宽卡片、左侧 192 文档栏、右侧搜索 + 5 个筛选 +
//! 222 高块列表 + 154 高实时预览 + 语法条、底部说明与「取消 / 插入块嵌入」。
//!
//! 数据来自真实工作区 / 已打开标签页的块索引；样式颜色沿用当前主题调色板。

use super::super::paint::{paint_crisp_rounded_stroke, paint_gradient_rounded};
use super::anchor_dialog::AnPalette;
use super::image_insert::paint_soft_shadow;
use super::*;
use crate::embed::{EmbedDocEntry, EmbedIndex, EmbedKind};
use crate::render::paint_embed_glyph;

const CARD_W: f32 = 720.0;
const PAD_X: f32 = 22.0;
const BODY_W: f32 = CARD_W - PAD_X * 2.0; // 676
const SIDE_W: f32 = 192.0;
const GAP: f32 = 14.0;
const MAIN_W: f32 = BODY_W - SIDE_W - GAP; // 470
const PICKER_H: f32 = 496.0;
const LIST_H: f32 = 222.0;
const PREVIEW_BODY_H: f32 = 154.0;

pub(crate) enum EmbedDialogAction {
    None,
    Close,
    Copy(String),
    Confirm(String),
}

fn filter_matches(kind: EmbedKind, f: EmbedFilter) -> bool {
    match f {
        EmbedFilter::All => true,
        EmbedFilter::Heading => kind == EmbedKind::Heading,
        EmbedFilter::Paragraph => kind == EmbedKind::Paragraph,
        EmbedFilter::List => kind == EmbedKind::List,
        EmbedFilter::Code => kind == EmbedKind::Code,
    }
}

fn kind_tint(kind: EmbedKind, pal: &AnPalette) -> Color32 {
    if pal.dark {
        match kind {
            EmbedKind::Heading => Color32::from_rgb(139, 169, 255),
            EmbedKind::Paragraph => Color32::from_rgb(116, 226, 168),
            EmbedKind::List => Color32::from_rgb(246, 200, 108),
            EmbedKind::Code => Color32::from_rgb(190, 160, 255),
            EmbedKind::Table => Color32::from_rgb(120, 214, 232),
        }
    } else {
        match kind {
            EmbedKind::Heading => Color32::from_rgb(74, 118, 232),
            EmbedKind::Paragraph => Color32::from_rgb(28, 145, 92),
            EmbedKind::List => Color32::from_rgb(190, 122, 16),
            EmbedKind::Code => Color32::from_rgb(128, 86, 232),
            EmbedKind::Table => Color32::from_rgb(24, 132, 168),
        }
    }
}

fn small_text(
    ui: &egui::Ui,
    text: &str,
    pos: egui::Pos2,
    size: f32,
    color: Color32,
    strong: bool,
    mono: bool,
    max_w: f32,
) -> f32 {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = max_w.max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let fam = if mono {
        egui::FontFamily::Monospace
    } else if strong {
        egui::FontFamily::Name("markd-bold".into())
    } else {
        egui::FontFamily::Proportional
    };
    job.append(
        text.trim(),
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::new(size, fam),
            color,
            ..Default::default()
        },
    );
    let g = ui.fonts_mut(|f| f.layout_job(job));
    let w = g.size().x.min(max_w);
    ui.painter().galley(pos, g, color);
    w
}

fn draw_dashed_line(p: &egui::Painter, a: egui::Pos2, b: egui::Pos2, color: Color32) {
    let mut x = a.x;
    while x < b.x {
        let x1 = (x + 4.0).min(b.x);
        p.line_segment(
            [egui::pos2(x, a.y), egui::pos2(x1, a.y)],
            egui::Stroke::new(1.0, color),
        );
        x += 8.0;
    }
}

/// 列表项条目筛选后的下标。
fn visible_items(doc: &EmbedDocEntry, filter: EmbedFilter, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    doc.items
        .iter()
        .enumerate()
        .filter(|(_, it)| filter_matches(it.kind, filter))
        .filter(|(_, it)| {
            q.is_empty()
                || it.name.to_lowercase().contains(&q)
                || it.desc.to_lowercase().contains(&q)
                || it.preview.to_lowercase().contains(&q)
                || it.id.to_lowercase().contains(&q)
                || doc.name.to_lowercase().contains(&q)
        })
        .map(|(i, _)| i)
        .collect()
}

pub(crate) fn show(
    ctx: &egui::Context,
    theme: &Theme,
    index: &EmbedIndex,
    open: bool,
    state: &mut EmbedDialog,
) -> EmbedDialogAction {
    if !open {
        return EmbedDialogAction::None;
    }
    let pal = AnPalette::from_theme(theme);
    let mut action = EmbedDialogAction::None;
    let docs = &index.docs;
    if docs.is_empty() {
        return EmbedDialogAction::None;
    }
    if state.doc >= docs.len() {
        state.doc = 0;
    }
    // 当前文档下没有任何可嵌入块时，自动切到第一篇有块的文档（用户可再切回）。
    if docs[state.doc].items.is_empty()
        && let Some((i, _)) = docs.iter().enumerate().find(|(_, d)| !d.items.is_empty())
    {
        state.doc = i;
    }
    let doc_i = state.doc.min(docs.len() - 1);
    let doc = &docs[doc_i];
    let visible = visible_items(doc, state.filter, &state.query);
    // 选中项不存在 / 不在当前筛选结果内：落到第一条。
    if !visible
        .iter()
        .any(|&i| doc.items[i].syntax == state.selected)
    {
        state.selected = visible
            .first()
            .map(|&i| doc.items[i].syntax.clone())
            .unwrap_or_default();
    }

    let modal = egui::Modal::new(egui::Id::unique("markd_embed_modal"))
        .backdrop_color(pal.mask)
        .frame(
            egui::Frame::new()
                .fill(pal.card)
                .stroke(egui::Stroke::new(1.0, pal.card_border))
                .corner_radius(egui::CornerRadius::same(20))
                .inner_margin(egui::Margin {
                    left: 22,
                    right: 22,
                    top: 20,
                    bottom: 18,
                })
                .shadow(egui::epaint::Shadow {
                    offset: [0, 34],
                    blur: 86,
                    spread: 0,
                    color: if pal.dark {
                        Color32::from_black_alpha(170)
                    } else {
                        Color32::from_rgba_unmultiplied(30, 40, 100, 68)
                    },
                }),
        )
        .show(ctx, |ui| {
            ui.set_width(BODY_W);
            ui.set_max_width(BODY_W);
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            ui.style_mut().interaction.selectable_labels = false;

            // ---------- 头部 ----------
            let (header, _) =
                ui.allocate_exact_size(egui::vec2(BODY_W, 42.0), egui::Sense::hover());
            let icon_rect = egui::Rect::from_min_size(header.min, egui::vec2(38.0, 38.0));
            paint_soft_shadow(
                ui.painter(),
                icon_rect,
                11,
                if pal.dark {
                    Color32::from_black_alpha(60)
                } else {
                    Color32::from_rgba_unmultiplied(99, 102, 241, 54)
                },
                2.0,
                7.0,
            );
            paint_gradient_rounded(ui.painter(), icon_rect, 11, pal.primary, pal.primary2);
            paint_embed_glyph(
                ui.painter(),
                egui::Rect::from_center_size(icon_rect.center(), egui::vec2(20.0, 20.0)),
                Color32::WHITE,
                1.6,
            );
            let title_x = header.left() + 38.0 + 11.0;
            small_text(
                ui,
                if state.block_ref {
                    "插入块引用"
                } else {
                    "插入块嵌入"
                },
                egui::pos2(title_x, header.top() + 2.0),
                15.5,
                pal.ink,
                true,
                false,
                360.0,
            );
            small_text(
                ui,
                if state.block_ref {
                    "从当前文档与工作区里挑选一个块，生成可单击跳转的块引用"
                } else {
                    "从当前文档与工作区里挑选一个块，嵌入后随源块自动更新"
                },
                egui::pos2(title_x, header.top() + 23.0),
                11.0,
                pal.muted,
                false,
                false,
                470.0,
            );
            // 关闭按钮 30×30
            let close_rect = egui::Rect::from_min_size(
                egui::pos2(header.right() - 30.0, header.top() + 4.0),
                egui::vec2(30.0, 30.0),
            );
            let close_resp = ui.interact(
                close_rect,
                egui::Id::unique("embed_dialog_close"),
                egui::Sense::click(),
            );
            if close_resp.hovered() {
                ui.painter()
                    .rect_filled(close_rect, egui::CornerRadius::same(9), pal.hover_bg);
            }
            {
                let c = close_rect.center();
                let col = if close_resp.hovered() {
                    pal.ink
                } else {
                    pal.muted
                };
                let st = egui::Stroke::new(1.5, col);
                ui.painter()
                    .line_segment([c + egui::vec2(-5.0, -5.0), c + egui::vec2(5.0, 5.0)], st);
                ui.painter()
                    .line_segment([c + egui::vec2(-5.0, 5.0), c + egui::vec2(5.0, -5.0)], st);
            }
            if close_resp.clicked() {
                action = EmbedDialogAction::Close;
            }
            ui.add_space(14.0);

            // ---------- 选择区 ----------
            let (picker, _) =
                ui.allocate_exact_size(egui::vec2(BODY_W, PICKER_H), egui::Sense::hover());
            let side_rect = egui::Rect::from_min_size(picker.min, egui::vec2(SIDE_W, PICKER_H));
            let main_rect = egui::Rect::from_min_size(
                egui::pos2(side_rect.right() + GAP, picker.top()),
                egui::vec2(MAIN_W, PICKER_H),
            );

            // 左侧文档栏 `.emb-side`
            ui.painter()
                .rect_filled(side_rect, egui::CornerRadius::same(14), pal.pill);
            paint_crisp_rounded_stroke(ui.painter(), side_rect, 14, 1.0, pal.line);
            let side_inner = side_rect.shrink(7.0);
            small_text(
                ui,
                "文档",
                egui::pos2(side_inner.left() + 6.0, side_inner.top() + 4.0),
                10.0,
                pal.muted,
                true,
                false,
                160.0,
            );
            let docs_top = side_inner.top() + 22.0;
            let docs_bottom = side_inner.bottom() - 58.0;
            let mut side_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(egui::Rect::from_min_max(
                        egui::pos2(side_inner.left(), docs_top),
                        egui::pos2(side_inner.right(), docs_bottom),
                    ))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            side_ui.spacing_mut().item_spacing = egui::vec2(0.0, 4.0);
            side_ui.style_mut().interaction.selectable_labels = false;
            egui::ScrollArea::vertical()
                .id_salt("embed_dialog_docs_scroll")
                .auto_shrink([false, false])
                .show(&mut side_ui, |ui| {
                    ui.set_width(side_inner.width());
                    for (di, d) in docs.iter().enumerate() {
                        let on = di == doc_i;
                        let (r, resp) = ui.allocate_exact_size(
                            egui::vec2(side_inner.width(), 46.0),
                            egui::Sense::click(),
                        );
                        if on {
                            paint_soft_shadow(
                                ui.painter(),
                                r,
                                10,
                                if pal.dark {
                                    Color32::from_black_alpha(44)
                                } else {
                                    Color32::from_rgba_unmultiplied(40, 52, 110, 26)
                                },
                                1.0,
                                4.0,
                            );
                            ui.painter().rect_filled(
                                r,
                                egui::CornerRadius::same(10),
                                if pal.dark {
                                    pal.hover_bg
                                } else {
                                    pal.pill.lerp_to_gamma(pal.primary, 0.045)
                                },
                            );
                            paint_crisp_rounded_stroke(ui.painter(), r, 10, 1.0, pal.pill_line);
                        } else if resp.hovered() {
                            ui.painter()
                                .rect_filled(r, egui::CornerRadius::same(10), pal.hover_bg);
                        }
                        // 25×25 字形盒
                        let g = egui::Rect::from_min_size(
                            egui::pos2(r.left() + 8.0, r.center().y - 12.5),
                            egui::vec2(25.0, 25.0),
                        );
                        if on {
                            paint_gradient_rounded(ui.painter(), g, 8, pal.primary, pal.primary2);
                        } else {
                            ui.painter().rect_filled(
                                g,
                                egui::CornerRadius::same(8),
                                pal.rgba(pal.primary, 31),
                            );
                        }
                        let glyph_col = if on { Color32::WHITE } else { pal.primary };
                        ui.painter().text(
                            g.center(),
                            egui::Align2::CENTER_CENTER,
                            &d.glyph,
                            egui::FontId::new(
                                11.0,
                                egui::FontFamily::Name("markd-code-bold".into()),
                            ),
                            glyph_col,
                        );
                        let tx = g.right() + 8.0;
                        let tw = (r.right() - 8.0 - tx).max(20.0);
                        small_text(
                            ui,
                            &d.name,
                            egui::pos2(tx, r.top() + 8.0),
                            11.8,
                            if on { pal.primary } else { pal.ink_soft },
                            true,
                            false,
                            tw,
                        );
                        small_text(
                            ui,
                            &d.updated,
                            egui::pos2(tx, r.top() + 25.0),
                            9.8,
                            pal.muted,
                            false,
                            false,
                            tw,
                        );
                        if resp.clicked() {
                            state.doc = di;
                            state.filter = EmbedFilter::All;
                            state.query.clear();
                            state.selected.clear();
                        }
                    }
                });
            // 侧栏底部提示
            let tip_top = side_rect.bottom() - 55.0;
            draw_dashed_line(
                ui.painter(),
                egui::pos2(side_rect.left() + 14.0, tip_top),
                egui::pos2(side_rect.right() - 14.0, tip_top),
                pal.line,
            );
            small_text(
                ui,
                "输入 ![[文档名#^块ID]] 或",
                egui::pos2(side_rect.left() + 14.0, tip_top + 9.0),
                10.0,
                pal.muted,
                false,
                false,
                SIDE_W - 28.0,
            );
            small_text(
                ui,
                "![[文档名#标题]] 也可以直接引用",
                egui::pos2(side_rect.left() + 14.0, tip_top + 25.0),
                10.0,
                pal.muted,
                false,
                false,
                SIDE_W - 28.0,
            );

            // 右侧主区
            let tools_h = 34.0;
            let filters_w = 214.0;
            let search_rect = egui::Rect::from_min_size(
                main_rect.min,
                egui::vec2(MAIN_W - filters_w - 8.0, tools_h),
            );
            let filters_rect = egui::Rect::from_min_size(
                egui::pos2(main_rect.right() - filters_w, main_rect.top()),
                egui::vec2(filters_w, tools_h),
            );
            // 搜索框
            ui.painter()
                .rect_filled(search_rect, egui::CornerRadius::same(10), pal.hover_bg);
            paint_crisp_rounded_stroke(ui.painter(), search_rect, 10, 1.0, pal.line_strong);
            // 放大镜
            {
                let p = ui.painter();
                let c = egui::pos2(search_rect.left() + 16.5, search_rect.center().y - 1.0);
                p.circle_stroke(c, 4.6, egui::Stroke::new(1.35, pal.muted));
                p.line_segment(
                    [c + egui::vec2(3.4, 3.4), c + egui::vec2(5.8, 5.8)],
                    egui::Stroke::new(1.35, pal.muted),
                );
            }
            let search_resp = {
                // 输入框自身撑满 34pt 搜索栏高度，再用 LEFT_CENTER 把文字/占位符
                // 垂直居中；centered_and_justified 会让文字贴到顶部。
                let mut sui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_min_max(
                            egui::pos2(search_rect.left() + 29.0, search_rect.top()),
                            egui::pos2(search_rect.right() - 8.0, search_rect.bottom()),
                        ))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                sui.spacing_mut().item_spacing.x = 0.0;
                sui.style_mut().visuals.weak_text_color = Some(pal.muted);
                sui.style_mut().visuals.selection.bg_fill = pal.rgba(pal.primary, 70);
                sui.style_mut().visuals.selection.stroke = egui::Stroke::new(1.0, pal.primary);
                sui.add(
                    egui::TextEdit::singleline(&mut state.query)
                        .id(egui::Id::unique("embed_dialog_search"))
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::same(0))
                        .min_size(egui::vec2(0.0, search_rect.height()))
                        .align(egui::Align2::LEFT_CENTER)
                        .desired_width(f32::INFINITY)
                        .hint_text(
                            egui::RichText::new("搜索块名称、摘要或 ID…")
                                .size(12.0)
                                .color(pal.muted),
                        )
                        .font(egui::FontId::proportional(12.0))
                        .text_color(pal.ink),
                )
            };
            if state.focus_search {
                search_resp.request_focus();
                state.focus_search = false;
            }
            if search_resp.has_focus() {
                paint_crisp_rounded_stroke(
                    ui.painter(),
                    search_rect.expand(1.0),
                    11,
                    1.0,
                    pal.primary,
                );
            }
            // 筛选胶囊
            ui.painter()
                .rect_filled(filters_rect, egui::CornerRadius::same(10), pal.pill);
            paint_crisp_rounded_stroke(ui.painter(), filters_rect, 10, 1.0, pal.line);
            let filters = [
                (EmbedFilter::All, "全部"),
                (EmbedFilter::Heading, "标题"),
                (EmbedFilter::Paragraph, "段落"),
                (EmbedFilter::List, "列表"),
                (EmbedFilter::Code, "代码"),
            ];
            let inner_f = filters_rect.shrink(3.0);
            let fw = (inner_f.width() - 4.0 * 3.0) / 5.0;
            for (fi, (f, label)) in filters.iter().enumerate() {
                let r = egui::Rect::from_min_size(
                    egui::pos2(inner_f.left() + fi as f32 * (fw + 3.0), inner_f.top()),
                    egui::vec2(fw, inner_f.height()),
                );
                let resp = ui.interact(
                    r,
                    egui::Id::unique(("embed_filter", fi)),
                    egui::Sense::click(),
                );
                let on = state.filter == *f;
                if on {
                    paint_soft_shadow(
                        ui.painter(),
                        r,
                        7,
                        Color32::from_rgba_unmultiplied(40, 52, 110, 26),
                        1.0,
                        3.0,
                    );
                    ui.painter().rect_filled(
                        r,
                        egui::CornerRadius::same(7),
                        if pal.dark {
                            pal.hover_bg
                        } else {
                            pal.pill.lerp_to_gamma(Color32::WHITE, 0.7)
                        },
                    );
                }
                let col = if on {
                    pal.primary
                } else if resp.hovered() {
                    pal.primary
                } else {
                    pal.muted
                };
                small_text(
                    ui,
                    label,
                    egui::pos2(
                        r.center().x - width_of(ui, label, 11.0, true) * 0.5,
                        r.center().y - 7.0,
                    ),
                    11.0,
                    col,
                    true,
                    false,
                    fw,
                );
                if resp.clicked() {
                    state.filter = *f;
                }
            }

            // 块列表 `.emb-list`
            let list_rect = egui::Rect::from_min_size(
                egui::pos2(main_rect.left(), main_rect.top() + tools_h + 8.0),
                egui::vec2(MAIN_W, LIST_H),
            );
            ui.painter()
                .rect_filled(list_rect, egui::CornerRadius::same(13), pal.pill);
            paint_crisp_rounded_stroke(ui.painter(), list_rect, 13, 1.0, pal.line);
            let list_inner = list_rect.shrink(5.0);
            if visible.is_empty() {
                small_text(
                    ui,
                    "没有匹配的块",
                    egui::pos2(
                        list_inner.center().x - width_of(ui, "没有匹配的块", 11.5, false) * 0.5,
                        list_inner.center().y - 22.0,
                    ),
                    11.5,
                    pal.muted,
                    false,
                    false,
                    MAIN_W,
                );
                let line2 = "换个关键词，或切换文档试试";
                small_text(
                    ui,
                    line2,
                    egui::pos2(
                        list_inner.center().x - width_of(ui, line2, 10.5, false) * 0.5,
                        list_inner.center().y,
                    ),
                    10.5,
                    pal.muted.gamma_multiply(0.82),
                    false,
                    false,
                    MAIN_W,
                );
            } else {
                let mut lui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(list_inner)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                lui.spacing_mut().item_spacing = egui::vec2(0.0, 3.0);
                lui.style_mut().interaction.selectable_labels = false;
                egui::ScrollArea::vertical()
                    .id_salt("embed_dialog_list_scroll")
                    .auto_shrink([false, false])
                    .show(&mut lui, |ui| {
                        ui.set_width(list_inner.width());
                        for &ii in &visible {
                            let it = &doc.items[ii];
                            let on = it.syntax == state.selected;
                            let (r, resp) = ui.allocate_exact_size(
                                egui::vec2(list_inner.width(), 47.0),
                                egui::Sense::click(),
                            );
                            if on {
                                ui.painter().rect_filled(
                                    r,
                                    egui::CornerRadius::same(10),
                                    if pal.dark {
                                        pal.hover_bg
                                    } else {
                                        pal.pill.lerp_to_gamma(pal.primary, 0.055)
                                    },
                                );
                                paint_crisp_rounded_stroke(
                                    ui.painter(),
                                    r,
                                    10,
                                    1.0,
                                    pal.rgba(pal.primary, 72),
                                );
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(
                                        egui::pos2(r.left() + 1.0, r.top() + 3.0),
                                        egui::vec2(2.0, r.height() - 6.0),
                                    ),
                                    egui::CornerRadius::same(1),
                                    pal.primary,
                                );
                            } else if resp.hovered() {
                                ui.painter().rect_filled(
                                    r,
                                    egui::CornerRadius::same(10),
                                    pal.hover_bg,
                                );
                            }
                            // 类型徽标 28×21
                            let tint = kind_tint(it.kind, &pal);
                            let b = egui::Rect::from_min_size(
                                egui::pos2(r.left() + 9.0, r.top() + 9.0),
                                egui::vec2(29.0, 21.0),
                            );
                            let (bfg, bbg) = if on {
                                (pal.primary, pal.rgba(pal.primary, 28))
                            } else {
                                (tint.lerp_to_gamma(pal.muted, 0.35), pal.rgba(pal.muted, 24))
                            };
                            ui.painter()
                                .rect_filled(b, egui::CornerRadius::same(6), bbg);
                            let ks = it.kind.short();
                            ui.painter().text(
                                b.center(),
                                egui::Align2::CENTER_CENTER,
                                ks,
                                egui::FontId::new(
                                    9.5,
                                    egui::FontFamily::Name("markd-code-bold".into()),
                                ),
                                bfg,
                            );
                            // 右侧隐藏 ID 徽标
                            let has_id = it.id.starts_with('^');
                            let mut name_right = r.right() - 9.0;
                            if has_id {
                                let idw = width_of_mono(ui, &it.id, 9.5, false) + 10.0;
                                let id_rect = egui::Rect::from_min_size(
                                    egui::pos2(r.right() - 9.0 - idw, r.center().y - 8.5),
                                    egui::vec2(idw, 17.0),
                                );
                                ui.painter().rect_filled(
                                    id_rect,
                                    egui::CornerRadius::same(5),
                                    pal.code_bg,
                                );
                                let idc = if on { pal.primary } else { pal.muted };
                                ui.painter().text(
                                    id_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    &it.id,
                                    egui::FontId::new(9.5, egui::FontFamily::Monospace),
                                    idc,
                                );
                                name_right = id_rect.left() - 7.0;
                            }
                            let tx = b.right() + 9.0;
                            let tw = (name_right - tx).max(30.0);
                            small_text(
                                ui,
                                &it.name,
                                egui::pos2(tx, r.top() + 8.0),
                                12.0,
                                if on { pal.primary } else { pal.ink_soft },
                                true,
                                false,
                                tw,
                            );
                            small_text(
                                ui,
                                &it.desc,
                                egui::pos2(tx, r.top() + 25.0),
                                10.5,
                                pal.muted,
                                false,
                                false,
                                tw,
                            );
                            if resp.clicked() {
                                state.selected = it.syntax.clone();
                            }
                        }
                    });
            }

            // 预览 `.emb-preview`
            let view_rect = egui::Rect::from_min_size(
                egui::pos2(main_rect.left(), list_rect.bottom() + 9.0),
                egui::vec2(MAIN_W, main_rect.bottom() - list_rect.bottom() - 9.0),
            );
            ui.painter()
                .rect_filled(view_rect, egui::CornerRadius::same(14), pal.hover_bg);
            paint_crisp_rounded_stroke(ui.painter(), view_rect, 14, 1.0, pal.line);
            let selected_item = doc.items.iter().find(|it| it.syntax == state.selected);
            let pv_head =
                egui::Rect::from_min_size(view_rect.min, egui::vec2(view_rect.width(), 31.0));
            ui.painter().line_segment(
                [
                    egui::pos2(pv_head.left() + 1.0, pv_head.bottom() - 0.5),
                    egui::pos2(pv_head.right() - 1.0, pv_head.bottom() - 0.5),
                ],
                egui::Stroke::new(1.0, pal.line),
            );
            // 预览头：小图标 + 标签 + 右侧类型徽标
            let ic = egui::Rect::from_center_size(
                egui::pos2(pv_head.left() + 17.0, pv_head.center().y),
                egui::vec2(13.0, 13.0),
            );
            paint_embed_glyph(ui.painter(), ic, pal.primary, 1.2);
            small_text(
                ui,
                if state.block_ref {
                    "引用预览"
                } else {
                    "嵌入预览"
                },
                egui::pos2(ic.right() + 5.0, pv_head.center().y - 7.0),
                11.0,
                pal.ink_soft,
                true,
                false,
                150.0,
            );
            if let Some(it) = selected_item {
                let btxt = it.kind.label();
                let bw = width_of(ui, btxt, 10.0, true) + 14.0;
                let br = egui::Rect::from_min_size(
                    egui::pos2(pv_head.right() - 11.0 - bw, pv_head.center().y - 9.5),
                    egui::vec2(bw, 19.0),
                );
                let tint = kind_tint(it.kind, &pal);
                ui.painter()
                    .rect_filled(br, egui::CornerRadius::same(6), pal.rgba(tint, 26));
                paint_crisp_rounded_stroke(ui.painter(), br, 6, 1.0, pal.rgba(tint, 46));
                ui.painter().text(
                    br.center(),
                    egui::Align2::CENTER_CENTER,
                    btxt,
                    egui::FontId::new(10.0, egui::FontFamily::Name("markd-bold".into())),
                    tint,
                );
            }
            // 预览正文 154px，独立滚动
            let pv_body = egui::Rect::from_min_max(
                egui::pos2(view_rect.left() + 13.0, pv_head.bottom() + 10.0),
                egui::pos2(
                    view_rect.right() - 13.0,
                    pv_head.bottom() + 10.0 + PREVIEW_BODY_H,
                ),
            );
            if let Some(it) = selected_item {
                let mut pui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(pv_body)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                pui.spacing_mut().item_spacing = egui::vec2(0.0, 4.0);
                pui.style_mut().interaction.selectable_labels = false;
                egui::ScrollArea::vertical()
                    .id_salt(("embed_dialog_preview_scroll", doc_i, &it.syntax))
                    .auto_shrink([false, false])
                    .show(&mut pui, |ui| {
                        ui.set_width(pv_body.width());
                        render_preview_blocks(ui, &it.blocks, &pal, pv_body.width());
                    });
            } else {
                let t = "选择左侧的块以预览嵌入效果";
                ui.painter().text(
                    egui::pos2(pv_body.center().x, pv_body.top() + 14.0),
                    egui::Align2::CENTER_TOP,
                    t,
                    egui::FontId::proportional(11.5),
                    pal.muted,
                );
            }
            // 语法条 `.emb-syntax-bar`
            let syntax_rect = egui::Rect::from_min_max(
                egui::pos2(view_rect.left() + 1.0, view_rect.bottom() - 38.0),
                egui::pos2(view_rect.right() - 1.0, view_rect.bottom() - 1.0),
            );
            ui.painter().rect_filled(
                syntax_rect,
                0.0,
                pal.pill
                    .lerp_to_gamma(pal.primary, if pal.dark { 0.02 } else { 0.015 }),
            );
            draw_dashed_line(
                ui.painter(),
                egui::pos2(syntax_rect.left(), syntax_rect.top()),
                egui::pos2(syntax_rect.right(), syntax_rect.top()),
                pal.line,
            );
            let copy_w = 48.0;
            let copy_rect = egui::Rect::from_min_size(
                egui::pos2(
                    syntax_rect.right() - 9.0 - copy_w,
                    syntax_rect.center().y - 12.0,
                ),
                egui::vec2(copy_w, 24.0),
            );
            let copy_resp = ui.interact(
                copy_rect,
                egui::Id::unique("embed_dialog_copy"),
                egui::Sense::click(),
            );
            ui.painter()
                .rect_filled(copy_rect, egui::CornerRadius::same(7), pal.hover_bg);
            paint_crisp_rounded_stroke(
                ui.painter(),
                copy_rect,
                7,
                1.0,
                if copy_resp.hovered() {
                    pal.primary
                } else {
                    pal.pill_line
                },
            );
            small_text(
                ui,
                "复制",
                egui::pos2(
                    copy_rect.center().x - width_of(ui, "复制", 10.5, true) * 0.5,
                    copy_rect.center().y - 7.0,
                ),
                10.5,
                if copy_resp.hovered() {
                    pal.primary
                } else {
                    pal.ink_soft
                },
                true,
                false,
                copy_w,
            );
            let output_syntax = |sel: &str| -> String {
                if state.block_ref {
                    sel.strip_prefix('!').unwrap_or(sel).to_string()
                } else {
                    sel.to_string()
                }
            };
            let syntax_text = if selected_item.is_some() {
                output_syntax(&state.selected)
            } else {
                "选择一个块后生成语法".to_string()
            };
            let sx = syntax_rect.left() + 11.0;
            let sw = (copy_rect.left() - 8.0 - sx).max(30.0);
            small_text(
                ui,
                &syntax_text,
                egui::pos2(sx, syntax_rect.center().y - 8.0),
                11.0,
                if selected_item.is_some() {
                    pal.primary
                } else {
                    pal.muted
                },
                false,
                true,
                sw,
            );
            if copy_resp.clicked() && selected_item.is_some() {
                action = EmbedDialogAction::Copy(output_syntax(&state.selected));
            }

            // ---------- 底部 ----------
            ui.add_space(14.0);
            let (footer, _) =
                ui.allocate_exact_size(egui::vec2(BODY_W, 37.0), egui::Sense::hover());
            let note = if state.block_ref {
                "插入后是块引用：单击直接跳转，悬浮可预览；支持 [[文档#^ID|别名]] 简写"
            } else {
                "插入后渲染为块嵌入卡片；复制语法可在任意段落使用 ![[文档#^ID]]"
            };
            small_text(
                ui,
                note,
                egui::pos2(footer.left(), footer.center().y - 8.0),
                11.0,
                pal.muted,
                false,
                false,
                BODY_W - 190.0,
            );
            // 取消
            let cancel_rect = egui::Rect::from_min_size(
                egui::pos2(footer.right() - 190.0, footer.top()),
                egui::vec2(72.0, 37.0),
            );
            let cancel_resp = ui.interact(
                cancel_rect,
                egui::Id::unique("embed_dialog_cancel"),
                egui::Sense::click(),
            );
            if cancel_resp.hovered() {
                ui.painter()
                    .rect_filled(cancel_rect, egui::CornerRadius::same(11), pal.hover_bg);
            }
            paint_crisp_rounded_stroke(ui.painter(), cancel_rect, 11, 1.0, pal.line_strong);
            small_text(
                ui,
                "取消",
                egui::pos2(
                    cancel_rect.center().x - width_of(ui, "取消", 12.0, true) * 0.5,
                    cancel_rect.center().y - 8.0,
                ),
                12.0,
                pal.ink_soft,
                true,
                false,
                72.0,
            );
            if cancel_resp.clicked() {
                action = EmbedDialogAction::Close;
            }
            // 插入块引用（主按钮）
            let ok_rect = egui::Rect::from_min_size(
                egui::pos2(cancel_rect.right() + 8.0, footer.top()),
                egui::vec2(110.0, 37.0),
            );
            let has_sel = selected_item.is_some();
            let ok_resp = ui.interact(
                ok_rect,
                egui::Id::unique("embed_dialog_ok"),
                egui::Sense::click(),
            );
            if has_sel {
                paint_soft_shadow(
                    ui.painter(),
                    ok_rect,
                    11,
                    if pal.dark {
                        Color32::from_black_alpha(70)
                    } else {
                        Color32::from_rgba_unmultiplied(99, 102, 241, 68)
                    },
                    3.0,
                    8.0,
                );
                paint_gradient_rounded(ui.painter(), ok_rect, 11, pal.primary, pal.primary2);
                if ok_resp.hovered() {
                    ui.painter().rect_stroke(
                        ok_rect,
                        egui::CornerRadius::same(11),
                        egui::Stroke::new(1.0, pal.rgba(Color32::WHITE, 90)),
                        egui::StrokeKind::Inside,
                    );
                }
            } else {
                ui.painter().rect_filled(
                    ok_rect,
                    egui::CornerRadius::same(11),
                    pal.fade(pal.primary, false),
                );
            }
            let ok_text = if state.block_ref {
                "插入块引用"
            } else {
                "插入块嵌入"
            };
            small_text(
                ui,
                ok_text,
                egui::pos2(
                    ok_rect.center().x - width_of(ui, ok_text, 12.5, true) * 0.5,
                    ok_rect.center().y - 8.0,
                ),
                12.5,
                pal.fade(Color32::WHITE, has_sel),
                true,
                false,
                110.0,
            );
            if ok_resp.clicked() && has_sel {
                action = EmbedDialogAction::Confirm(output_syntax(&state.selected));
            }
            if ok_resp.hovered()
                || cancel_resp.hovered()
                || copy_resp.hovered()
                || close_resp.hovered()
            {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        });

    if modal.backdrop_response.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        action = EmbedDialogAction::Close;
    }
    action
}

fn width_of(ui: &egui::Ui, text: &str, size: f32, strong: bool) -> f32 {
    let fam = if strong {
        egui::FontFamily::Name("markd-bold".into())
    } else {
        egui::FontFamily::Proportional
    };
    ui.fonts_mut(|f| {
        f.layout_no_wrap(
            text.to_string(),
            egui::FontId::new(size, fam),
            Color32::WHITE,
        )
    })
    .size()
    .x
}

fn width_of_mono(ui: &egui::Ui, text: &str, size: f32, strong: bool) -> f32 {
    let fam = if strong {
        egui::FontFamily::Name("markd-code-bold".into())
    } else {
        egui::FontFamily::Monospace
    };
    ui.fonts_mut(|f| {
        f.layout_no_wrap(
            text.to_string(),
            egui::FontId::new(size, fam),
            Color32::WHITE,
        )
    })
    .size()
    .x
}

/// 预览正文：段落 13.5/1.8、列表缩进圆点、代码块圆角灰底、表格文字摘要。
fn render_preview_blocks(
    ui: &mut egui::Ui,
    blocks: &[crate::ast::Block],
    pal: &AnPalette,
    max_w: f32,
) {
    use crate::ast::Block;
    let mut rows: Vec<(u8, String)> = Vec::new();
    for b in blocks {
        match b {
            Block::Heading { level, .. } => {
                let t = b.plain();
                if !t.trim().is_empty() {
                    rows.push((if *level <= 2 { 0 } else { 1 }, t));
                }
            }
            Block::Paragraph { .. }
            | Block::Quote { .. }
            | Block::Div { .. }
            | Block::Footnote { .. } => {
                let t = b.plain();
                if !t.trim().is_empty() {
                    rows.push((1, t));
                }
            }
            Block::List { .. } => {
                let t = b.plain();
                if !t.trim().is_empty() {
                    rows.push((2, t));
                }
            }
            Block::Code { .. } | Block::CodeGroup { .. } | Block::Diagram { .. } => {
                rows.push((3, b.plain()));
            }
            Block::Table { .. } | Block::LiveTable { .. } => {
                rows.push((4, b.plain()));
            }
            _ => {}
        }
        if rows.len() >= 8 {
            break;
        }
    }
    if rows.is_empty() {
        ui.label(
            egui::RichText::new("（空章节）")
                .size(11.0)
                .color(pal.muted),
        );
        return;
    }
    for (kind, text) in rows {
        match kind {
            0 => {
                ui.label(egui::RichText::new(text).size(13.5).strong().color(pal.ink));
            }
            2 => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    ui.label(egui::RichText::new("•").size(13.5).color(pal.muted));
                    ui.add(
                        egui::Label::new(egui::RichText::new(text).size(13.5).color(pal.ink_soft))
                            .wrap_mode(egui::TextWrapMode::Wrap),
                    );
                });
            }
            3 => {
                let lines: Vec<&str> = text.lines().take(6).collect();
                egui::Frame::new()
                    .fill(pal.code_bg)
                    .stroke(egui::Stroke::new(1.0, pal.line))
                    .corner_radius(egui::CornerRadius::same(11))
                    .inner_margin(egui::Margin {
                        left: 13,
                        right: 13,
                        top: 10,
                        bottom: 10,
                    })
                    .show(ui, |ui| {
                        ui.set_width((max_w - 26.0).max(20.0));
                        for l in lines {
                            ui.label(
                                egui::RichText::new(l)
                                    .font(egui::FontId::new(12.0, egui::FontFamily::Monospace))
                                    .color(pal.ink),
                            );
                        }
                    });
            }
            4 => {
                ui.label(egui::RichText::new(text).size(12.0).color(pal.ink_soft));
            }
            _ => {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(text)
                            .size(13.5)
                            .color(pal.ink_soft)
                            .line_height(Some(24.0)),
                    )
                    .wrap_mode(egui::TextWrapMode::Wrap),
                );
            }
        }
    }
}
