//! 底部状态栏的消息通知按钮与上弹小窗。
//!
//! 状态栏最右侧原先的文件编码文字换成编译期嵌入的铃铛图标；点击后从按钮上方
//! 浮出最近消息卡片，展示应用内最近产生的通知（操作提示、后续的版本更新等），
//! 有未读消息时铃铛右上角显示小红点。

use super::*;

/// 通知按钮的固定交互 Id，供测试按位置点击，也避免自动 Id 随状态栏布局变化。
pub(super) const BUTTON_ID: &str = "markd_status_notify_button";

/// 最多保留多少条最近消息，超出后丢弃最旧的。
const MAX_MESSAGES: usize = 30;
const POPUP_W: f32 = 320.0;

#[derive(Clone)]
struct Notice {
    text: String,
    time: String,
}

/// 最近消息与上弹小窗状态；挂在 `MarkdApp` 上随应用生命周期存在。
#[derive(Default)]
pub(super) struct State {
    pub(super) open: bool,
    unread: usize,
    items: Vec<Notice>,
    /// 上一帧小窗卡片矩形，用于判断点击是否落在卡片外。
    rect: Option<egui::Rect>,
}

impl State {
    /// 记录一条新消息并显示未读红点；空白消息直接忽略。
    pub(super) fn push(&mut self, text: impl Into<String>) {
        let text = text.into().trim().to_string();
        if text.is_empty() {
            return;
        }
        let time = chrono::Local::now().format("%H:%M").to_string();
        if let Some(first) = self.items.first_mut()
            && first.text == text
        {
            first.time = time;
        } else {
            self.items.insert(0, Notice { text, time });
            if self.items.len() > MAX_MESSAGES {
                self.items.truncate(MAX_MESSAGES);
            }
        }
        self.unread = self.unread.saturating_add(1);
    }

    pub(super) fn unread(&self) -> usize {
        self.unread
    }

    pub(super) fn toggle(&mut self) {
        self.open = !self.open;
        self.rect = None;
        if self.open {
            // 打开即视为已读。
            self.unread = 0;
        }
    }

    pub(super) fn close(&mut self) {
        self.open = false;
        self.rect = None;
    }

    pub(super) fn clear(&mut self) {
        self.items.clear();
        self.unread = 0;
        self.rect = None;
    }
}

fn rgba(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// 状态栏最右侧的铃铛按钮：无边框幽灵风格，悬停/展开时铺柔和圆角底，
/// 有未读消息时右上角点一个小红点。
pub(super) fn button(
    ui: &mut egui::Ui,
    theme: &Theme,
    pal: &ToolbarPalette,
    icons: &mut crate::icons::IconCache,
    unread: usize,
    open: bool,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 24.0), egui::Sense::hover());
    let resp = ui.interact(
        rect,
        egui::Id::unique(BUTTON_ID),
        egui::Sense::click(),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let dark = theme.kind.is_dark();
    let (bg, fg) = if open {
        (rgba(theme.accent, if dark { 42 } else { 26 }), theme.accent)
    } else if resp.hovered() {
        (pal.hover_bg, pal.ink)
    } else {
        (Color32::TRANSPARENT, pal.tool_label)
    };
    if bg.a() > 0 {
        ui.painter().rect_filled(rect, 8.0, bg);
    }
    icons.paint_ui(
        ui,
        egui::Rect::from_center_size(rect.center(), egui::vec2(16.0, 16.0)),
        "arch:notification-line",
        17.0,
        fg,
    );
    if unread > 0 {
        ui.painter().circle_filled(
            egui::pos2(rect.right() - 4.5, rect.top() + 4.5),
            3.2,
            Color32::from_rgb(244, 63, 94),
        );
    }
    resp.on_hover_text("消息通知")
}

