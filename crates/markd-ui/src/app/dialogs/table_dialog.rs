//! 「插入表格」弹窗：形态对齐 `markdown-toolbar.html` 的 `form()` / `modal()`。
//!
//! 440px 卡片、标题 + 说明、两个 40px 高数字输入（行数含表头默认 4、列数默认 3）、
//! 底部「取消 / 确定」按钮，Enter 提交、Esc / 点遮罩 / 右上 × 关闭。

use super::super::paint::{
    paint_crisp_rounded_fill, paint_crisp_rounded_stroke, paint_gradient_rounded,
};
use super::image_insert::{ImPalette, paint_close_button, paint_soft_shadow};
use super::super::toolbar_reference_icons;
use super::*;

// 「插入表格」光标轻弹窗：10×8 快速网格 + 行列步进器 + 可选标题。
const PICKER_PAD_X: f32 = 12.0;
const PICKER_GRID_COLS: usize = 10;
const PICKER_GRID_ROWS: usize = 8;
const PICKER_CELL: f32 = 17.0;
const PICKER_CELL_GAP: f32 = 4.0;
const PICKER_GRID_W: f32 =
    PICKER_GRID_COLS as f32 * PICKER_CELL + (PICKER_GRID_COLS - 1) as f32 * PICKER_CELL_GAP;
const PICKER_GRID_H: f32 =
    PICKER_GRID_ROWS as f32 * PICKER_CELL + (PICKER_GRID_ROWS - 1) as f32 * PICKER_CELL_GAP;
const PICKER_W: f32 = PICKER_GRID_W + PICKER_PAD_X * 2.0;
const PICKER_HEADER_H: f32 = 26.0;
const PICKER_CAPTION_H: f32 = 30.0;
const PICKER_STEPPER_H: f32 = 24.0;
const PICKER_FOOTER_H: f32 = 26.0;
/// 实际高度：上下内边距 + 各段高度与 8px 间距（定位时用于判断光标上下空间）。
const PICKER_H_EST: f32 = 12.0
    + PICKER_HEADER_H
    + 8.0
    + PICKER_CAPTION_H
    + 8.0
    + PICKER_GRID_H
    + 8.0
    + PICKER_STEPPER_H
    + 8.0
    + PICKER_FOOTER_H
    + 10.0;
const PICKER_ANCHOR_GAP: f32 = 10.0;
const TABLE_MIN_ROWS: usize = 2;
const TABLE_MAX_ROWS: usize = 20;
const TABLE_MIN_COLS: usize = 1;
const TABLE_MAX_COLS: usize = 10;

fn accent_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// 表格标题弹窗（添加 / 编辑 / 移除可选标题）。
#[derive(Clone, Default)]
pub(crate) struct TableCaptionDialogState {
    pub idx: usize,
    pub text: String,
    pub focus: bool,
}

fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("markd-bold".into()))
}

fn layout_wrapped(
    painter: &egui::Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_w: f32,
    line_height: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = max_w;
    job.append(
        text,
        0.0,
        egui::text::TextFormat {
            font_id: font,
            color,
            line_height: Some(line_height),
            ..Default::default()
        },
    );
    painter.layout_job(job)
}

impl MarkdApp {
    pub(crate) fn open_table_dialog(&mut self) {
        self.table_dialog = true;
        self.table_caption_text.clear();
        self.table_picker_rows = 4;
        self.table_picker_cols = 3;
        // 轻弹窗贴着当前光标（有选区时退到选区锚点）。
        self.table_picker_anchor = self.editor.caret_anchor.or(self.editor.selbar_anchor);
        self.table_picker_rect = None;
        self.table_picker_just_opened = true;
    }

    fn close_table_picker(&mut self) {
        self.table_dialog = false;
        self.table_picker_anchor = None;
        self.table_picker_rect = None;
        self.table_picker_just_opened = false;
    }

