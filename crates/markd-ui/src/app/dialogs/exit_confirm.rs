//! 关闭窗口前的「有未保存的修改」确认弹窗。
//!
//! 对齐应用现有弹窗视觉（插入表格 / 插入图片）：20px 圆角卡片 + 柔光阴影、
//! 紫色渐变主按钮、分段次要按钮，点击遮罩 / 右上 × / Esc 取消。

use super::super::paint::{
    paint_crisp_rounded_fill, paint_crisp_rounded_stroke, paint_gradient_rounded,
};
use super::image_insert::{ImPalette, paint_close_button, paint_soft_shadow};
use egui::Color32;

const CARD_W: f32 = 440.0;
const PAD_X: f32 = 24.0;
const CONTENT_W: f32 = CARD_W - PAD_X * 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExitConfirmChoice {
    None,
    Save,
    Discard,
    Cancel,
}

fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("markd-bold".into()))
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

/// 弹窗底部的三个按钮：取消 / 不保存 / 保存并退出。
/// 返回点击结果，由调用方决定动作。
fn footer_buttons(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    pal: &ImPalette,
    primary_label: &str,
) -> ExitConfirmChoice {
    let (foot_rect, _) =
        ui.allocate_exact_size(egui::Vec2::new(CONTENT_W, 36.0), egui::Sense::hover());
    let font = egui::FontId::proportional(12.5);
    let p = ui.painter();
    let text_w = |s: &str| -> f32 {
        p.layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    let cancel_w = (text_w("取消") + 34.0).max(68.0);
    let discard_w = (text_w("不保存") + 34.0).max(78.0);
    let save_w = (text_w(primary_label) + 34.0).max(84.0);
    let save_rect = egui::Rect::from_min_size(
        egui::Pos2::new(foot_rect.right() - save_w, foot_rect.top()),
        egui::Vec2::new(save_w, 36.0),
    );
    let discard_rect = egui::Rect::from_min_size(
        egui::Pos2::new(save_rect.left() - 10.0 - discard_w, foot_rect.top()),
        egui::Vec2::new(discard_w, 36.0),
    );
    let cancel_rect = egui::Rect::from_min_size(
        egui::Pos2::new(discard_rect.left() - 10.0 - cancel_w, foot_rect.top()),
        egui::Vec2::new(cancel_w, 36.0),
    );

    let save_resp = ui.interact(
        save_rect,
        egui::Id::unique("exit_confirm_save_btn"),
        egui::Sense::click(),
    );
    let discard_resp = ui.interact(
        discard_rect,
        egui::Id::unique("exit_confirm_discard_btn"),
        egui::Sense::click(),
    );
    let cancel_resp = ui.interact(
        cancel_rect,
        egui::Id::unique("exit_confirm_cancel_btn"),
        egui::Sense::click(),
    );
    if save_resp.hovered() || discard_resp.hovered() || cancel_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let p = ui.painter();
    // 取消：普通次要按钮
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

    // 不保存：中性按钮，悬停时用警示色提示这是放弃修改
    let dr = if discard_resp.hovered() {
        discard_rect.translate(egui::vec2(0.0, -1.0))
    } else {
        discard_rect
    };
    let discard_hover = pal.err;
    if discard_resp.hovered() {
        paint_soft_shadow(p, dr, 11, pal.rgba(pal.err, 40), 3.0, 12.0);
    }
    paint_crisp_rounded_fill(p, dr, 11, pal.hover_bg);
    paint_crisp_rounded_stroke(
        p,
        dr,
        11,
        1.0,
        if discard_resp.hovered() {
            discard_hover
        } else {
            pal.card_border
        },
    );
    paint_text_center(
        p,
        dr,
        "不保存",
        font.clone(),
        if discard_resp.hovered() {
            discard_hover
        } else {
            pal.ink_soft
        },
    );

    // 保存并退出：主题渐变主按钮
    let sr = if save_resp.hovered() {
        save_rect.translate(egui::vec2(0.0, -1.0))
    } else {
        save_rect
    };
    paint_soft_shadow(
        p,
        sr,
        11,
        pal.rgba(pal.primary, if save_resp.hovered() { 150 } else { 100 }),
        8.0,
        18.0,
    );
    paint_gradient_rounded(p, sr, 11, pal.primary, pal.primary2);
    paint_text_center(p, sr, primary_label, font, Color32::WHITE);

    if save_resp.clicked() {
        ExitConfirmChoice::Save
    } else if discard_resp.clicked() {
        ExitConfirmChoice::Discard
    } else if cancel_resp.clicked() {
        ExitConfirmChoice::Cancel
    } else {
        ExitConfirmChoice::None
    }
}

struct ConfirmCopy<'a> {
    title: &'a str,
    subtitle: &'a str,
    primary: &'a str,
}