/// 点击铃铛后向上浮出的最近消息卡片。
pub(super) fn show(
    ctx: &egui::Context,
    state: &mut State,
    anchor: egui::Rect,
    theme: &Theme,
    pal: &ToolbarPalette,
) {
    if !state.open {
        return;
    }
    let pointer_clicked_outside = ctx.input(|i| {
        i.pointer.any_click()
            && i.pointer.interact_pos().is_some_and(|pos| {
                !anchor.contains(pos) && !state.rect.is_some_and(|r| r.contains(pos))
            })
    });
    if pointer_clicked_outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.close();
        return;
    }

    let t = ctx
        .animate_bool_with_time(
            egui::Id::unique("markd_status_notify_popup_anim"),
            true,
            0.18,
        )
        .clamp(0.0, 1.0);
    if t < 0.999 {
        ctx.request_repaint();
    }
    let screen = ctx.content_rect();
    let min_x = screen.left() + POPUP_W + 8.0;
    let max_x = (screen.right() - 8.0).max(min_x);
    let x = anchor.right().clamp(min_x, max_x);
    let final_y = anchor.top() - 8.0;
    let draw_pos = egui::pos2(x, final_y + (1.0 - t) * 12.0);
    let dark = theme.kind.is_dark();
    let opacity = t;
    let items = state.items.clone();
    let mut popup_rect = egui::Rect::NOTHING;
    let mut clear_clicked = false;

    egui::Area::new(egui::Id::unique("markd_status_notify_popup"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::RIGHT_BOTTOM)
        .fixed_pos(draw_pos)
        .interactable(true)
        .show(ctx, |ui| {
            ui.set_opacity(opacity);
            let shadow = egui::epaint::Shadow {
                offset: [0, 8],
                blur: 22,
                spread: 0,
                color: if dark {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 120)
                } else {
                    Color32::from_rgba_unmultiplied(25, 35, 80, 38)
                },
            };
            let frame_resp = egui::Frame::new()
                .fill(pal.card)
                .stroke(egui::Stroke::new(1.0, pal.card_border))
                .corner_radius(egui::CornerRadius::same(12))
                .shadow(shadow)
                .inner_margin(egui::Margin {
                    left: 14,
                    right: 14,
                    top: 12,
                    bottom: 12,
                })
                .show(ui, |ui| {
                    ui.set_width(POPUP_W - 28.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("消息").size(14.0).strong().color(pal.ink));
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("{} 条", items.len()))
                                .size(11.0)
                                .color(pal.ink_soft),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if !items.is_empty() {
                                let clear = ui.add(
                                    egui::Button::new(
                                        RichText::new("清空").size(11.0).color(pal.ink_soft),
                                    )
                                    .frame(false),
                                );
                                if clear.clicked() {
                                    clear_clicked = true;
                                }
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);
                    if items.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(24.0);
                            ui.label(RichText::new("暂无消息").size(12.0).color(pal.ink_soft));
                            ui.add_space(24.0);
                        });
                    } else {
                        let max_h = (screen.height() * 0.42).clamp(120.0, 300.0);
                        egui::ScrollArea::vertical()
                            .id_salt("markd_status_notify_scroll")
                            .max_height(max_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                                for (i, notice) in items.iter().enumerate() {
                                    ui.add_space(7.0);
                                    ui.horizontal_top(|ui| {
                                        let (dot, _) = ui.allocate_exact_size(
                                            egui::vec2(8.0, 18.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().circle_filled(
                                            egui::pos2(dot.left() + 4.0, dot.center().y),
                                            2.4,
                                            theme.accent,
                                        );
                                        ui.add_space(4.0);
                                        ui.vertical(|ui| {
                                            ui.set_width(
                                                ui.available_width().max(40.0),
                                            );
                                            ui.label(
                                                RichText::new(&notice.text)
                                                    .size(12.0)
                                                    .color(pal.ink),
                                            );
                                            ui.add_space(2.0);
                                            ui.label(
                                                RichText::new(&notice.time)
                                                    .size(10.5)
                                                    .color(pal.ink_soft),
                                            );
                                        });
                                    });
                                    ui.add_space(7.0);
                                    if i + 1 < items.len() {
                                        ui.separator();
                                    }
                                }
                            });
                    }
                });
            popup_rect = frame_resp.response.rect;
        });

    if clear_clicked {
        state.clear();
        return;
    }
    state.rect = Some(popup_rect);
}