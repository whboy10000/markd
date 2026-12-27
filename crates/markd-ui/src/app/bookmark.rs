//! 书签界面：打开文章时的右上角「我的书签」浮卡，以及点击书签标记后弹出的
//! 位置信息 / 我的书签列表 / 添加 / 删除 / 跳转弹窗。
//!
//! 配色跟随当前 `Theme` 的明暗：卡片用 `theme.bg`、内盒用 `theme.code_bg`、
//! 正文用 `theme.text` / `theme.dim`；强调色固定使用书签专用紫色
//! `theme.bookmark_color()` / `theme.bookmark_color2()`（与工具栏、活表等紫色 UI 一致），
//! 不再沿用偏蓝的默认 VS Code `accent`，也不会出现旧版暖橙色调。

use super::paint::{lerp_color, paint_gradient_rounded};
use super::*;
use crate::anchor;

/// 书签界面调色板：全部从当前主题派生，自定义主题色时自动同步。
struct BmPalette {
    dark: bool,
    card_bg: Color32,
    panel_bg: Color32,
    border: Color32,
    text: Color32,
    dim: Color32,
    accent: Color32,
    accent2: Color32,
    accent_text: Color32,
    soft: Color32,
    soft_hover: Color32,
    selected_bg: Color32,
    shadow: Color32,
}

impl BmPalette {
    fn from_theme(theme: &Theme) -> Self {
        let dark = theme.kind.is_dark();
        let accent = theme.bookmark_color();
        let accent2 = theme.bookmark_color2();
        let tint =
            |alpha: u8| Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), alpha);
        Self {
            dark,
            card_bg: theme.bg,
            panel_bg: theme.code_bg,
            border: theme.border,
            text: theme.text,
            dim: theme.dim,
            accent,
            accent2,
            accent_text: if dark {
                lerp_color(accent, Color32::WHITE, 0.14)
            } else {
                lerp_color(accent, Color32::BLACK, 0.18)
            },
            soft: tint(if dark { 48 } else { 26 }),
            soft_hover: tint(if dark { 68 } else { 44 }),
            selected_bg: tint(if dark { 42 } else { 22 }),
            shadow: Color32::from_black_alpha(if dark { 120 } else { 28 }),
        }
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
        egui::Rect::from_min_max(egui::pos2(cx - hw, top), egui::pos2(cx + hw, notch)),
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

/// 淡主题色圆角图标盒 + 强调色书签图标。
fn bookmark_icon_box(
    ui: &mut egui::Ui,
    size: f32,
    soft: Color32,
    glyph: Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same((size * 0.26) as u8), soft);
    paint_bookmark_glyph(ui.painter(), rect.center(), size * 0.5, glyph);
    resp
}