fn show_confirm(
    ctx: &egui::Context,
    theme: &crate::theme::Theme,
    names: &[String],
    copy: ConfirmCopy<'_>,
) -> ExitConfirmChoice {
    let dark = theme.kind == crate::theme::ThemeKind::Dark;
    let pal = ImPalette::new(dark);
    let screen = ctx.content_rect();
    let mut choice = ExitConfirmChoice::None;

    // 半透明遮罩：点击空白取消。
    let mask_resp = egui::Area::new(egui::Id::unique("exit_confirm_mask"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(r, 0.0, pal.mask);
            resp.clicked()
        });
    if mask_resp.inner {
        choice = ExitConfirmChoice::Cancel;
    }

    let mut save = false;
    let mut discard = false;
    let mut cancel = false;

    egui::Area::new(egui::Id::unique("exit_confirm_card"))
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

                // ---- 头部：警告图标 + 标题 + 说明 ----
                let (head_rect, _) =
                    ui.allocate_exact_size(egui::Vec2::new(CONTENT_W, 48.0), egui::Sense::hover());
                let icon_c = egui::Pos2::new(head_rect.left() + 22.0, head_rect.top() + 24.0);
                let p = ui.painter();
                p.circle_filled(icon_c, 22.0, pal.rgba(pal.primary, 26));
                p.circle_filled(icon_c, 16.0, pal.rgba(pal.primary, 44));
                let bang = p.layout_no_wrap("!".to_owned(), bold(19.0), pal.primary);
                p.galley(
                    egui::Pos2::new(
                        icon_c.x - bang.size().x * 0.5,
                        icon_c.y - bang.size().y * 0.5,
                    ),
                    bang,
                    pal.primary,
                );
                let text_x = head_rect.left() + 58.0;
                let title_pos = egui::Pos2::new(text_x, head_rect.top() + 4.0);
                p.galley(
                    title_pos,
                    p.layout_no_wrap(copy.title.to_owned(), bold(16.0), pal.ink),
                    pal.ink,
                );
                let sub_pos = egui::Pos2::new(text_x, head_rect.top() + 27.0);
                let sub = p.layout_no_wrap(
                    copy.subtitle.to_owned(),
                    egui::FontId::proportional(12.0),
                    pal.muted,
                );
                p.galley(sub_pos, sub, pal.muted);
                ui.add_space(14.0);

                // ---- 未保存文件列表 ----
                const MAX_SHOW: usize = 4;
                for (i, name) in names.iter().take(MAX_SHOW).enumerate() {
                    if i > 0 {
                        ui.add_space(6.0);
                    }
                    let (row_rect, _) = ui.allocate_exact_size(
                        egui::Vec2::new(CONTENT_W, 36.0),
                        egui::Sense::hover(),
                    );
                    let p = ui.painter();
                    paint_crisp_rounded_fill(p, row_rect, 11, pal.pill);
                    paint_crisp_rounded_stroke(p, row_rect, 11, 1.0, pal.pill_line);
                    let dot = egui::Pos2::new(row_rect.left() + 16.0, row_rect.center().y);
                    p.circle_filled(dot, 4.5, pal.rgba(pal.primary, 40));
                    p.circle_filled(dot, 2.5, pal.primary);
                    let g =
                        p.layout_no_wrap(name.clone(), egui::FontId::proportional(12.5), pal.ink);
                    p.galley(
                        egui::Pos2::new(
                            row_rect.left() + 28.0,
                            row_rect.center().y - g.size().y * 0.5,
                        ),
                        g,
                        pal.ink,
                    );
                }
                if names.len() > MAX_SHOW {
                    ui.add_space(6.0);
                    let more = names.len() - MAX_SHOW;
                    let (mr, _) = ui.allocate_exact_size(
                        egui::Vec2::new(CONTENT_W, 20.0),
                        egui::Sense::hover(),
                    );
                    let p = ui.painter();
                    let g = p.layout_no_wrap(
                        format!("以及另外 {more} 个文件"),
                        egui::FontId::proportional(11.5),
                        pal.muted,
                    );
                    p.galley(
                        egui::Pos2::new(mr.left() + 4.0, mr.center().y - g.size().y * 0.5),
                        g,
                        pal.muted,
                    );
                }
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
                match footer_buttons(ui, ctx, &pal, copy.primary) {
                    ExitConfirmChoice::Save => save = true,
                    ExitConfirmChoice::Discard => discard = true,
                    ExitConfirmChoice::Cancel => cancel = true,
                    ExitConfirmChoice::None => {}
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
                egui::Id::unique("exit_confirm_close_btn"),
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

    // Esc 取消 / Enter 保存并退出。
    let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if esc {
        cancel = true;
    }
    let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    if enter && !save && !discard && !cancel {
        save = true;
    }

    if save {
        ExitConfirmChoice::Save
    } else if discard {
        ExitConfirmChoice::Discard
    } else if cancel || choice == ExitConfirmChoice::Cancel {
        ExitConfirmChoice::Cancel
    } else {
        ExitConfirmChoice::None
    }
}

pub(crate) fn show_exit_confirm(
    ctx: &egui::Context,
    theme: &crate::theme::Theme,
    names: &[String],
) -> ExitConfirmChoice {
    show_confirm(
        ctx,
        theme,
        names,
        ConfirmCopy {
            title: "有未保存的修改",
            subtitle: "关闭前请选择如何处理这些文件。",
            primary: "保存并退出",
        },
    )
}

/// 启动时的「检测到异常退出留下的恢复点」提示：
/// Save=恢复全部，Discard=忽略并清除草稿，Cancel=暂不处理。
pub(crate) fn show_recovery_prompt(
    ctx: &egui::Context,
    theme: &crate::theme::Theme,
    names: &[String],
) -> ExitConfirmChoice {
    show_confirm(
        ctx,
        theme,
        names,
        ConfirmCopy {
            title: "检测到异常退出留下的恢复点",
            subtitle: "以下文档有未保存的内容，恢复只写入编辑器，不会直接覆盖磁盘。",
            primary: "恢复全部",
        },
    )
}

/// 关闭单个标签页时的「是否保存」确认弹窗。
pub(crate) fn show_close_tab_confirm(
    ctx: &egui::Context,
    theme: &crate::theme::Theme,
    name: &str,
) -> ExitConfirmChoice {
    let names = [name.to_string()];
    show_confirm(
        ctx,
        theme,
        &names,
        ConfirmCopy {
            title: "是否保存修改？",
            subtitle: "这篇文档有未保存的修改，关闭前是否保存？",
            primary: "保存",
        },
    )
}
