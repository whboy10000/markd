//! 「视图 → 边距」悬浮调节面板。
//!
//! 用来调节正文版心到主编辑区左右边缘的距离：两个滑杆实时生效，
//! 下面配一条迷你版心示意条和三档预设；弹窗本身只改配置，布局在
//! `markd-ui-editor` 的 `show_editor` 里按新边距重排。

use super::*;
use crate::theme::Theme;
use crate::workspace::Config;
use egui::{Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, Stroke, Vec2};

const POPUP_W: f32 = 320.0;
const POPUP_PAD: f32 = 14.0;
const CONTENT_W: f32 = POPUP_W - POPUP_PAD * 2.0;
/// 边距滑杆上限（pt）：约 12.7cm，足够把长行压成书页宽度。
pub(super) const MARGIN_MAX: f32 = 480.0;
/// 三档快捷预设：(名称, 左, 右)。
const PRESETS: [(&str, f32, f32); 3] = [
    ("紧凑", 36.0, 36.0),
    ("标准", 72.0, 72.0),
    ("宽松", 136.0, 136.0),
];

pub(super) struct Outcome {
    pub close: bool,
    pub changed: bool,
}

fn value_badge(ui: &mut egui::Ui, theme: &Theme, value: f32) {
    egui::Frame::new()
        .fill(theme.bg)
        .stroke(Stroke::new(1.0, theme.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!("{} px", value.round() as i32))
                    .size(11.0)
                    .color(theme.accent),
            );
        });
}

fn slider_row(ui: &mut egui::Ui, theme: &Theme, label: &str, value: &mut f32, changed: &mut bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.5).color(theme.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            value_badge(ui, theme, *value);
        });
    });
    let width = (ui.available_width() - 6.0).max(120.0);
    let resp = ui
        .push_id(label, |ui| {
            ui.spacing_mut().slider_width = width;
            ui.add(
                egui::Slider::new(value, 0.0..=MARGIN_MAX)
                    .show_value(false)
                    .step_by(1.0),
            )
        })
        .inner;
    if resp.changed() {
        *value = value.round().clamp(0.0, MARGIN_MAX);
        *changed = true;
    }
    if resp.changed() {
        ui.ctx().request_repaint();
    }
}

/// 迷你示意图：外框是编辑区，左右淡紫块是边距，中间紫框是正文版心。
fn preview_strip(ui: &mut egui::Ui, theme: &Theme, left: f32, right: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(CONTENT_W, 48.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 8.0, theme.bg);
    p.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, theme.border),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(1.0);
    let max_side = inner.width() * 0.40;
    let scale = |m: f32| (m / MARGIN_MAX * max_side).clamp(0.0, max_side);
    let lw = scale(left);
    let rw = scale(right);
    let alpha = if theme.kind.is_dark() { 46 } else { 24 };
    let tint = Color32::from_rgba_unmultiplied(
        theme.accent.r(),
        theme.accent.g(),
        theme.accent.b(),
        alpha,
    );
    if lw > 0.5 {
        p.rect_filled(
            Rect::from_min_size(inner.min, Vec2::new(lw, inner.height())),
            7.0,
            tint,
        );
    }
    if rw > 0.5 {
        p.rect_filled(
            Rect::from_min_max(
                egui::pos2(inner.right() - rw, inner.top()),
                egui::pos2(inner.right(), inner.bottom()),
            ),
            7.0,
            tint,
        );
    }
    let content = Rect::from_min_max(
        egui::pos2(inner.left() + lw + 2.0, inner.top() + 7.0),
        egui::pos2(inner.right() - rw - 2.0, inner.bottom() - 7.0),
    );
    if content.width() > 14.0 {
        p.rect_filled(content, 4.0, theme.panel);
        p.rect_stroke(
            content,
            4.0,
            Stroke::new(1.0, theme.accent.gamma_multiply(0.75)),
            egui::StrokeKind::Inside,
        );
        if content.width() > 42.0 {
            p.text(
                content.center(),
                Align2::CENTER_CENTER,
                "正文",
                FontId::proportional(10.5),
                theme.dim,
            );
        }
    }
}

pub(super) fn show(
    ctx: &egui::Context,
    theme: &Theme,
    cfg: &mut Config,
    applied: (f32, f32),
    anchor: Pos2,
    just_opened: bool,
) -> Outcome {
    let screen = ctx.content_rect();
    let half = POPUP_W * 0.5;
    let min_x = screen.left() + half + 8.0;
    let max_x = (screen.right() - half - 8.0).max(min_x);
    let x = anchor.x.clamp(min_x, max_x);
    let pos = egui::pos2(x, anchor.y + 7.0);

    let mut left = cfg
        .editor_margin_left
        .unwrap_or(applied.0)
        .clamp(0.0, MARGIN_MAX)
        .round();
    let mut right = cfg
        .editor_margin_right
        .unwrap_or(applied.1)
        .clamp(0.0, MARGIN_MAX)
        .round();
    let mut close = false;
    let mut changed = false;
    let mut reset_clicked = false;
    let mut slider_changed = false;
    let mut preset_changed = false;

    let area = egui::Area::new(egui::Id::unique("markd_margin_popup"))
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
                        "ref_margin",
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            RichText::new("调整边距")
                                .size(14.5)
                                .strong()
                                .color(theme.text),
                        );
                        ui.label(
                            RichText::new("正文区域到编辑区左右边缘的距离")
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
                slider_row(ui, theme, "左边距", &mut left, &mut slider_changed);
                ui.add_space(1.0);
                slider_row(ui, theme, "右边距", &mut right, &mut slider_changed);

                ui.add_space(2.0);
                preview_strip(ui, theme, left, right);
                ui.add_space(2.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (name, l, r) in PRESETS {
                        let active = (left - l).abs() < 0.5 && (right - r).abs() < 0.5;
                        let (fill, stroke, text_color) = if active {
                            (theme.accent, theme.accent, Color32::WHITE)
                        } else {
                            (theme.bg, theme.border, theme.text)
                        };
                        let btn =
                            egui::Button::new(RichText::new(name).size(11.5).color(text_color))
                                .fill(fill)
                                .stroke(Stroke::new(1.0, stroke))
                                .corner_radius(CornerRadius::same(7))
                                .min_size(Vec2::new(52.0, 26.0));
                        if ui.add(btn).clicked() {
                            left = l;
                            right = r;
                            preset_changed = true;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let reset = egui::Button::new(
                            RichText::new("恢复默认").size(11.5).color(theme.dim),
                        )
                        .frame(false);
                        if ui
                            .add(reset)
                            .on_hover_text("恢复为随视图 / 窗口自适应的默认边距")
                            .clicked()
                        {
                            reset_clicked = true;
                        }
                    });
                });
            });
        });

    if reset_clicked {
        cfg.editor_margin_left = None;
        cfg.editor_margin_right = None;
        changed = true;
    } else if preset_changed || slider_changed {
        cfg.editor_margin_left = Some(left.clamp(0.0, MARGIN_MAX));
        cfg.editor_margin_right = Some(right.clamp(0.0, MARGIN_MAX));
        changed = true;
    }

    if !just_opened {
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

    Outcome { close, changed }
}
