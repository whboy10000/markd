//! 「视图 → 滚动同步」悬浮选择面板。
//!
//! 分屏预览时，左右两侧可以「保持同步」一起滚动，也可以「保持不同步」
//! 各自独立滚动。面板只负责展示两个选项并把用户的选择交给上层，
//! 状态落在 `Config.scroll_sync`（默认保持同步）。

use super::*;
use crate::theme::Theme;
use egui::{Align2, Color32, CornerRadius, Margin, Pos2, Rect, Stroke, Vec2};

const POPUP_W: f32 = 286.0;
const POPUP_PAD: f32 = 14.0;
const CONTENT_W: f32 = POPUP_W - POPUP_PAD * 2.0;

pub(super) struct Outcome {
    pub close: bool,
    /// 用户点了哪个选项：true = 保持同步，false = 保持不同步。
    pub selected: Option<bool>,
}

fn option_button(ui: &mut egui::Ui, theme: &Theme, label: &str, active: bool) -> egui::Response {
    let (fill, stroke, text_color) = if active {
        (theme.accent, theme.accent, Color32::WHITE)
    } else {
        (theme.bg, theme.border, theme.text)
    };
    let btn = egui::Button::new(RichText::new(label).size(13.0).color(text_color).strong())
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(CornerRadius::same(9))
        .min_size(Vec2::new(CONTENT_W, 38.0));
    ui.add(btn)
}

/// 画一个小型分屏示意：左右两栏 + 中间的联动箭头（同步）或断开的分隔线（不同步）。
fn preview_split(ui: &mut egui::Ui, theme: &Theme, synced: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(CONTENT_W, 46.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 8.0, theme.bg);
    p.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, theme.border),
        egui::StrokeKind::Inside,
    );
    let gap = 14.0;
    let page_w = (rect.width() - 24.0 - gap) * 0.5;
    let left = Rect::from_min_size(
        egui::pos2(rect.left() + 12.0, rect.top() + 9.0),
        Vec2::new(page_w, rect.height() - 22.0),
    );
    let right = Rect::from_min_size(egui::pos2(left.right() + gap, left.top()), left.size());
    for page in [left, right] {
        p.rect_filled(page, 4.0, theme.panel);
        p.rect_stroke(
            page,
            4.0,
            Stroke::new(1.0, theme.accent.gamma_multiply(0.7)),
            egui::StrokeKind::Inside,
        );
        for row in 0..3 {
            let y = page.top() + 6.0 + row as f32 * 6.0;
            let w = page.width() * (0.72 - row as f32 * 0.12);
            p.line_segment(
                [
                    egui::pos2(page.left() + 5.0, y),
                    egui::pos2(page.left() + 5.0 + w, y),
                ],
                Stroke::new(1.2, theme.dim.gamma_multiply(0.65)),
            );
        }
    }
    let mid = rect.center();
    if synced {
        let c = theme.accent;
        let stroke = Stroke::new(1.5, c);
        let x0 = left.right() + 1.5;
        let x1 = right.left() - 1.5;
        p.line_segment([egui::pos2(x0, mid.y), egui::pos2(x1, mid.y)], stroke);
        p.line_segment(
            [egui::pos2(x0 + 3.0, mid.y - 3.0), egui::pos2(x0, mid.y)],
            stroke,
        );
        p.line_segment(
            [egui::pos2(x0 + 3.0, mid.y + 3.0), egui::pos2(x0, mid.y)],
            stroke,
        );
        p.line_segment(
            [egui::pos2(x1 - 3.0, mid.y - 3.0), egui::pos2(x1, mid.y)],
            stroke,
        );
        p.line_segment(
            [egui::pos2(x1 - 3.0, mid.y + 3.0), egui::pos2(x1, mid.y)],
            stroke,
        );
    } else {
        let c = theme.dim;
        p.line_segment(
            [
                egui::pos2(mid.x, mid.y - 8.0),
                egui::pos2(mid.x, mid.y - 2.0),
            ],
            Stroke::new(1.4, c),
        );
        p.line_segment(
            [
                egui::pos2(mid.x, mid.y + 2.0),
                egui::pos2(mid.x, mid.y + 8.0),
            ],
            Stroke::new(1.4, c),
        );
    }
}

pub(super) fn show(
    ctx: &egui::Context,
    theme: &Theme,
    current: bool,
    anchor: Pos2,
    just_opened: bool,
) -> Outcome {
    let screen = ctx.content_rect();
    let half = POPUP_W * 0.5;
    let min_x = screen.left() + half + 8.0;
    let max_x = (screen.right() - half - 8.0).max(min_x);
    let x = anchor.x.clamp(min_x, max_x);
    let pos = egui::pos2(x, anchor.y + 7.0);

    let mut close = false;
    let mut selected = None;

    let area = egui::Area::new(egui::Id::unique("markd_scroll_sync_popup"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_TOP)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            let frame = egui::Frame::new()
                .fill(theme.panel)
                .stroke(Stroke::new(1.0, theme.border))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(POPUP_PAD as i8))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_black_alpha(if theme.kind.is_dark() { 90 } else { 34 }),
                });
            frame.show(ui, |ui| {
                ui.set_width(CONTENT_W);
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

                // 头部：紫色渐变图标 + 标题/副标题 + 关闭。
                ui.horizontal(|ui| {
                    let (badge, _) =
                        ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::hover());
                    let accent2 = super::paint::lerp_color(theme.accent, theme.link, 0.55);
                    super::paint::paint_gradient_rounded(
                        ui.painter(),
                        badge,
                        8,
                        theme.accent,
                        accent2,
                    );
                    super::paint::toolbar_icon(
                        ui.painter(),
                        badge.shrink(4.5),
                        Color32::WHITE,
                        "scroll_sync",
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            RichText::new("滚动同步")
                                .size(14.5)
                                .strong()
                                .color(theme.text),
                        );
                        ui.label(
                            RichText::new("分屏预览时左右两侧的滚动位置")
                                .size(10.5)
                                .color(theme.dim),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let close_btn =
                            egui::Button::new(RichText::new("×").size(16.0).color(theme.dim))
                                .frame(false)
                                .min_size(Vec2::splat(24.0));
                        if ui.add(close_btn).on_hover_text("关闭").clicked() {
                            close = true;
                        }
                    });
                });

                ui.add_space(2.0);
                preview_split(ui, theme, current);
                ui.add_space(2.0);

                if option_button(ui, theme, "保持同步", current).clicked() {
                    selected = Some(true);
                }
                ui.label(
                    RichText::new("左右两侧一起滚动，始终保持同一阅读位置")
                        .size(10.5)
                        .color(theme.dim),
                );

                if option_button(ui, theme, "保持不同步", !current).clicked() {
                    selected = Some(false);
                }
                ui.label(
                    RichText::new("左右两侧各自独立滚动，互不影响")
                        .size(10.5)
                        .color(theme.dim),
                );

                ui.add_space(1.0);
                ui.label(
                    RichText::new(format!(
                        "当前：{}",
                        if current {
                            "保持同步"
                        } else {
                            "保持不同步"
                        }
                    ))
                    .size(10.5)
                    .color(theme.accent),
                );
            });
        });

    if !just_opened && selected.is_none() {
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let clicked_outside = ctx.input(|i| {
            i.pointer.any_click()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !area.response.rect.contains(p))
        });
        if esc || clicked_outside {
            close = true;
        }
    }
    if selected.is_some() {
        close = true;
    }

    Outcome { close, selected }
}
