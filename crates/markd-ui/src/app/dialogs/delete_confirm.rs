//! 破坏性操作（删除代码块 / 代码组 / 表格）的主题化确认弹窗。
//!
//! 与插入表格、退出确认等弹窗保持同一套视觉：圆角卡片 + 柔光阴影 +
//! 主题遮罩；左侧柔和警示图标，右侧「取消 / 确定删除」，支持 Esc 取消、
//! Enter 确认、点遮罩或右上 × 关闭。

use super::super::paint::{
    paint_crisp_rounded_fill, paint_crisp_rounded_stroke, paint_gradient_rounded,
};
use super::image_insert::{ImPalette, paint_close_button, paint_soft_shadow};
use egui::Color32;

const CARD_W: f32 = 440.0;
const PAD_X: f32 = 24.0;
const CONTENT_W: f32 = CARD_W - PAD_X * 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeleteConfirmChoice {
    None,
    Confirm,
    Cancel,
}

fn bold(size: f32, family: &str) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(family.into()))
}

fn paint_text_center(
    painter: &egui::Painter,
    rect: egui::Rect,
    text: &str,
    font: egui::FontId,
    color: Color32,
) {
    let g = painter.layout_no_wrap(text.to_owned(), font, color);
    painter.galley(
        egui::Pos2::new(
            rect.center().x - g.size().x * 0.5,
            rect.center().y - g.size().y * 0.5,
        ),
        g,
        color,
    );
}

/// 24 网格线稿垃圾桶：比默认感叹号更贴合「删除」含义。
fn paint_trash_icon(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let s = rect.width().min(rect.height()) / 24.0;
    let c = rect.center();
    let p = |x: f32, y: f32| egui::pos2(c.x + (x - 12.0) * s, c.y + (y - 12.0) * s);
    let stroke = egui::Stroke::new((1.9 * s).max(1.0), color);
    painter.line_segment([p(5.0, 7.0), p(19.0, 7.0)], stroke);
    painter.add(egui::Shape::line(
        vec![p(9.0, 7.0), p(9.8, 4.6), p(14.2, 4.6), p(15.0, 7.0)],
        stroke,
    ));
    painter.add(egui::Shape::line(
        vec![p(7.2, 7.0), p(8.2, 19.6), p(15.8, 19.6), p(16.8, 7.0)],
        stroke,
    ));
    painter.line_segment([p(10.6, 10.2), p(11.0, 16.4)], stroke);
    painter.line_segment([p(13.4, 10.2), p(13.0, 16.4)], stroke);
}

