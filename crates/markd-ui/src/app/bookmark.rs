//! 书签界面：打开文章时的右上角「我的书签」浮卡，以及点击书签标记后弹出的
//! 位置信息 / 我的书签列表 / 添加 / 删除 / 跳转弹窗。

use super::*;
use crate::anchor;
use crate::theme::ThemeKind;

const BM: Color32 = Color32::from_rgb(217, 134, 59);

/// 书签配色：浅底 / 深色字 / 卡片底。
fn bm_palette(theme: &Theme) -> (Color32, Color32, Color32) {
    match theme.kind {
        ThemeKind::Light => (
            Color32::from_rgb(253, 241, 228),
            Color32::from_rgb(185, 106, 40),
            Color32::from_rgb(255, 252, 248),
        ),
        ThemeKind::Dark => (
            Color32::from_rgb(78, 58, 40),
            Color32::from_rgb(244, 177, 112),
            Color32::from_rgb(38, 34, 32),
        ),
    }
}

/// 白色 / 单色实心书签图标（同正文标记的剪影：上半矩形 + 两片下摆三角）。
fn paint_bookmark_glyph(painter: &egui::Painter, center: egui::Pos2, size: f32, color: Color32) {
    let hw = size * 0.29;
    let top = center.y - size * 0.32;
    let notch = center.y + size * 0.12;
    let bottom = center.y + size * 0.32;
    let cx = center.x;
    painter.rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(cx - hw, top),
            egui::pos2(cx + hw, notch),
        ),
        egui::CornerRadius::same(1),
        color,
    );
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(cx - hw, notch),
            egui::pos2(cx, notch),
            egui::pos2(cx - hw, bottom),
        ],
        color,
        egui::Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(cx + hw, notch),
            egui::pos2(cx, notch),
            egui::pos2(cx + hw, bottom),
        ],
        color,
        egui::Stroke::NONE,
    ));
}

/// 浅橙圆角图标盒 + 书签图标。
fn bookmark_icon_box(ui: &mut egui::Ui, size: f32, soft: Color32, deep: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same((size * 0.26) as u8), soft);
    paint_bookmark_glyph(ui.painter(), rect.center(), size * 0.5, deep);
    resp
}

/// 圆角胶囊计数徽标。
fn count_pill(ui: &mut egui::Ui, n: usize, soft: Color32, deep: Color32) {
    let text = n.to_string();
    let font = egui::FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(text.clone(), font.clone(), deep);
    let w = (galley.size().x + 16.0).max(26.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 20.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, egui::CornerRadius::same(10), soft);
    ui.painter().galley(
        egui::pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5),
        galley,
        deep,
    );
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        s.chars().take(max.saturating_sub(1)).collect::<String>() + "…"
    } else {
        s.to_string()
    }
}

/// 细横向分隔线。
fn hline(ui: &mut egui::Ui, color: Color32, inset: f32) {
    let w = (ui.available_width() - inset * 2.0).max(0.0);
    ui.add_space(0.0);
    ui.horizontal(|ui| {
        ui.add_space(inset);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 0.0, color);
    });
}

impl MarkdApp {
    pub(super) fn open_bookmark_dialog(&mut self, selected: Option<String>) {
        self.bookmark_dialog.open = true;
        self.bookmark_dialog.selected = selected;
        self.bookmark_tip_pending = false;
        self.bookmark_tip_until = None;
        self.menu = None;
        self.ctx_menu = None;
        self.image_ctx_menu = None;
        self.outline_ctx_menu = None;
    }

    /// 打开文章后编辑区右上角的「我的书签」浮卡，4.5s 后淡出自动消失。
    pub(super) fn bookmark_tip_overlay(&mut self, ctx: &egui::Context, edit_rect: egui::Rect) {
        if edit_rect.width() <= 0.0 || edit_rect.height() <= 0.0 {
            return;
        }
        if self.bookmark_tip_pending {
            self.bookmark_tip_pending = false;
            let now = ctx.input(|i| i.time);
            self.bookmark_tip_until = Some(now + 4.5);
            ctx.request_repaint_after(std::time::Duration::from_millis(4500));
        }
        let Some(until) = self.bookmark_tip_until else {
            return;
        };
        let now = ctx.input(|i| i.time);
        if now >= until {
            self.bookmark_tip_until = None;
            return;
        }
        let remaining = until - now;
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(remaining.max(0.016)));
        let fade = (remaining as f32 / 0.55).clamp(0.0, 1.0);

        let theme = self.theme.clone();
        let (soft, deep, tip_bg) = bm_palette(&theme);
        let bookmarks = anchor::bookmarks(&self.doc.blocks);
        let count = bookmarks.len();
        let width = 288.0_f32;
        let x = (edit_rect.right() - width - 22.0).max(edit_rect.left() + 12.0);
        let y = edit_rect.top() + 16.0;

