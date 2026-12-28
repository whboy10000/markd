//! 底部状态栏的写作统计按钮与上弹小窗。
//!
//! 状态栏常驻一个紧凑的「统计」胶囊按钮；点击后按钮上方浮出一张小卡片，
//! 用三列显示字数 / 字符数 / 行数。弹出时卡片自下而上轻移并淡入。

use super::*;

/// 上弹统计小窗的状态：是否打开，以及上一帧的卡片矩形（用于点击外部关闭）。
#[derive(Default)]
pub(super) struct PopupState {
    pub(super) open: bool,
    rect: Option<egui::Rect>,
}

impl PopupState {
    pub(super) fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.rect = None;
        }
    }

    pub(super) fn close(&mut self) {
        self.open = false;
        self.rect = None;
    }
}

const POPUP_W: f32 = 232.0;
const POPUP_H: f32 = 60.0;
const POPUP_PAD_X: f32 = 10.0;

fn rgba(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// 统计数字加千分位（如 24,274），长文档下更容易扫读。
pub(super) fn fmt_stat_num(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// 状态栏里的「统计」按钮：柱状小图标 + 文案 + 指向弹出方向的 chevron。
pub(super) fn button(
    ui: &mut egui::Ui,
    theme: &Theme,
    pal: &ToolbarPalette,
    open: bool,
) -> egui::Response {
    let dark = theme.kind.is_dark();
    let label = "统计";
    let font = egui::FontId::proportional(12.0);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), pal.tool_label)
        .size()
        .x;
    let h = 24.0;
    let icon_w = 12.0;
    let arrow_w = 7.0;
    let w = 9.0 + icon_w + 5.0 + text_w + 4.0 + arrow_w + 9.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let hovered = resp.hovered();
    let (bg, border, fg) = if open {
        (
            rgba(theme.accent, if dark { 42 } else { 26 }),
            rgba(theme.accent, if dark { 112 } else { 96 }),
            theme.accent,
        )
    } else if hovered {
        (pal.hover_bg, pal.pill_border, pal.ink)
    } else {
        (
            rgba(pal.ink, if dark { 15 } else { 10 }),
            pal.pill_border,
            pal.tool_label,
        )
    };
    let p = ui.painter();
    p.rect_filled(rect, 12.0, bg);
    p.rect_stroke(
        rect,
        egui::CornerRadius::same(12),
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );

    // 12×12 柱状统计图标：三根底对齐、依次增高的圆角柱。
    let icon = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 9.0, rect.center().y - 6.0),
        egui::vec2(icon_w, icon_w),
    );
    let bar_w = 2.6;
    for (i, frac) in [0.42f32, 0.68, 1.0].iter().enumerate() {
        let bh = icon_w * *frac;
        let x = icon.left() + i as f32 * 4.6;
        let bar = egui::Rect::from_min_size(
            egui::pos2(x, icon.bottom() - bh),
            egui::vec2(bar_w, bh),
        );
        p.rect_filled(bar, 1.2, fg);
    }

    p.text(
        egui::pos2(icon.right() + 5.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );

    // 小箭头：收起时朝上（提示向上弹出），展开时翻转朝下。
    let cx = rect.right() - 9.0 - arrow_w * 0.5;
    let cy = rect.center().y;
    let tip_y = if open { cy + 2.2 } else { cy - 2.4 };
    let end_y = if open { cy - 1.2 } else { cy + 1.4 };
    p.line_segment(
        [
            egui::pos2(cx - 3.1, end_y),
            egui::pos2(cx, tip_y),
        ],
        egui::Stroke::new(1.35, fg),
    );
    p.line_segment(
        [
            egui::pos2(cx, tip_y),
            egui::pos2(cx + 3.1, end_y),
        ],
        egui::Stroke::new(1.35, fg),
    );
    resp
}

/// 点击按钮后向上浮出的统计小窗：三列显示字数 / 字符数 / 行数。
pub(super) fn show(
    ctx: &egui::Context,
    state: &mut PopupState,
    anchor: egui::Rect,
    theme: &Theme,
    pal: &ToolbarPalette,
    stats: &crate::document::Stats,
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
        .animate_bool_with_time(egui::Id::unique("markd_status_stats_popup_anim"), true, 0.18)
        .clamp(0.0, 1.0);
    if t < 0.999 {
        ctx.request_repaint();
    }
    let screen = ctx.content_rect();
    let min_x = screen.left() + POPUP_W + 8.0;
    let max_x = (screen.right() - 8.0).max(min_x);
    let x = anchor.right().clamp(min_x, max_x);
    let final_y = anchor.top() - 8.0;
    // 从按钮上缘附近向上轻移 12px 落位。
    let draw_pos = egui::pos2(x, final_y + (1.0 - t) * 12.0);
    let dark = theme.kind.is_dark();
    let opacity = t;
    let mut popup_rect = egui::Rect::NOTHING;

    egui::Area::new(egui::Id::unique("markd_status_stats_popup"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::RIGHT_BOTTOM)
        .fixed_pos(draw_pos)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(POPUP_W, POPUP_H), egui::Sense::hover());
            popup_rect = rect;
            let mut p = ui.painter().clone();
            p.set_opacity(opacity);

            let bg = pal.card;
            let border = pal.card_border;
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
            p.add(shadow.as_shape(rect, egui::CornerRadius::same(12)));
            p.rect_filled(rect, 12.0, bg);
            p.rect_stroke(
                rect,
                egui::CornerRadius::same(12),
                egui::Stroke::new(1.0, border),
                egui::StrokeKind::Inside,
            );

            let items = [
                ("字数", fmt_stat_num(stats.words)),
                ("字符数", fmt_stat_num(stats.chars)),
                ("行数", fmt_stat_num(stats.lines)),
            ];
            let x0 = rect.left() + POPUP_PAD_X;
            let col_w = (rect.width() - POPUP_PAD_X * 2.0) / 3.0;
            let value_font = egui::FontId::new(
                14.0,
                egui::FontFamily::Name("markd-bold".into()),
            );
            let label_font = egui::FontId::proportional(11.0);
            for (i, (label, value)) in items.iter().enumerate() {
                let cx = x0 + col_w * (i as f32 + 0.5);
                p.text(
                    egui::pos2(cx, rect.top() + 21.0),
                    egui::Align2::CENTER_CENTER,
                    value,
                    value_font.clone(),
                    pal.ink,
                );
                p.text(
                    egui::pos2(cx, rect.top() + 42.0),
                    egui::Align2::CENTER_CENTER,
                    *label,
                    label_font.clone(),
                    pal.ink_soft,
                );
                if i > 0 {
                    let sep_x = x0 + col_w * i as f32;
                    p.line_segment(
                        [
                            egui::pos2(sep_x, rect.top() + 14.0),
                            egui::pos2(sep_x, rect.bottom() - 14.0),
                        ],
                        egui::Stroke::new(1.0, pal.pill_border),
                    );
                }
            }
        });
    state.rect = Some(popup_rect);
}
