//! 「插入表格」弹窗：形态对齐 `markdown-toolbar.html` 的 `form()` / `modal()`。
//!
//! 440px 卡片、标题 + 说明、两个 40px 高数字输入（行数含表头默认 4、列数默认 3）、
//! 底部「取消 / 确定」按钮，Enter 提交、Esc / 点遮罩 / 右上 × 关闭。

use super::super::paint::{
    paint_crisp_rounded_fill, paint_crisp_rounded_stroke, paint_gradient_rounded,
};
use super::image_insert::{ImPalette, paint_close_button, paint_soft_shadow};
use super::*;

const CARD_W: f32 = 440.0;
const PAD_X: f32 = 24.0;
const CONTENT_W: f32 = CARD_W - PAD_X * 2.0;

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
        self.table_rows_text = "4".to_string();
        self.table_cols_text = "3".to_string();
        self.table_dialog_focus = true;
    }

    pub(super) fn table_insert_dialog(&mut self, ctx: &egui::Context) {
        if !self.table_dialog {
            return;
        }
        let dark = self.theme.kind == crate::theme::ThemeKind::Dark;
        let pal = ImPalette::new(dark);
        let screen = ctx.content_rect();
        let mut cancel = false;
        let mut confirm = false;

        // 遮罩：点击空白关闭。
        let mask_resp = egui::Area::new(egui::Id::unique("table_insert_mask"))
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

        let mut caption_text = self.table_caption_text.clone();
        let mut rows_text = self.table_rows_text.clone();
        let mut cols_text = self.table_cols_text.clone();
        let mut focus_first = self.table_dialog_focus;
        self.table_dialog_focus = false;

        let card_resp = egui::Area::new(egui::Id::unique("table_insert_card"))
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
                        left: PAD_X as i8,
                        right: PAD_X as i8,
                        top: 22,
                        bottom: 18,
                    })
                    .shadow(shadow);
                let inner = frame.show(ui, |ui| {
                    ui.set_width(CONTENT_W);
                    // ---- 头部：标题 + 说明（右侧给 × 留 34px）----
                    let title_g =
                        ui.painter()
                            .layout_no_wrap("插入表格".to_owned(), bold(16.0), pal.ink);
                    let (title_rect, _) = ui.allocate_exact_size(
                        egui::Vec2::new(CONTENT_W, title_g.size().y),
                        egui::Sense::hover(),
                    );
                    ui.painter().galley(title_rect.min, title_g, pal.ink);
                    ui.add_space(3.0);
                    let sub_g = layout_wrapped(
                        ui.painter(),
                        "选择行数与列数；标题可选，留空则只插入纯表格，不生成标题或占位文字。",
                        egui::FontId::proportional(12.0),
                        pal.muted,
                        CONTENT_W - 34.0,
                        19.0,
                    );
                    let (sub_rect, _) = ui.allocate_exact_size(
                        egui::Vec2::new(CONTENT_W, sub_g.size().y),
                        egui::Sense::hover(),
                    );
                    ui.painter().galley(sub_rect.min, sub_g, pal.muted);
                    ui.add_space(16.0);

                    // ---- 行数（含表头） ----
                    let field = |ui: &mut egui::Ui,
                                 id_salt: &'static str,
                                 label: &str,
                                 hint: &str,
                                 text: &mut String,
                                 focus: &mut bool|
                     -> egui::Response {
                        ui.add_space(10.0);
                        let lg =
                            ui.painter()
                                .layout_no_wrap(label.to_owned(), bold(12.0), pal.ink_soft);
                        let (lr, _) = ui.allocate_exact_size(
                            egui::Vec2::new(CONTENT_W, lg.size().y),
                            egui::Sense::hover(),
                        );
                        ui.painter().galley(lr.min, lg, pal.ink_soft);
                        ui.add_space(7.0);
                        let resp = ui
                            .push_id(id_salt, |ui| {
                                let edit = egui::TextEdit::singleline(text)
                                    .font(egui::FontId::proportional(13.0))
                                    .text_color(pal.ink)
                                    .hint_text(egui::RichText::new(hint).color(pal.muted))
                                    .frame(egui::Frame::NONE.fill(pal.hover_bg).inner_margin(
                                        egui::Margin {
                                            left: 13,
                                            right: 13,
                                            top: 11,
                                            bottom: 11,
                                        },
                                    ))
                                    .desired_width(CONTENT_W);
                                ui.add(edit)
                            })
                            .inner;
                        if *focus {
                            resp.request_focus();
                        }
                        let focused = *focus || resp.has_focus();
                        *focus = false;
                        let p = ui.painter();
                        // 边框：聚焦时主题色 + 4px 柔光，否则 1px 细线。
                        if focused {
                            paint_crisp_rounded_stroke(p, resp.rect.expand(4.0), 15, 4.0, pal.glow);
                            paint_crisp_rounded_stroke(p, resp.rect, 11, 1.0, pal.primary);
                        } else {
                            paint_crisp_rounded_stroke(p, resp.rect, 11, 1.0, pal.card_border);
                        }
                        ui.add_space(12.0);
                        resp
                    };

                    // 标题可选：默认留空，不生成任何占位标题。
                    let caption_resp = field(
                        ui,
                        "table_dialog_caption",
                        "表格标题（可选）",
                        "留空则不添加标题，例如：核心模块交付进度一览",
                        &mut caption_text,
                        &mut focus_first,
                    );
                    if caption_resp.changed() {
                        caption_text = caption_text.chars().take(80).collect();
                    }
                    let mut focus_rows = false;
                    let rows_resp = field(
                        ui,
                        "table_dialog_rows",
                        "行数（含表头）",
                        "",
                        &mut rows_text,
                        &mut focus_rows,
                    );
                    if rows_resp.changed() {
                        rows_text = rows_text
                            .chars()
                            .filter(|c| c.is_ascii_digit())
                            .take(3)
                            .collect();
                    }
                    // 列数字段不需要单独自动聚焦，但若用户点了它仍是正常输入框。
                    let mut cols_focus = false;
                    let cols_resp = field(
                        ui,
                        "table_dialog_cols",
                        "列数",
                        "",
                        &mut cols_text,
                        &mut cols_focus,
                    );
                    if cols_resp.changed() {
                        cols_text = cols_text
                            .chars()
                            .filter(|c| c.is_ascii_digit())
                            .take(3)
                            .collect();
                    }

                    // ---- 底部：分隔线 + 取消 / 确定 ----
                    ui.add_space(6.0);
                    let (line_rect, _) = ui.allocate_exact_size(
                        egui::Vec2::new(CONTENT_W, 15.0),
                        egui::Sense::hover(),
                    );
                    ui.painter().line_segment(
                        [
                            egui::Pos2::new(line_rect.left(), line_rect.top() + 0.5),
                            egui::Pos2::new(line_rect.right(), line_rect.top() + 0.5),
                        ],
                        egui::Stroke::new(1.0, pal.line),
                    );
                    ui.add_space(14.0);
                    let (foot_rect, _) = ui.allocate_exact_size(
                        egui::Vec2::new(CONTENT_W, 36.0),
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
                    let cancel_id = egui::Id::unique("table_dialog_cancel_btn");
                    let ok_id = egui::Id::unique("table_dialog_ok_btn");
                    let c_resp = ui.interact(cancel_rect, cancel_id, egui::Sense::click());
                    let o_resp = ui.interact(ok_rect, ok_id, egui::Sense::click());
                    let p = ui.painter();
                    if c_resp.hovered() || o_resp.hovered() {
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
                    let cc = if c_resp.hovered() {
                        pal.primary
                    } else {
                        pal.ink_soft
                    };
                    let cg = p.layout_no_wrap("取消".to_owned(), btn_font.clone(), cc);
                    p.galley(
                        egui::Pos2::new(
                            cr.center().x - cg.size().x / 2.0,
                            cr.center().y - cg.size().y / 2.0,
                        ),
                        cg,
                        cc,
                    );
                    if c_resp.clicked() {
                        cancel = true;
                    }
                    // 确定按钮：主题渐变 + 柔光阴影
                    let or = if o_resp.hovered() {
                        ok_rect.translate(egui::vec2(0.0, -1.0))
                    } else {
                        ok_rect
                    };
                    paint_soft_shadow(
                        p,
                        or,
                        11,
                        if o_resp.hovered() {
                            Color32::from_rgba_unmultiplied(
                                pal.primary.r(),
                                pal.primary.g(),
                                pal.primary.b(),
                                150,
                            )
                        } else {
                            Color32::from_rgba_unmultiplied(
                                pal.primary.r(),
                                pal.primary.g(),
                                pal.primary.b(),
                                100,
                            )
                        },
                        8.0,
                        18.0,
                    );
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
                });
                // 右上角 ×（绝对定位在卡片右上）。
                let card = inner.response.rect;
                let x_rect = egui::Rect::from_min_size(
                    egui::Pos2::new(card.right() - 14.0 - 30.0, card.top() + 14.0),
                    egui::Vec2::splat(30.0),
                );
                let x_id = egui::Id::unique("table_dialog_close_btn");
                let x_resp = ui.interact(x_rect, x_id, egui::Sense::click());
                if x_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                paint_close_button(ui.painter(), x_rect, &pal, x_resp.hovered());
                if x_resp.clicked() {
                    cancel = true;
                }
                inner
            });

        self.table_caption_text = caption_text;
        self.table_rows_text = rows_text;
        self.table_cols_text = cols_text;

        // Enter 提交（非 textarea）；Esc 关闭。
        let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if enter {
            confirm = true;
        }
        if esc {
            cancel = true;
        }

        if confirm && !cancel {
            let parse = |s: &str, fallback: i32| -> i32 {
                let v = s
                    .trim()
                    .parse::<i32>()
                    .ok()
                    .filter(|n| *n != 0)
                    .unwrap_or(fallback);
                v
            };
            let r = parse(&self.table_rows_text, 3).clamp(2, 20) as usize;
            let c = parse(&self.table_cols_text, 3).clamp(1, 10) as usize;
            let cap = crate::ast::normalize_table_caption(&self.table_caption_text);
            let table_src = table_template(r, c);
            let src = if cap.is_empty() {
                table_src
            } else {
                format!(": {cap}\n\n{table_src}")
            };
            editor::insert_template(&mut self.doc, &mut self.editor, &src);
            self.on_changed();
        }
        let _ = &card_resp;
        if confirm || cancel {
            self.table_dialog = false;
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