        let mut clicked = false;
        egui::Area::new(egui::Id::unique("bookmark_tip_overlay"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(x, y))
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_opacity(fade);
                let card = egui::Frame::new()
                    .fill(tip_bg)
                    .stroke(egui::Stroke::new(1.0, theme.border))
                    .corner_radius(egui::CornerRadius::same(14))
                    .inner_margin(egui::Margin::same(14))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 8],
                        blur: 24,
                        spread: 0,
                        color: Color32::from_black_alpha(if theme.kind.is_dark() { 90 } else { 28 }),
                    })
                    .show(ui, |ui| {
                        ui.set_width(width - 28.0);
                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                        ui.horizontal(|ui| {
                            bookmark_icon_box(ui, 30.0, soft, deep);
                            ui.add_space(10.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new("我的书签")
                                        .size(14.5)
                                        .strong()
                                        .color(theme.text),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "共 {} 个 · 点击卡片管理书签",
                                        count
                                    ))
                                    .size(11.0)
                                    .color(theme.dim),
                                );
                            });
                        });
                        ui.add_space(10.0);
                        if bookmarks.is_empty() {
                            ui.label(
                                egui::RichText::new("还没有书签，在正文中放好光标，点「书签」添加")
                                    .size(12.0)
                                    .color(theme.dim),
                            );
                        } else {
                            for (i, bm) in bookmarks.iter().take(3).enumerate() {
                                if i > 0 {
                                    ui.add_space(6.0);
                                }
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!("{:02}", bm.number))
                                            .size(11.0)
                                            .strong()
                                            .color(deep),
                                    );
                                    ui.add_space(8.0);
                                    ui.vertical(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "第 {} 行 · 列 {}",
                                                bm.line, bm.col
                                            ))
                                            .size(12.0)
                                            .strong()
                                            .color(deep),
                                        );
                                        ui.label(
                                            egui::RichText::new(truncate_chars(&bm.snippet, 26))
                                                .size(11.5)
                                                .color(theme.dim),
                                        );
                                    });
                                });
                            }
                            if count > 3 {
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new(format!("还有 {} 个书签…", count - 3))
                                        .size(11.0)
                                        .color(theme.dim),
                                );
                            }
                        }
                    });
                let resp = ui
                    .interact(
                        card.response.rect,
                        ui.scope_id().with("bookmark_tip_click"),
                        egui::Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.clicked() {
                    clicked = true;
                }
            });
        if clicked {
            self.bookmark_tip_until = None;
            self.open_bookmark_dialog(None);
        }
    }

    /// 书签弹窗：位置信息 + 我的书签列表 + 添加 / 删除 / 跳转。
    pub(super) fn bookmark_dialog_window(&mut self, ctx: &egui::Context) {
        if !self.bookmark_dialog.open {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.bookmark_dialog.open = false;
            return;
        }
        let theme = self.theme.clone();
        let dark = theme.kind.is_dark();
        let (soft, deep, card_bg) = bm_palette(&theme);
        let bookmarks = anchor::bookmarks(&self.doc.blocks);
        let (cur_line, cur_col, cur_snippet) =
            editor::cursor_bookmark_location(&self.doc, &self.editor);
        let selected = self.bookmark_dialog.selected.clone();
        let mut close_clicked = false;
        let mut add_clicked = false;
        let mut delete_id: Option<String> = None;
        let mut jump: Option<(usize, String)> = None;

        egui::Window::new("我的书签")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .min_width(480.0)
            .max_width(480.0)
            .frame(
                egui::Frame::new()
                    .fill(card_bg)
                    .stroke(egui::Stroke::new(1.0, theme.border))
                    .corner_radius(egui::CornerRadius::same(16))
                    .inner_margin(egui::Margin::same(0))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 14],
                        blur: 44,
                        spread: 0,
                        color: Color32::from_black_alpha(if dark { 120 } else { 38 }),
                    }),
            )
            .show(ctx, |ui| {
                ui.set_width(480.0);
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

                // ---------------- 头部 ----------------
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 22,
                        right: 16,
                        top: 18,
                        bottom: 16,
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            bookmark_icon_box(ui, 36.0, soft, deep);
                            ui.add_space(12.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new("我的书签")
                                        .size(18.0)
                                        .strong()
                                        .color(theme.text),
                                );
                                ui.add_space(3.0);
                                ui.label(
                                    egui::RichText::new("管理当前文档中的书签位置")
                                        .size(11.5)
                                        .color(theme.dim),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let close = egui::Button::new(
                                        egui::RichText::new("×")
                                            .size(20.0)
                                            .color(theme.dim),
                                    )
                                    .frame(false)
                                    .min_size(egui::vec2(28.0, 28.0));
                                    if ui
                                        .add(close)
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .on_hover_text("关闭")
                                        .clicked()
                                    {
                                        close_clicked = true;
                                    }
                                },
                            );
                        });
                    });
                hline(ui, theme.border, 0.0);

                // ---------------- 当前位置 + 添加 ----------------
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 20,
                        right: 20,
                        top: 16,
                        bottom: 14,
                    })
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .fill(if dark {
                                Color32::from_rgb(46, 41, 37)
                            } else {
                                Color32::from_rgb(250, 247, 243)
                            })
                            .stroke(egui::Stroke::new(1.0, theme.border))
                            .corner_radius(egui::CornerRadius::same(11))
                            .inner_margin(egui::Margin::same(12))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.set_min_width(ui.available_width() - 126.0);
                                        ui.label(
                                            egui::RichText::new("当前光标位置")
                                                .size(11.5)
                                                .color(theme.dim),
                                        );
                                        ui.add_space(3.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "第 {} 行 · 列 {}",
                                                cur_line, cur_col
                                            ))
                                            .size(13.5)
                                            .strong()
                                            .color(deep),
                                        );
                                        ui.add_space(3.0);
                                        ui.label(
                                            egui::RichText::new(truncate_chars(
                                                &cur_snippet,
                                                30,
                                            ))
                                            .size(11.5)
                                            .color(theme.dim),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let add = egui::Button::new(
                                                egui::RichText::new("＋ 添加书签")
                                                    .size(13.0)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(BM)
                                            .stroke(egui::Stroke::NONE)
                                            .corner_radius(egui::CornerRadius::same(9))
                                            .min_size(egui::vec2(108.0, 36.0));
                                            if ui
                                                .add(add)
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                add_clicked = true;
                                            }
                                        },
                                    );
                                });
                            });
                    });

                // ---------------- 我的书签列表 ----------------
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 20,
                        right: 20,
                        top: 4,
                        bottom: 18,
                    })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("书签列表")
                                    .size(13.5)
                                    .strong()
                                    .color(theme.text),
                            );
                            ui.add_space(8.0);
                            count_pill(ui, bookmarks.len(), soft, deep);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if !bookmarks.is_empty() {
                                        ui.label(
                                            egui::RichText::new("点击条目跳转")
                                                .size(11.0)
                                                .color(theme.dim),
                                        );
                                    }
                                },
                            );
                        });
                        ui.add_space(10.0);

                        // 选中（刚点过 / 刚从正文标记进入）的书签位置摘要。
                        if let Some(sel) = selected
                            .as_deref()
                            .and_then(|id| bookmarks.iter().find(|b| b.id == id))
                        {
                            egui::Frame::new()
                                .fill(soft)
                                .corner_radius(egui::CornerRadius::same(8))
                                .inner_margin(egui::Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("已选中")
                                                .size(11.0)
                                                .strong()
                                                .color(deep),
                                        );
                                        ui.add_space(6.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "第 {} 行 · 列 {}",
                                                sel.line, sel.col
                                            ))
                                            .size(11.5)
                                            .strong()
                                            .color(deep),
                                        );
                                        ui.add_space(6.0);
                                        ui.label(
                                            egui::RichText::new(truncate_chars(
                                                &sel.snippet,
                                                22,
                                            ))
                                            .size(11.0)
                                            .color(theme.dim),
                                        );
                                    });
                                });
                            ui.add_space(10.0);
                        }

                        if bookmarks.is_empty() {
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 168.0),
                                egui::Sense::hover(),
                            );
                            let cx = rect.center().x;
                            let cy = rect.top() + 54.0;
                            paint_bookmark_glyph(
                                ui.painter(),
                                egui::pos2(cx, cy),
                                42.0,
                                theme.dim.gamma_multiply(0.28),
                            );
                            ui.painter().text(
                                egui::pos2(cx, rect.top() + 94.0),
                                egui::Align2::CENTER_CENTER,
                                "还没有书签",
                                egui::FontId::proportional(13.5),
                                theme.text,
                            );
                            ui.painter().text(
                                egui::pos2(cx, rect.top() + 118.0),
                                egui::Align2::CENTER_CENTER,
                                "在正文中放好光标，点「添加书签」试试",
                                egui::FontId::proportional(11.5),
                                theme.dim,
                            );
                        } else {
                            let row_bg = if dark {
                                Color32::from_rgb(46, 42, 38)
                            } else {
                                Color32::from_rgb(255, 255, 255)
                            };
                            egui::ScrollArea::vertical()
                                .max_height(300.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    for (i, bm) in bookmarks.iter().enumerate() {
                                        if i > 0 {
                                            ui.add_space(9.0);
                                        }
                                        let is_active =
                                            selected.as_deref() == Some(bm.id.as_str());
                                        let (rect, resp) = ui.allocate_exact_size(
                                            egui::vec2(ui.available_width(), 58.0),
                                            egui::Sense::click(),
                                        );
                                        let hover_t = ui.ctx().animate_bool_with_time(
                                            egui::Id::unique((
                                                "bookmark_item_hover",
                                                bm.id.clone(),
                                            )),
                                            resp.hovered(),
                                            0.14,
                                        );
                                        let draw_rect = rect.translate(egui::vec2(
                                            -2.0 * hover_t,
                                            0.0,
                                        ));
                                        let fill = if is_active {
                                            soft
                                        } else if hover_t > 0.0 {
                                            if dark {
                                                Color32::from_rgb(50, 45, 41)
                                            } else {
                                                Color32::from_rgb(255, 249, 242)
                                            }
                                        } else {
                                            row_bg
                                        };
                                        let stroke_col = if is_active {
                                            BM
                                        } else if hover_t > 0.0 {
                                            BM.gamma_multiply(0.15 + 0.85 * hover_t)
                                        } else {
                                            theme.border
                                        };
                                        ui.painter().rect(
                                            draw_rect,
                                            egui::CornerRadius::same(11),
                                            fill,
                                            egui::Stroke::new(1.0, stroke_col),
                                            egui::StrokeKind::Inside,
                                        );
                                        // 左侧图标盒
                                        let ico = egui::Rect::from_center_size(
                                            egui::pos2(
                                                draw_rect.left() + 27.0,
                                                draw_rect.center().y,
                                            ),
                                            egui::vec2(30.0, 30.0),
                                        );
                                        ui.painter().rect_filled(
                                            ico,
                                            egui::CornerRadius::same(8),
                                            soft,
                                        );
                                        paint_bookmark_glyph(
                                            ui.painter(),
                                            ico.center(),
                                            15.0,
                                            deep,
                                        );
                                        // 两行文字：第 X 行 · 列 Y / 行摘要
                                        let text_x = draw_rect.left() + 52.0;
                                        ui.painter().text(
                                            egui::pos2(text_x, draw_rect.top() + 20.0),
                                            egui::Align2::LEFT_CENTER,
                                            format!("第 {} 行 · 列 {}", bm.line, bm.col),
                                            egui::FontId::proportional(12.5),
                                            deep,
                                        );
                                        ui.painter().text(
                                            egui::pos2(text_x, draw_rect.top() + 40.0),
                                            egui::Align2::LEFT_CENTER,
                                            truncate_chars(&bm.snippet, 30),
                                            egui::FontId::proportional(11.5),
                                            theme.dim,
                                        );
                                        // 右侧删除 ×
                                        let del_rect = egui::Rect::from_center_size(
                                            egui::pos2(
                                                draw_rect.right() - 20.0,
                                                draw_rect.center().y,
                                            ),
                                            egui::vec2(26.0, 26.0),
                                        );
                                        let del = ui
                                            .interact(
                                                del_rect,
                                                egui::Id::unique((
                                                    "bookmark_item_del",
                                                    bm.id.clone(),
                                                )),
                                                egui::Sense::click(),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .on_hover_text("删除书签");
                                        let del_col = if del.hovered() {
                                            BM
                                        } else {
                                            theme.dim
                                        };
                                        ui.painter().text(
                                            del_rect.center(),
                                            egui::Align2::CENTER_CENTER,
                                            "×",
                                            egui::FontId::proportional(18.0),
                                            del_col,
                                        );
                                        if del.clicked() {
                                            delete_id = Some(bm.id.clone());
                                        } else if resp.clicked() {
                                            jump = Some((bm.block, bm.id.clone()));
                                        }
                                    }
                                });
                        }
                    });
            });

        if close_clicked {
            self.bookmark_dialog.open = false;
            return;
        }
        if add_clicked {
            if let Some(id) = editor::insert_bookmark(&mut self.doc, &mut self.editor) {
                self.on_changed();
                crate::render::trigger_bookmark_flash(ctx, &id);
                self.bookmark_dialog.selected = Some(id);
                self.status = "已添加书签".to_string();
            } else {
                self.status = "书签要插在文字段落里：先点进段落、标题或列表".to_string();
            }
        }
        if let Some(id) = delete_id {
            if editor::remove_bookmark(&mut self.doc, &id).is_some() {
                self.on_changed();
                if self.bookmark_dialog.selected.as_deref() == Some(id.as_str()) {
                    self.bookmark_dialog.selected = None;
                }
                self.status = "已删除书签".to_string();
            }
        }
        if let Some((block, id)) = jump {
            self.jump_to_block(block);
            crate::render::trigger_bookmark_flash(ctx, &id);
            self.editor.last_cursor = 0;
            self.bookmark_dialog.selected = Some(id);
            self.bookmark_dialog.open = false;
            self.status = "已跳转到书签".to_string();
        }
    }
}