/// 圆角胶囊计数徽标。
fn count_pill(ui: &mut egui::Ui, n: usize, soft: Color32, text_color: Color32) {
    let text = n.to_string();
    let font = egui::FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(text, font, text_color);
    let w = (galley.size().x + 16.0).max(26.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 20.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(10), soft);
    ui.painter().galley(
        egui::pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        text_color,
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
        self.bookmark_ctx_menu = None;
    }

    /// 打开文章后编辑区右上角的「我的书签」浮卡，4.5s 后淡出自动消失。
    pub(super) fn bookmark_tip_overlay(&mut self, ctx: &egui::Context, edit_rect: egui::Rect) {
        if edit_rect.width() <= 0.0 || edit_rect.height() <= 0.0 {
            return;
        }
        if self.bookmark_tip_pending {
            self.bookmark_tip_pending = false;
            // 只在弹出这一帧扫描一次书签；之后动画期间直接读缓存，避免每帧扫全文。
            let all = anchor::bookmarks(&self.doc.blocks);
            if all.is_empty() {
                self.bookmark_tip_count = 0;
                self.bookmark_tip_items.clear();
                self.bookmark_tip_until = None;
                return;
            }
            let now = ctx.input(|i| i.time);
            self.bookmark_tip_until = Some(now + 4.5);
            self.bookmark_tip_count = all.len();
            self.bookmark_tip_items = all.into_iter().take(3).collect();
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
        let pal = BmPalette::from_theme(&theme);
        let bookmarks = self.bookmark_tip_items.clone();
        let count = self.bookmark_tip_count;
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
                    .fill(pal.card_bg)
                    .stroke(egui::Stroke::new(1.0, pal.border))
                    .corner_radius(egui::CornerRadius::same(14))
                    .inner_margin(egui::Margin::same(14))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 8],
                        blur: 24,
                        spread: 0,
                        color: pal.shadow,
                    })
                    .show(ui, |ui| {
                        ui.set_width(width - 28.0);
                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                        ui.horizontal(|ui| {
                            bookmark_icon_box(ui, 30.0, pal.soft, pal.accent_text);
                            ui.add_space(10.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new("我的书签")
                                        .size(14.5)
                                        .strong()
                                        .color(pal.text),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "共 {} 个 · 点击卡片管理书签",
                                        count
                                    ))
                                    .size(11.0)
                                    .color(pal.dim),
                                );
                            });
                        });
                        ui.add_space(10.0);
                        if bookmarks.is_empty() {
                            ui.label(
                                egui::RichText::new("还没有书签，在正文中放好光标，点「书签」添加")
                                    .size(12.0)
                                    .color(pal.dim),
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
                                            .color(pal.accent_text),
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
                                            .color(pal.text),
                                        );
                                        ui.label(
                                            egui::RichText::new(truncate_chars(&bm.snippet, 26))
                                                .size(11.5)
                                                .color(pal.dim),
                                        );
                                    });
                                });
                            }
                            if count > 3 {
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new(format!("还有 {} 个书签…", count - 3))
                                        .size(11.0)
                                        .color(pal.dim),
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
        let pal = BmPalette::from_theme(&theme);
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
                    .fill(pal.card_bg)
                    .stroke(egui::Stroke::new(1.0, pal.border))
                    .corner_radius(egui::CornerRadius::same(16))
                    .inner_margin(egui::Margin::same(0))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 14],
                        blur: 44,
                        spread: 0,
                        color: Color32::from_black_alpha(if pal.dark { 120 } else { 38 }),
                    }),
            )
            .show(ctx, |ui| {
                ui.set_width(480.0);
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                ui.style_mut().interaction.selectable_labels = false;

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
                            bookmark_icon_box(ui, 36.0, pal.soft, pal.accent_text);
                            ui.add_space(12.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new("我的书签")
                                        .size(18.0)
                                        .strong()
                                        .color(pal.text),
                                );
                                ui.add_space(3.0);
                                ui.label(
                                    egui::RichText::new("管理当前文档中的书签位置")
                                        .size(11.5)
                                        .color(pal.dim),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let (c_rect, c_resp) = ui.allocate_exact_size(
                                        egui::vec2(28.0, 28.0),
                                        egui::Sense::click(),
                                    );
                                    if c_resp.hovered() {
                                        ui.painter().rect_filled(
                                            c_rect,
                                            egui::CornerRadius::same(8),
                                            pal.soft,
                                        );
                                    }
                                    ui.painter().text(
                                        c_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "×",
                                        egui::FontId::proportional(19.0),
                                        if c_resp.hovered() {
                                            pal.accent_text
                                        } else {
                                            pal.dim
                                        },
                                    );
                                    if c_resp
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
                hline(ui, pal.border, 0.0);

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
                            .fill(pal.panel_bg)
                            .stroke(egui::Stroke::new(1.0, pal.border))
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
                                                .color(pal.dim),
                                        );
                                        ui.add_space(3.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "第 {} 行 · 列 {}",
                                                cur_line, cur_col
                                            ))
                                            .size(14.0)
                                            .strong()
                                            .color(pal.text),
                                        );
                                        ui.add_space(3.0);
                                        ui.label(
                                            egui::RichText::new(truncate_chars(&cur_snippet, 30))
                                                .size(11.5)
                                                .color(pal.dim),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let (rect, resp) = ui.allocate_exact_size(
                                                egui::vec2(108.0, 36.0),
                                                egui::Sense::click(),
                                            );
                                            let hover_t = ui.ctx().animate_bool_with_time(
                                                resp.id.with("hover"),
                                                resp.hovered(),
                                                0.14,
                                            );
                                            let draw_rect =
                                                rect.translate(egui::vec2(0.0, -1.0 * hover_t));
                                            ui.painter().add(egui::Shape::Rect({
                                                let mut s = egui::epaint::RectShape::filled(
                                                    draw_rect.translate(egui::vec2(0.0, 3.0)),
                                                    egui::CornerRadius::same(10),
                                                    Color32::from_rgba_unmultiplied(
                                                        pal.accent.r(),
                                                        pal.accent.g(),
                                                        pal.accent.b(),
                                                        (45.0 + 35.0 * hover_t) as u8,
                                                    ),
                                                );
                                                s.blur_width = 10.0;
                                                s
                                            }));
                                            let c0 = lerp_color(pal.accent, pal.accent2, 0.35);
                                            let c1 = lerp_color(
                                                pal.accent2,
                                                if pal.dark {
                                                    Color32::WHITE
                                                } else {
                                                    Color32::from_rgb(237, 233, 254)
                                                },
                                                0.22 * hover_t,
                                            );
                                            paint_gradient_rounded(
                                                ui.painter(),
                                                draw_rect,
                                                10,
                                                c0,
                                                c1,
                                            );
                                            ui.painter().text(
                                                draw_rect.center(),
                                                egui::Align2::CENTER_CENTER,
                                                "＋ 添加书签",
                                                egui::FontId::new(
                                                    13.0,
                                                    egui::FontFamily::Name("markd-bold".into()),
                                                ),
                                                Color32::WHITE,
                                            );
                                            if resp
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
                                    .color(pal.text),
                            );
                            ui.add_space(8.0);
                            count_pill(ui, bookmarks.len(), pal.soft, pal.accent_text);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if !bookmarks.is_empty() {
                                        ui.label(
                                            egui::RichText::new("点击条目跳转")
                                                .size(11.0)
                                                .color(pal.dim),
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
                                .fill(pal.selected_bg)
                                .stroke(egui::Stroke::new(
                                    1.0,
                                    Color32::from_rgba_unmultiplied(
                                        pal.accent.r(),
                                        pal.accent.g(),
                                        pal.accent.b(),
                                        if pal.dark { 70 } else { 48 },
                                    ),
                                ))
                                .corner_radius(egui::CornerRadius::same(8))
                                .inner_margin(egui::Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("已选中")
                                                .size(11.0)
                                                .strong()
                                                .color(pal.accent_text),
                                        );
                                        ui.add_space(6.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "第 {} 行 · 列 {}",
                                                sel.line, sel.col
                                            ))
                                            .size(11.5)
                                            .strong()
                                            .color(pal.text),
                                        );
                                        ui.add_space(6.0);
                                        ui.label(
                                            egui::RichText::new(truncate_chars(&sel.snippet, 22))
                                                .size(11.0)
                                                .color(pal.dim),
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
                            let icon_box = egui::Rect::from_center_size(
                                egui::pos2(cx, cy),
                                egui::vec2(48.0, 48.0),
                            );
                            ui.painter().rect_filled(
                                icon_box,
                                egui::CornerRadius::same(12),
                                pal.soft,
                            );
                            paint_bookmark_glyph(
                                ui.painter(),
                                egui::pos2(cx, cy),
                                26.0,
                                pal.accent_text.gamma_multiply(0.75),
                            );
                            ui.painter().text(
                                egui::pos2(cx, rect.top() + 96.0),
                                egui::Align2::CENTER_CENTER,
                                "还没有书签",
                                egui::FontId::proportional(13.5),
                                pal.text,
                            );
                            ui.painter().text(
                                egui::pos2(cx, rect.top() + 120.0),
                                egui::Align2::CENTER_CENTER,
                                "在正文中放好光标，点「添加书签」试试",
                                egui::FontId::proportional(11.5),
                                pal.dim,
                            );
                        } else {
                            egui::ScrollArea::vertical()
                                .max_height(300.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    for (i, bm) in bookmarks.iter().enumerate() {
                                        if i > 0 {
                                            ui.add_space(9.0);
                                        }
                                        let is_active = selected.as_deref() == Some(bm.id.as_str());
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
                                        let fill = if is_active {
                                            lerp_color(pal.card_bg, pal.accent, 0.12)
                                        } else if hover_t > 0.01 {
                                            lerp_color(pal.card_bg, pal.accent, 0.06 * hover_t)
                                        } else {
                                            pal.card_bg
                                        };
                                        let stroke_col = if is_active {
                                            pal.accent
                                        } else if hover_t > 0.01 {
                                            lerp_color(pal.border, pal.accent, 0.55 * hover_t)
                                        } else {
                                            pal.border
                                        };
                                        ui.painter().rect(
                                            rect,
                                            egui::CornerRadius::same(11),
                                            fill,
                                            egui::Stroke::new(1.0, stroke_col),
                                            egui::StrokeKind::Inside,
                                        );
                                        // 选中态左侧 3pt 强调色短条：克制清晰，不抢正文视觉。
                                        if is_active {
                                            let bar = egui::Rect::from_min_max(
                                                egui::pos2(rect.left() + 7.0, rect.top() + 16.0),
                                                egui::pos2(
                                                    rect.left() + 10.0,
                                                    rect.bottom() - 16.0,
                                                ),
                                            );
                                            ui.painter().rect_filled(
                                                bar,
                                                egui::CornerRadius::same(2),
                                                pal.accent,
                                            );
                                        }
                                        // 左侧图标盒
                                        let ico = egui::Rect::from_center_size(
                                            egui::pos2(rect.left() + 29.0, rect.center().y),
                                            egui::vec2(30.0, 30.0),
                                        );
                                        ui.painter().rect_filled(
                                            ico,
                                            egui::CornerRadius::same(8),
                                            if is_active || hover_t > 0.5 {
                                                pal.soft_hover
                                            } else {
                                                pal.soft
                                            },
                                        );
                                        paint_bookmark_glyph(
                                            ui.painter(),
                                            ico.center(),
                                            15.0,
                                            pal.accent_text,
                                        );
                                        // 两行文字：行位置用正文字色，摘要跟随次要色，阅读更清爽。
                                        let text_x = rect.left() + 54.0;
                                        ui.painter().text(
                                            egui::pos2(text_x, rect.top() + 20.0),
                                            egui::Align2::LEFT_CENTER,
                                            format!("第 {} 行 · 列 {}", bm.line, bm.col),
                                            egui::FontId::new(
                                                12.5,
                                                egui::FontFamily::Name("markd-bold".into()),
                                            ),
                                            pal.text,
                                        );
                                        ui.painter().text(
                                            egui::pos2(text_x, rect.top() + 40.0),
                                            egui::Align2::LEFT_CENTER,
                                            truncate_chars(&bm.snippet, 30),
                                            egui::FontId::proportional(11.5),
                                            pal.dim,
                                        );
                                        // 右侧删除 ×
                                        let del_rect = egui::Rect::from_center_size(
                                            egui::pos2(rect.right() - 20.0, rect.center().y),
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
                                        if del.hovered() {
                                            ui.painter().rect_filled(
                                                del_rect,
                                                egui::CornerRadius::same(7),
                                                pal.soft_hover,
                                            );
                                        }
                                        let del_col = if del.hovered() {
                                            pal.accent_text
                                        } else {
                                            pal.dim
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