fn footer_buttons(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    pal: &ImPalette,
    id_salt: &'static str,
    primary_label: &str,
) -> DeleteConfirmChoice {
    let (foot_rect, _) =
        ui.allocate_exact_size(egui::Vec2::new(CONTENT_W, 36.0), egui::Sense::hover());
    let font = egui::FontId::proportional(12.5);
    let p = ui.painter();
    let text_w = |s: &str| -> f32 {
        p.layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    let cancel_w = (text_w("取消") + 36.0).max(78.0);
    let confirm_w = (text_w(primary_label) + 40.0).max(108.0);
    let confirm_rect = egui::Rect::from_min_size(
        egui::Pos2::new(foot_rect.right() - confirm_w, foot_rect.top()),
        egui::Vec2::new(confirm_w, 36.0),
    );
    let cancel_rect = egui::Rect::from_min_size(
        egui::Pos2::new(confirm_rect.left() - 10.0 - cancel_w, foot_rect.top()),
        egui::Vec2::new(cancel_w, 36.0),
    );

    let confirm_resp = ui.interact(
        confirm_rect,
        egui::Id::unique((id_salt, "confirm_btn")),
        egui::Sense::click(),
    );
    let cancel_resp = ui.interact(
        cancel_rect,
        egui::Id::unique((id_salt, "cancel_btn")),
        egui::Sense::click(),
    );
    if confirm_resp.hovered() || cancel_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let p = ui.painter();
    // 取消：中性次要按钮，悬停用主题紫强调描边。
    let cr = if cancel_resp.hovered() {
        cancel_rect.translate(egui::vec2(0.0, -1.0))
    } else {
        cancel_rect
    };
    if cancel_resp.hovered() {
        paint_soft_shadow(p, cr, 11, pal.glow, 3.0, 12.0);
    }
    paint_crisp_rounded_fill(p, cr, 11, pal.hover_bg);
    paint_crisp_rounded_stroke(
        p,
        cr,
        11,
        1.0,
        if cancel_resp.hovered() {
            pal.primary
        } else {
            pal.card_border
        },
    );
    paint_text_center(
        p,
        cr,
        "取消",
        font.clone(),
        if cancel_resp.hovered() {
            pal.primary
        } else {
            pal.ink_soft
        },
    );

    // 确定删除：破坏性主按钮，用警示红渐变并配柔光。
    let rr = if confirm_resp.hovered() {
        confirm_rect.translate(egui::vec2(0.0, -1.0))
    } else {
        confirm_rect
    };
    let danger2 = Color32::from_rgb(251, 113, 133);
    paint_soft_shadow(
        p,
        rr,
        11,
        pal.rgba(pal.err, if confirm_resp.hovered() { 120 } else { 82 }),
        8.0,
        18.0,
    );
    paint_gradient_rounded(p, rr, 11, pal.err, danger2);
    paint_text_center(p, rr, primary_label, font, Color32::WHITE);

    if confirm_resp.clicked() {
        DeleteConfirmChoice::Confirm
    } else if cancel_resp.clicked() {
        DeleteConfirmChoice::Cancel
    } else {
        DeleteConfirmChoice::None
    }
}

/// 弹出主题化删除确认窗。`id_salt` 用于区分不同弹窗的控件 ID，
/// 避免代码块与表格的确认按钮在同一帧互相抢点击。
pub(crate) fn show_delete_confirm(
    ctx: &egui::Context,
    theme: &crate::theme::Theme,
    id_salt: &'static str,
    title: &str,
    message: &str,
    primary_label: &str,
) -> DeleteConfirmChoice {
    let dark = theme.kind == crate::theme::ThemeKind::Dark;
    let pal = ImPalette::new(dark);
    let screen = ctx.content_rect();
    let mut choice = DeleteConfirmChoice::None;

    // 半透明遮罩：点击空白取消。
    let mask_resp = egui::Area::new(egui::Id::unique((id_salt, "mask")))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(r, 0.0, pal.mask);
            resp.clicked()
        });
    if mask_resp.inner {
        choice = DeleteConfirmChoice::Cancel;
    }

    let mut confirm = false;
    let mut cancel = false;

    egui::Area::new(egui::Id::unique((id_salt, "card")))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.center())
        .pivot(egui::Align2::CENTER_CENTER)
        .show(ctx, |ui| {
            let shadow = egui::epaint::Shadow {
                offset: [0, 24],
                blur: 48,
                spread: 0,
                color: if dark {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 160)
                } else {
                    Color32::from_rgba_unmultiplied(30, 40, 100, 78)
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
                    bottom: 20,
                })
                .shadow(shadow);
            let inner = frame.show(ui, |ui| {
                ui.set_width(CONTENT_W);

                // ---- 头部：柔和警示图标 + 标题 + 说明 ----
                let (head_rect, _) =
                    ui.allocate_exact_size(egui::Vec2::new(CONTENT_W, 48.0), egui::Sense::hover());
                let icon_c = egui::Pos2::new(head_rect.left() + 22.0, head_rect.top() + 24.0);
                let p = ui.painter();
                p.circle_filled(icon_c, 22.0, pal.rgba(pal.err, 22));
                p.circle_filled(icon_c, 16.0, pal.rgba(pal.err, 40));
                paint_trash_icon(
                    p,
                    egui::Rect::from_center_size(icon_c, egui::vec2(16.0, 16.0)),
                    pal.err,
                );
                let text_x = head_rect.left() + 58.0;
                p.galley(
                    egui::Pos2::new(text_x, head_rect.top() + 3.0),
                    p.layout_no_wrap(title.to_owned(), bold(16.0, "markd-bold"), pal.ink),
                    pal.ink,
                );
                p.galley(
                    egui::Pos2::new(text_x, head_rect.top() + 28.0),
                    p.layout_no_wrap(
                        message.to_owned(),
                        egui::FontId::proportional(12.5),
                        pal.ink_soft,
                    ),
                    pal.ink_soft,
                );
                ui.add_space(18.0);

                // ---- 分隔线 ----
                let (line_rect, _) =
                    ui.allocate_exact_size(egui::Vec2::new(CONTENT_W, 1.0), egui::Sense::hover());
                ui.painter().line_segment(
                    [
                        egui::Pos2::new(line_rect.left(), line_rect.center().y),
                        egui::Pos2::new(line_rect.right(), line_rect.center().y),
                    ],
                    egui::Stroke::new(1.0, pal.line),
                );
                ui.add_space(14.0);

                // ---- 底部按钮 ----
                match footer_buttons(ui, ctx, &pal, id_salt, primary_label) {
                    DeleteConfirmChoice::Confirm => confirm = true,
                    DeleteConfirmChoice::Cancel => cancel = true,
                    DeleteConfirmChoice::None => {}
                }
            });
            // 右上角 ×：绝对定位在卡片右上角。
            let card = inner.response.rect;
            let x_rect = egui::Rect::from_min_size(
                egui::Pos2::new(card.right() - 14.0 - 30.0, card.top() + 14.0),
                egui::Vec2::splat(30.0),
            );
            let x_resp = ui.interact(
                x_rect,
                egui::Id::unique((id_salt, "close_btn")),
                egui::Sense::click(),
            );
            if x_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            paint_close_button(ui.painter(), x_rect, &pal, x_resp.hovered());
            if x_resp.clicked() {
                cancel = true;
            }
        });

    // Esc 取消 / Enter 确认。
    let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if esc {
        cancel = true;
    }
    let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    if enter && !confirm && !cancel {
        confirm = true;
    }

    if confirm {
        DeleteConfirmChoice::Confirm
    } else if cancel || choice == DeleteConfirmChoice::Cancel {
        DeleteConfirmChoice::Cancel
    } else {
        DeleteConfirmChoice::None
    }
}