    /// 「插入表格」轻弹窗：锚定在光标上方，10×8 网格悬停选行列、点击即插入；
    /// 下方步进器可微调（2–20 行含表头 / 1–10 列），标题输入可选。
    pub(super) fn table_insert_dialog(&mut self, ctx: &egui::Context) {
        if !self.table_dialog {
            return;
        }
        let dark = self.theme.kind == crate::theme::ThemeKind::Dark;
        let pal = ImPalette::new(dark);
        let screen = ctx.content_rect();

        // 点击弹窗外关闭；打开当帧的点击来自工具条，不算点击外面。
        let pointer_clicked_outside = ctx.input(|i| {
            i.pointer.any_click()
                && i.pointer.interact_pos().is_some_and(|pos| {
                    !self
                        .table_picker_rect
                        .is_some_and(|rect| rect.contains(pos))
                })
        });
        if self.table_picker_just_opened {
            self.table_picker_just_opened = false;
        } else if pointer_clicked_outside {
            self.close_table_picker();
            return;
        }

        let anchor = self.table_picker_anchor.unwrap_or_else(|| {
            egui::Rect::from_min_size(
                egui::pos2(screen.center().x, screen.center().y),
                egui::vec2(1.0, 18.0),
            )
        });
        let fits_above =
            anchor.top() - PICKER_ANCHOR_GAP - PICKER_H_EST >= screen.top() + 8.0;
        let place_below = !fits_above;
        let min_cx = screen.left() + 8.0 + PICKER_W * 0.5;
        let max_cx = (screen.right() - 8.0 - PICKER_W * 0.5).max(min_cx);
        let cx = anchor.center().x.clamp(min_cx, max_cx);
        let (pivot, pos) = if place_below {
            let y = (anchor.bottom() + PICKER_ANCHOR_GAP)
                .min((screen.bottom() - 8.0 - PICKER_H_EST).max(screen.top() + 8.0));
            (egui::Align2::CENTER_TOP, egui::pos2(cx, y))
        } else {
            let y = (anchor.top() - PICKER_ANCHOR_GAP)
                .max(screen.top() + PICKER_H_EST + 8.0)
                .min(screen.bottom() - 8.0);
            (egui::Align2::CENTER_BOTTOM, egui::pos2(cx, y))
        };

        let mut caption = self.table_caption_text.clone();
        let mut rows = self
            .table_picker_rows
            .clamp(TABLE_MIN_ROWS, TABLE_MAX_ROWS);
        let mut cols = self
            .table_picker_cols
            .clamp(TABLE_MIN_COLS, TABLE_MAX_COLS);
        let mut cancel = false;
        let mut confirm = false;

        let shadow = if dark {
            Color32::from_rgba_unmultiplied(0, 0, 0, 120)
        } else {
            Color32::from_rgba_unmultiplied(25, 35, 80, 38)
        };
        let frame = egui::Frame::new()
            .fill(pal.card)
            .stroke(egui::Stroke::new(1.0, pal.card_border))
            .corner_radius(egui::CornerRadius::same(12))
            .inner_margin(egui::Margin {
                left: PICKER_PAD_X as i8,
                right: PICKER_PAD_X as i8,
                top: 12,
                bottom: 10,
            })
            .shadow(egui::epaint::Shadow {
                offset: [0, 8],
                blur: 22,
                spread: 0,
                color: shadow,
            });

        let output = egui::Area::new(egui::Id::unique("markd_table_insert_popup"))
            .order(egui::Order::Foreground)
            .pivot(pivot)
            .fixed_pos(pos)
            .interactable(true)
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.set_width(PICKER_GRID_W);
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    ui.style_mut().interaction.selectable_labels = false;
                    ui.style_mut().visuals.selection.bg_fill = accent_alpha(pal.primary, 70);
                    ui.style_mut().visuals.selection.stroke = egui::Stroke::new(1.0, pal.primary);
                    let p = ui.painter().clone();

                    // ---- 头部：表格图标 + 标题 + 关闭 ----
                    let (head, _) = ui.allocate_exact_size(
                        egui::vec2(PICKER_GRID_W, PICKER_HEADER_H),
                        egui::Sense::hover(),
                    );
                    let icon_rect = egui::Rect::from_center_size(
                        egui::pos2(head.left() + 11.0, head.center().y),
                        egui::vec2(22.0, 22.0),
                    );
                    p.rect_filled(
                        icon_rect,
                        egui::CornerRadius::same(6),
                        accent_alpha(pal.primary, 30),
                    );
                    let _ = toolbar_reference_icons::paint_reference_icon(
                        &p,
                        egui::Rect::from_center_size(icon_rect.center(), egui::vec2(13.0, 13.0)),
                        pal.primary,
                        "ref_table",
                    );
                    let title = p.layout_no_wrap(
                        "插入表格".to_owned(),
                        bold(13.5),
                        pal.ink,
                    );
                    p.galley(
                        egui::pos2(
                            icon_rect.right() + 8.0,
                            head.center().y - title.size().y * 0.5,
                        ),
                        title,
                        pal.ink,
                    );
                    let close_rect = egui::Rect::from_center_size(
                        egui::pos2(head.right() - 10.0, head.center().y),
                        egui::vec2(24.0, 24.0),
                    );
                    let close_resp = ui
                        .interact(
                            close_rect,
                            ui.make_persistent_id("table_picker_close"),
                            egui::Sense::click(),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    paint_close_button(&p, close_rect, &pal, close_resp.hovered());
                    if close_resp.clicked() {
                        cancel = true;
                    }
                    ui.add_space(8.0);

                    // ---- 可选标题（单行紧凑输入框）----
                    let (cap_rect, _) = ui.allocate_exact_size(
                        egui::vec2(PICKER_GRID_W, PICKER_CAPTION_H),
                        egui::Sense::hover(),
                    );
                    paint_crisp_rounded_fill(&p, cap_rect, 8, pal.hover_bg);
                    let cap_resp = {
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(egui::Rect::from_min_max(
                                    egui::pos2(cap_rect.left() + 10.0, cap_rect.top()),
                                    egui::pos2(cap_rect.right() - 10.0, cap_rect.bottom()),
                                ))
                                .layout(egui::Layout::left_to_right(egui::Align::Center))
                                .id_salt("table_picker_caption_child"),
                        );
                        child.spacing_mut().item_spacing.x = 0.0;
                        child.style_mut().visuals.selection.bg_fill =
                            accent_alpha(pal.primary, 70);
                        child.style_mut().visuals.selection.stroke =
                            egui::Stroke::new(1.0, pal.primary);
                        let edit = egui::TextEdit::singleline(&mut caption)
                            .id(egui::Id::unique("markd_table_picker_caption"))
                            .frame(egui::Frame::NONE)
                            .margin(egui::Margin::same(0))
                            .desired_width((cap_rect.width() - 20.0).max(10.0))
                            .font(egui::FontId::proportional(12.0))
                            .text_color(pal.ink)
                            .char_limit(80)
                            .hint_text(
                                egui::RichText::new("表格标题（可选）").color(pal.muted),
                            );
                        child.add(edit).on_hover_cursor(egui::CursorIcon::Text)
                    };
                    if cap_resp.changed() {
                        caption = caption.chars().take(80).collect();
                    }
                    if cap_resp.has_focus() {
                        paint_crisp_rounded_stroke(&p, cap_rect.expand(3.0), 10, 3.0, pal.glow);
                        paint_crisp_rounded_stroke(&p, cap_rect, 8, 1.0, pal.primary);
                    } else {
                        paint_crisp_rounded_stroke(&p, cap_rect, 8, 1.0, pal.card_border);
                    }
                    ui.add_space(8.0);

                    // ---- 10×8 网格选择器：悬停预览、点击直接插入 ----
                    let (grid_rect, grid_resp) = ui.allocate_exact_size(
                        egui::vec2(PICKER_GRID_W, PICKER_GRID_H),
                        egui::Sense::click(),
                    );
                    let hover_cell = ui.ctx().pointer_hover_pos().and_then(|ptr| {
                        if !grid_rect.contains(ptr) {
                            return None;
                        }
                        let stride = PICKER_CELL + PICKER_CELL_GAP;
                        let col = (((ptr.x - grid_rect.left()) / stride).floor() as isize)
                            .clamp(0, PICKER_GRID_COLS as isize - 1)
                            as usize;
                        let row = (((ptr.y - grid_rect.top()) / stride).floor() as isize)
                            .clamp(0, PICKER_GRID_ROWS as isize - 1)
                            as usize;
                        Some((row, col))
                    });
                    if let Some((row, col)) = hover_cell {
                        rows = (row + 1).max(TABLE_MIN_ROWS).min(TABLE_MAX_ROWS);
                        cols = (col + 1).clamp(TABLE_MIN_COLS, TABLE_MAX_COLS);
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let hovered_active = hover_cell.is_some();
                    let stride = PICKER_CELL + PICKER_CELL_GAP;
                    for r in 0..PICKER_GRID_ROWS {
                        for c in 0..PICKER_GRID_COLS {
                            let rect = egui::Rect::from_min_size(
                                egui::pos2(
                                    grid_rect.left() + c as f32 * stride,
                                    grid_rect.top() + r as f32 * stride,
                                ),
                                egui::vec2(PICKER_CELL, PICKER_CELL),
                            );
                            let active = r < rows && c < cols;
                            let (fill, stroke_color) = if active && hovered_active {
                                (
                                    accent_alpha(pal.primary, if dark { 95 } else { 72 }),
                                    pal.primary,
                                )
                            } else if active {
                                (
                                    accent_alpha(pal.primary, if dark { 45 } else { 28 }),
                                    accent_alpha(pal.primary, if dark { 150 } else { 120 }),
                                )
                            } else {
                                (pal.hover_bg, pal.card_border)
                            };
                            paint_crisp_rounded_fill(&p, rect, 4, fill);
                            paint_crisp_rounded_stroke(&p, rect, 4, 1.0, stroke_color);
                        }
                    }
                    if grid_resp.clicked() {
                        confirm = true;
                    }
                    ui.add_space(8.0);

                    // ---- 行列步进器：2–20 行（含表头）/ 1–10 列 ----
                    let (step_rect, _) = ui.allocate_exact_size(
                        egui::vec2(PICKER_GRID_W, PICKER_STEPPER_H),
                        egui::Sense::hover(),
                    );
                    let group_gap = 8.0;
                    let group_w = (PICKER_GRID_W - group_gap) * 0.5;
                    let paint_stepper = |ui: &mut egui::Ui,
                                         group: egui::Rect,
                                         label: &str,
                                         value: usize,
                                         min: usize,
                                         max: usize,
                                         salt: &'static str,
                                         painter: &egui::Painter|
                     -> isize {
                        paint_crisp_rounded_fill(painter, group, 7, pal.hover_bg);
                        paint_crisp_rounded_stroke(painter, group, 7, 1.0, pal.card_border);
                        let lg = painter.layout_no_wrap(
                            label.to_owned(),
                            egui::FontId::proportional(11.0),
                            pal.muted,
                        );
                        painter.galley(
                            egui::pos2(group.left() + 8.0, group.center().y - lg.size().y * 0.5),
                            lg,
                            pal.muted,
                        );
                        let minus_rect = egui::Rect::from_center_size(
                            egui::pos2(group.left() + 36.0, group.center().y),
                            egui::vec2(20.0, 20.0),
                        );
                        let plus_rect = egui::Rect::from_center_size(
                            egui::pos2(group.right() - 18.0, group.center().y),
                            egui::vec2(20.0, 20.0),
                        );
                        let minus_resp = ui
                            .interact(
                                minus_rect,
                                ui.make_persistent_id(("table_picker_minus", salt)),
                                egui::Sense::click(),
                            )
                            .on_hover_cursor(if value > min {
                                egui::CursorIcon::PointingHand
                            } else {
                                egui::CursorIcon::Default
                            });
                        let plus_resp = ui
                            .interact(
                                plus_rect,
                                ui.make_persistent_id(("table_picker_plus", salt)),
                                egui::Sense::click(),
                            )
                            .on_hover_cursor(if value < max {
                                egui::CursorIcon::PointingHand
                            } else {
                                egui::CursorIcon::Default
                            });
                        for (btn_rect, hovered, enabled, is_plus) in [
                            (minus_rect, minus_resp.hovered(), value > min, false),
                            (plus_rect, plus_resp.hovered(), value < max, true),
                        ] {
                            if hovered && enabled {
                                painter.rect_filled(
                                    btn_rect,
                                    egui::CornerRadius::same(5),
                                    accent_alpha(pal.primary, 36),
                                );
                            }
                            let color = if !enabled {
                                pal.muted
                            } else if hovered {
                                pal.primary
                            } else {
                                pal.ink_soft
                            };
                            let stroke = egui::Stroke::new(1.6, color);
                            let c = btn_rect.center();
                            painter.line_segment(
                                [
                                    egui::pos2(c.x - 3.8, c.y),
                                    egui::pos2(c.x + 3.8, c.y),
                                ],
                                stroke,
                            );
                            if is_plus {
                                painter.line_segment(
                                    [
                                        egui::pos2(c.x, c.y - 3.8),
                                        egui::pos2(c.x, c.y + 3.8),
                                    ],
                                    stroke,
                                );
                            }
                        }
                        let value_g = painter.layout_no_wrap(
                            value.to_string(),
                            bold(11.5),
                            pal.ink,
                        );
                        painter.galley(
                            egui::pos2(
                                ((minus_rect.right() + plus_rect.left()) * 0.5)
                                    - value_g.size().x * 0.5,
                                group.center().y - value_g.size().y * 0.5,
                            ),
                            value_g,
                            pal.ink,
                        );
                        let mut delta = 0isize;
                        if minus_resp.clicked() && value > min {
                            delta -= 1;
                        }
                        if plus_resp.clicked() && value < max {
                            delta += 1;
                        }
                        delta
                    };
                    let rows_group =
                        egui::Rect::from_min_size(step_rect.min, egui::vec2(group_w, PICKER_STEPPER_H));
                    let cols_group = egui::Rect::from_min_size(
                        egui::pos2(step_rect.left() + group_w + group_gap, step_rect.top()),
                        egui::vec2(group_w, PICKER_STEPPER_H),
                    );
                    rows = (rows as isize
                        + paint_stepper(
                            ui,
                            rows_group,
                            "行",
                            rows,
                            TABLE_MIN_ROWS,
                            TABLE_MAX_ROWS,
                            "rows",
                            &p,
                        ))
                    .clamp(TABLE_MIN_ROWS as isize, TABLE_MAX_ROWS as isize)
                        as usize;
                    cols = (cols as isize
                        + paint_stepper(
                            ui,
                            cols_group,
                            "列",
                            cols,
                            TABLE_MIN_COLS,
                            TABLE_MAX_COLS,
                            "cols",
                            &p,
                        ))
                    .clamp(TABLE_MIN_COLS as isize, TABLE_MAX_COLS as isize)
                        as usize;
                    ui.add_space(8.0);

                    // ---- 底部：当前尺寸 + 插入按钮 ----
                    let (foot, _) = ui.allocate_exact_size(
                        egui::vec2(PICKER_GRID_W, PICKER_FOOTER_H),
                        egui::Sense::hover(),
                    );
                    let summary = format!("{rows} 行 × {cols} 列");
                    let sg = p.layout_no_wrap(
                        summary,
                        egui::FontId::proportional(11.5),
                        pal.ink_soft,
                    );
                    p.galley(
                        egui::pos2(foot.left() + 2.0, foot.center().y - sg.size().y * 0.5),
                        sg.clone(),
                        pal.ink_soft,
                    );
                    let btn_w = 56.0;
                    let btn_rect = egui::Rect::from_min_size(
                        egui::pos2(foot.right() - btn_w, foot.center().y - 13.0),
                        egui::vec2(btn_w, 26.0),
                    );
                    let btn_resp = ui
                        .interact(
                            btn_rect,
                            ui.make_persistent_id("table_picker_insert"),
                            egui::Sense::click(),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let br = if btn_resp.hovered() {
                        btn_rect.translate(egui::vec2(0.0, -1.0))
                    } else {
                        btn_rect
                    };
                    if btn_resp.hovered() {
                        paint_soft_shadow(
                            &p,
                            br,
                            7,
                            accent_alpha(pal.primary, 90),
                            6.0,
                            14.0,
                        );
                    }
                    paint_gradient_rounded(&p, br, 7, pal.primary, pal.primary2);
                    let ig = p.layout_no_wrap(
                        "插入".to_owned(),
                        egui::FontId::proportional(12.0),
                        Color32::WHITE,
                    );
                    p.galley(
                        egui::pos2(
                            br.center().x - ig.size().x * 0.5,
                            br.center().y - ig.size().y * 0.5,
                        ),
                        ig,
                        Color32::WHITE,
                    );
                    if btn_resp.clicked() {
                        confirm = true;
                    }
                });
            });
        self.table_picker_rect = Some(output.response.rect);
        self.table_caption_text = caption;
        self.table_picker_rows = rows;
        self.table_picker_cols = cols;

        // Enter 按当前尺寸插入；Esc 关闭。
        let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if enter {
            confirm = true;
        }
        if esc {
            cancel = true;
        }

        if confirm && !cancel {
            let cap = crate::ast::normalize_table_caption(&self.table_caption_text);
            let table_src = table_template(rows, cols);
            let src = if cap.is_empty() {
                table_src
            } else {
                format!(": {cap}\n\n{table_src}")
            };
            editor::insert_template(&mut self.doc, &mut self.editor, &src);
            self.on_changed();
            self.close_table_picker();
            return;
        }
        if cancel {
            self.close_table_picker();
        }
    }
    /// 表格标题弹窗：插入后可随时添加 / 修改 / 移除可选标题。
    /// 标题固定在表格上方居中，源码按 Pandoc 兼容的 `: 标题` 保存。
    pub(crate) fn table_caption_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.table_caption_dialog.clone() else {
            return;
        };
        let saved = match self.doc.blocks.get(state.idx) {
            Some(crate::ast::Block::Table { caption, .. }) => caption.clone(),
            _ => {
                self.table_caption_dialog = None;
                return;
            }
        };
        let has_saved = !saved.trim().is_empty();
        let dark = self.theme.kind == crate::theme::ThemeKind::Dark;
        let pal = ImPalette::new(dark);
        let screen = ctx.content_rect();
        let mut cancel = false;
        let mut confirm = false;
        let mut remove = false;

        let mask_resp = egui::Area::new(egui::Id::unique("table_caption_mask"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(r, 0.0, pal.mask);
                resp.clicked()
            });
        if mask_resp.inner {
            cancel = true;
        }

        let card_w = 480.0_f32;
        let pad_x = 24.0_f32;
        let content_w = card_w - pad_x * 2.0;
        let mut text = state.text.clone();
        let focus = state.focus;
        state.focus = false;
        let title = if has_saved {
            "编辑表格标题"
        } else {
            "添加表格标题"
        };

        let card_resp = egui::Area::new(egui::Id::unique("table_caption_card"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.center())
            .pivot(egui::Align2::CENTER_CENTER)
            .show(ctx, |ui| {
                let shadow = egui::epaint::Shadow {
                    offset: [0, 24],
                    blur: 48,
                    spread: 0,
                    color: if dark {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 150)
                    } else {
                        Color32::from_rgba_unmultiplied(30, 40, 100, 70)
                    },
                };
                let frame = egui::Frame::new()
                    .fill(pal.card)
                    .stroke(egui::Stroke::new(1.0, pal.card_border))
                    .corner_radius(20.0)
                    .inner_margin(egui::Margin {
                        left: pad_x as i8,
                        right: pad_x as i8,
                        top: 22,
                        bottom: 18,
                    })
                    .shadow(shadow);
                let inner = frame.show(ui, |ui| {
                    ui.set_width(content_w);
                    let title_g = ui.painter().layout_no_wrap(
                        title.to_owned(),
                        bold(16.0),
                        pal.ink,
                    );
                    let (tr, _) = ui.allocate_exact_size(
                        egui::Vec2::new(content_w, title_g.size().y),
                        egui::Sense::hover(),
                    );
                    ui.painter().galley(tr.min, title_g, pal.ink);
                    ui.add_space(3.0);
                    let sub_g = layout_wrapped(
                        ui.painter(),
                        "可选，留空即不显示；标题固定在表格上方居中，导出时按 Pandoc 兼容的 “: 标题” 语法保存，可被 Word / PDF 转换识别。",
                        egui::FontId::proportional(12.0),
                        pal.muted,
                        content_w - 34.0,
                        19.0,
                    );
                    let (sr, _) = ui.allocate_exact_size(
                        egui::Vec2::new(content_w, sub_g.size().y),
                        egui::Sense::hover(),
                    );
                    ui.painter().galley(sr.min, sub_g, pal.muted);
                    ui.add_space(16.0);

                    let lg = ui.painter().layout_no_wrap(
                        "表格标题（可选）".to_owned(),
                        bold(12.0),
                        pal.ink_soft,
                    );
                    let (lr, _) = ui.allocate_exact_size(
                        egui::Vec2::new(content_w, lg.size().y),
                        egui::Sense::hover(),
                    );
                    ui.painter().galley(lr.min, lg, pal.ink_soft);
                    ui.add_space(7.0);
                    let resp = ui
                        .push_id("table_caption_dialog_input", |ui| {
                            let edit = egui::TextEdit::singleline(&mut text)
                                .font(egui::FontId::proportional(13.0))
                                .text_color(pal.ink)
                                .hint_text(
                                    egui::RichText::new("例如：核心模块交付进度一览")
                                        .color(pal.muted),
                                )
                                .frame(egui::Frame::NONE.fill(pal.hover_bg).inner_margin(
                                    egui::Margin {
                                        left: 13,
                                        right: 13,
                                        top: 11,
                                        bottom: 11,
                                    },
                                ))
                                .desired_width(content_w);
                            ui.add(edit)
                        })
                        .inner;
                    if focus {
                        resp.request_focus();
                    }
                    if resp.changed() {
                        text = text.chars().take(80).collect();
                    }
                    ui.add_space(14.0);
                    let line_rect = {
                        let (r, _) = ui.allocate_exact_size(
                            egui::Vec2::new(content_w, 1.0),
                            egui::Sense::hover(),
                        );
                        r
                    };
                    ui.painter().line_segment(
                        [
                            egui::Pos2::new(line_rect.left(), line_rect.top() + 0.5),
                            egui::Pos2::new(line_rect.right(), line_rect.top() + 0.5),
                        ],
                        egui::Stroke::new(1.0, pal.line),
                    );
                    ui.add_space(14.0);
                    let (foot_rect, _) = ui.allocate_exact_size(
                        egui::Vec2::new(content_w, 36.0),
                        egui::Sense::hover(),
                    );
                    let btn_font = egui::FontId::proportional(12.5);
                    let cancel_w = (ui
                        .painter()
                        .layout_no_wrap("取消".to_owned(), btn_font.clone(), pal.ink_soft)
                        .size()
                        .x
                        + 36.0)
                        .max(60.0);
                    let ok_w = (ui
                        .painter()
                        .layout_no_wrap("确定".to_owned(), btn_font.clone(), Color32::WHITE)
                        .size()
                        .x
                        + 36.0)
                        .max(60.0);
                    let ok_rect = egui::Rect::from_min_size(
                        egui::Pos2::new(foot_rect.right() - ok_w, foot_rect.top()),
                        egui::Vec2::new(ok_w, 36.0),
                    );
                    let cancel_rect = egui::Rect::from_min_size(
                        egui::Pos2::new(ok_rect.left() - 10.0 - cancel_w, foot_rect.top()),
                        egui::Vec2::new(cancel_w, 36.0),
                    );
                    let c_resp = ui.interact(
                        cancel_rect,
                        egui::Id::unique("table_caption_cancel_btn"),
                        egui::Sense::click(),
                    );
                    let o_resp = ui.interact(
                        ok_rect,
                        egui::Id::unique("table_caption_ok_btn"),
                        egui::Sense::click(),
                    );
                    // 已有标题时底部左侧提供「移除标题」。
                    let mut rem_resp: Option<egui::Response> = None;
                    let rem_w = 78.0;
                    let rem_rect = egui::Rect::from_min_size(
                        egui::Pos2::new(foot_rect.left(), foot_rect.top()),
                        egui::Vec2::new(rem_w, 36.0),
                    );
                    if has_saved {
                        rem_resp = Some(ui.interact(
                            rem_rect,
                            egui::Id::unique("table_caption_remove_btn"),
                            egui::Sense::click(),
                        ));
                    }
                    let p = ui.painter();
                    let any_hover = c_resp.hovered()
                        || o_resp.hovered()
                        || rem_resp.as_ref().is_some_and(|r| r.hovered());
                    if any_hover {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    // 取消按钮
                    let cr = if c_resp.hovered() {
                        cancel_rect.translate(egui::vec2(0.0, -1.0))
                    } else {
                        cancel_rect
                    };
                    if c_resp.hovered() {
                        paint_soft_shadow(p, cr, 11, pal.glow, 4.0, 14.0);
                    }
                    paint_crisp_rounded_fill(p, cr, 11, pal.hover_bg);
                    paint_crisp_rounded_stroke(
                        p,
                        cr,
                        11,
                        1.0,
                        if c_resp.hovered() {
                            pal.primary
                        } else {
                            pal.card_border
                        },
                    );
                    let cg = p.layout_no_wrap("取消".to_owned(), btn_font.clone(), pal.ink_soft);
                    p.galley(
                        egui::Pos2::new(
                            cr.center().x - cg.size().x / 2.0,
                            cr.center().y - cg.size().y / 2.0,
                        ),
                        cg,
                        pal.ink_soft,
                    );
                    if c_resp.clicked() {
                        cancel = true;
                    }
                    // 确定按钮
                    let or = if o_resp.hovered() {
                        ok_rect.translate(egui::vec2(0.0, -1.0))
                    } else {
                        ok_rect
                    };
                    if o_resp.hovered() {
                        paint_soft_shadow(
                            p,
                            or,
                            11,
                            Color32::from_rgba_unmultiplied(
                                pal.primary.r(),
                                pal.primary.g(),
                                pal.primary.b(),
                                150,
                            ),
                            4.0,
                            14.0,
                        );
                    }
                    paint_gradient_rounded(p, or, 11, pal.primary, pal.primary2);
                    let og = p.layout_no_wrap("确定".to_owned(), btn_font.clone(), Color32::WHITE);
                    p.galley(
                        egui::Pos2::new(
                            or.center().x - og.size().x / 2.0,
                            or.center().y - og.size().y / 2.0,
                        ),
                        og,
                        Color32::WHITE,
                    );
                    if o_resp.clicked() {
                        confirm = true;
                    }
                    if let Some(rr) = rem_resp {
                        let rr2 = if rr.hovered() {
                            rem_rect.translate(egui::vec2(0.0, -1.0))
                        } else {
                            rem_rect
                        };
                        if rr.hovered() {
                            p.rect_filled(
                                rr2,
                                10.0,
                                Color32::from_rgba_unmultiplied(220, 70, 90, 22),
                            );
                        }
                        let danger = Color32::from_rgb(208, 70, 88);
                        let rg = p.layout_no_wrap("移除标题".to_owned(), btn_font, danger);
                        p.galley(
                            egui::Pos2::new(
                                rr2.center().x - rg.size().x / 2.0,
                                rr2.center().y - rg.size().y / 2.0,
                            ),
                            rg,
                            danger,
                        );
                        if rr.clicked() {
                            remove = true;
                        }
                    }
                });
                // 右上角 ×
                let card = inner.response.rect;
                let x_rect = egui::Rect::from_min_size(
                    egui::Pos2::new(card.right() - 14.0 - 30.0, card.top() + 14.0),
                    egui::Vec2::splat(30.0),
                );
                let x_resp = ui.interact(
                    x_rect,
                    egui::Id::unique("table_caption_close_btn"),
                    egui::Sense::click(),
                );
                if x_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                paint_close_button(ui.painter(), x_rect, &pal, x_resp.hovered());
                if x_resp.clicked() {
                    cancel = true;
                }
                inner
            });

        // 记录输入框内容与焦点状态，下一帧继续编辑。
        self.table_caption_dialog = Some(TableCaptionDialogState {
            idx: state.idx,
            text: text.clone(),
            focus: false,
        });

        let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if enter {
            confirm = true;
        }
        if esc {
            cancel = true;
        }

        let idx = state.idx;
        let mut changed_doc = false;
        if remove
            || (confirm
                && !cancel
                && crate::ast::normalize_table_caption(&text).is_empty()
                && has_saved)
        {
            changed_doc = editor::set_table_caption(&mut self.doc, idx, "");
            if changed_doc {
                self.clear_table_draft_for(idx);
                self.on_changed();
            }
            self.notify(
                ctx,
                if remove {
                    "已移除表格标题"
                } else {
                    "未设置表格标题"
                }
                .to_string(),
            );
            self.table_caption_dialog = None;
            return;
        }
        if confirm && !cancel {
            let cap = crate::ast::normalize_table_caption(&text);
            if cap != saved.trim() {
                changed_doc = editor::set_table_caption(&mut self.doc, idx, &cap);
                if changed_doc {
                    self.clear_table_draft_for(idx);
                    self.on_changed();
                }
            }
            self.notify(
                ctx,
                if cap.is_empty() {
                    "未设置表格标题"
                } else if has_saved {
                    "已更新表格标题"
                } else {
                    "已设置表格标题"
                }
                .to_string(),
            );
            self.table_caption_dialog = None;
            return;
        }
        if cancel {
            self.table_caption_dialog = None;
        }
        let _ = (card_resp, changed_doc);
    }

    /// 表格结构变化时丢弃旧的单元格草稿，避免旧草稿写回覆盖新标题。
    fn clear_table_draft_for(&mut self, idx: usize) {
        if matches!(self.editor.table_draft.as_ref(), Some((i, _, _)) if *i == idx) {
            self.editor.table_draft = None;
            self.editor.table_draft_dirty = false;
        }
    }
}
