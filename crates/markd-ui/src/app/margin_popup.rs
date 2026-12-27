//! 「视图 → 边距」悬浮调节面板。
//!
//! 用来调节正文版心到主编辑区左右边缘的距离：左右边距各用一组
//! 「− / 数值 / +」步进按钮（每步 4px）实时生效，上方配迷你版心预览，
//! 下方保留三档预设与「恢复默认」。弹窗本身只改配置，布局在
//! `markd-ui-editor` 的 `show_editor` 里按新边距重排。
//!
//! 视觉沿用工具条 / 右键菜单的卡片体系：浅色白卡、深色蓝黑卡、
//! 品牌靛紫强调色、柔和主题投影，不再铺侧栏灰面板。

use super::*;
use crate::theme::Theme;
use crate::workspace::Config;
use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Layout, Margin, Pos2, Rect, Sense, Stroke,
    StrokeKind, Vec2,
};

const POPUP_W: f32 = 340.0;
const POPUP_PAD: f32 = 18.0;
const CONTENT_W: f32 = POPUP_W - POPUP_PAD * 2.0;
/// 边距上限（pt）：约 12.7cm，足够把长行压成书页宽度。
pub(super) const MARGIN_MAX: f32 = 480.0;
/// 点一次「+ / −」调整的步长。
const MARGIN_STEP: f32 = 4.0;
/// 步进按钮尺寸 / 数值胶囊宽度 / 按钮与数值之间的间距。
const STEP_BTN: f32 = 28.0;
const VALUE_W: f32 = 68.0;
const STEP_GAP: f32 = 6.0;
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

type Palette = super::paint::ToolbarPalette;

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    super::paint::lerp_color(a, b, t)
}

fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("markd-bold".into()))
}

fn step_value(value: f32, plus: bool) -> f32 {
    if plus {
        (value + MARGIN_STEP).min(MARGIN_MAX)
    } else {
        (value - MARGIN_STEP).max(0.0)
    }
}

/// 小图标按钮（步进 +/− 与右上角关闭共用）：圆角方块 + 主题紫悬停，
/// 0.10s 过渡；禁用态图标变淡且不响应点击。
fn icon_button(
    ui: &mut egui::Ui,
    pal: &Palette,
    size: f32,
    radius: u8,
    enabled: bool,
    tooltip: &str,
    draw: impl FnOnce(&egui::Painter, Rect, Color32),
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hovered = enabled && resp.hovered();
    let t = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hover"), hovered, 0.10);
    let pressed = enabled && resp.is_pointer_button_down_on();
    let p = ui.painter();
    let fill = if pressed {
        mix(pal.card, pal.primary, 0.14)
    } else if t > 0.01 {
        mix(pal.card, pal.hover_bg, t)
    } else {
        pal.card
    };
    let stroke_col = if t > 0.01 {
        mix(pal.pill_border, pal.hover_ring, t)
    } else {
        pal.pill_border
    };
    p.rect_filled(rect, CornerRadius::same(radius), fill);
    p.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.0, stroke_col),
        StrokeKind::Inside,
    );
    let glyph_col = if enabled {
        mix(pal.ink_soft, pal.primary, t)
    } else {
        rgba(pal.muted.r(), pal.muted.g(), pal.muted.b(), 120)
    };
    draw(p, rect, glyph_col);
    let resp = resp.on_hover_text(tooltip);
    enabled && resp.clicked()
}

fn step_button(ui: &mut egui::Ui, pal: &Palette, plus: bool, enabled: bool, tip: &str) -> bool {
    icon_button(ui, pal, STEP_BTN, 8, enabled, tip, |p, rect, col| {
        let c = rect.center();
        let arm = 4.2;
        let stroke = Stroke::new(1.7, col);
        p.line_segment(
            [c + Vec2::new(-arm, 0.0), c + Vec2::new(arm, 0.0)],
            stroke,
        );
        if plus {
            p.line_segment(
                [c + Vec2::new(0.0, -arm), c + Vec2::new(0.0, arm)],
                stroke,
            );
        }
    })
}

fn close_button(ui: &mut egui::Ui, pal: &Palette) -> bool {
    icon_button(ui, pal, 26.0, 8, true, "关闭", |p, rect, col| {
        let c = rect.center();
        let r = 4.2;
        let stroke = Stroke::new(1.55, col);
        p.line_segment(
            [c + Vec2::new(-r, -r), c + Vec2::new(r, r)],
            stroke,
        );
        p.line_segment(
            [c + Vec2::new(-r, r), c + Vec2::new(r, -r)],
            stroke,
        );
    })
}

/// 数值胶囊：显示当前 px 值，居中加粗。
fn value_chip(ui: &mut egui::Ui, pal: &Palette, value: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(VALUE_W, STEP_BTN), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(8), pal.card);
    p.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, pal.pill_border),
        StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        format!("{} px", value.round() as i32),
        bold_font(12.5),
        pal.ink,
    );
}

/// 单条边距调节行：胶囊底盒 + 左侧标签 + 右侧「− 数值 +」。
fn margin_row(
    ui: &mut egui::Ui,
    pal: &Palette,
    label: &str,
    value: &mut f32,
    changed: &mut bool,
) {
    egui::Frame::new()
        .fill(pal.pill)
        .stroke(Stroke::new(1.0, pal.pill_border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width((CONTENT_W - 24.0).max(80.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = STEP_GAP;
                ui.label(RichText::new(label).size(12.5).strong().color(pal.ink));
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = STEP_GAP;
                    let can_plus = *value < MARGIN_MAX - 0.5;
                    if step_button(ui, pal, true, can_plus, "增加 4 px，实时生效") {
                        *value = step_value(*value, true);
                        *changed = true;
                    }
                    value_chip(ui, pal, *value);
                    let can_minus = *value > 0.5;
                    if step_button(ui, pal, false, can_minus, "减少 4 px，实时生效") {
                        *value = step_value(*value, false);
                        *changed = true;
                    }
                });
            });
        });
}

/// 迷你示意图：外框是编辑区，左右淡紫块是边距，中间紫框是正文版心。
fn preview_strip(ui: &mut egui::Ui, pal: &Palette, dark: bool, left: f32, right: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(CONTENT_W, 58.0), Sense::hover());
    let p = ui.painter();
    // 外层浅底槽盒。
    p.rect_filled(rect, CornerRadius::same(12), pal.pill);
    p.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, pal.pill_border),
        StrokeKind::Inside,
    );
    // 内层页面 / 编辑区。
    let page = rect.shrink2(Vec2::new(8.0, 8.0));
    p.rect_filled(page, CornerRadius::same(8), pal.card);
    p.rect_stroke(
        page,
        CornerRadius::same(8),
        Stroke::new(1.0, pal.card_border),
        StrokeKind::Inside,
    );
    let inner = page.shrink(1.5);
    let max_side = inner.width() * 0.40;
    let scale = |m: f32| (m / MARGIN_MAX * max_side).clamp(0.0, max_side);
    let lw = scale(left);
    let rw = scale(right);
    let margin_tint = if dark {
        rgba(139, 147, 255, 42)
    } else {
        rgba(99, 102, 241, 26)
    };
    let boundary = if dark {
        rgba(139, 147, 255, 150)
    } else {
        rgba(99, 102, 241, 120)
    };
    if lw > 0.5 {
        let zone = Rect::from_min_size(inner.min, Vec2::new(lw, inner.height()));
        p.rect_filled(zone, CornerRadius::same(5), margin_tint);
        p.line_segment(
            [
                Pos2::new(zone.right(), inner.top() + 4.0),
                Pos2::new(zone.right(), inner.bottom() - 4.0),
            ],
            Stroke::new(1.0, boundary),
        );
        if lw >= 20.0 && inner.height() >= 24.0 {
            p.text(
                zone.center(),
                Align2::CENTER_CENTER,
                "左",
                FontId::proportional(9.5),
                mix(pal.primary, pal.card, 0.10),
            );
        }
    }
    if rw > 0.5 {
        let zone = Rect::from_min_max(
            Pos2::new(inner.right() - rw, inner.top()),
            Pos2::new(inner.right(), inner.bottom()),
        );
        p.rect_filled(zone, CornerRadius::same(5), margin_tint);
        p.line_segment(
            [
                Pos2::new(zone.left(), inner.top() + 4.0),
                Pos2::new(zone.left(), inner.bottom() - 4.0),
            ],
            Stroke::new(1.0, boundary),
        );
        if rw >= 20.0 && inner.height() >= 24.0 {
            p.text(
                zone.center(),
                Align2::CENTER_CENTER,
                "右",
                FontId::proportional(9.5),
                mix(pal.primary, pal.card, 0.10),
            );
        }
    }
    let content = Rect::from_min_max(
        Pos2::new(inner.left() + lw + 2.0, inner.top() + 7.0),
        Pos2::new(inner.right() - rw - 2.0, inner.bottom() - 7.0),
    );
    if content.width() > 14.0 {
        let content_fill = if dark {
            rgba(139, 147, 255, 22)
        } else {
            rgba(99, 102, 241, 10)
        };
        p.rect_filled(content, CornerRadius::same(5), content_fill);
        p.rect_stroke(
            content,
            CornerRadius::same(5),
            Stroke::new(1.0, mix(pal.primary, pal.card, 0.35)),
            StrokeKind::Inside,
        );
        if content.width() > 42.0 {
            p.text(
                content.center(),
                Align2::CENTER_CENTER,
                "正文",
                FontId::proportional(10.5),
                pal.ink_soft,
            );
        }
    }
}

/// 三档预设的分段控件：整体一个浅底胶囊，选中段变成白卡 + 主题紫字。
fn preset_segments(
    ui: &mut egui::Ui,
    pal: &Palette,
    left: f32,
    right: f32,
) -> Option<(f32, f32)> {
    let mut picked = None;
    egui::Frame::new()
        .fill(pal.pill)
        .stroke(Stroke::new(1.0, pal.pill_border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.set_width(CONTENT_W - 6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let seg_w = ((CONTENT_W - 6.0 - 4.0) / 3.0).floor().max(40.0);
                for (name, l, r) in PRESETS {
                    let active = (left - l).abs() < 0.5 && (right - r).abs() < 0.5;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(seg_w, 28.0), Sense::click());
                    let t = ui.ctx().animate_bool_with_time(
                        resp.id.with("hover"),
                        resp.hovered() && !active,
                        0.10,
                    );
                    let p = ui.painter();
                    if active {
                        p.rect_filled(rect, CornerRadius::same(9), pal.card);
                        p.rect_stroke(
                            rect,
                            CornerRadius::same(9),
                            Stroke::new(1.0, pal.hover_ring),
                            StrokeKind::Inside,
                        );
                    } else if t > 0.01 {
                        p.rect_filled(
                            rect,
                            CornerRadius::same(9),
                            mix(pal.pill, pal.hover_bg, t),
                        );
                    }
                    let col = if active {
                        pal.primary
                    } else {
                        mix(pal.ink_soft, pal.ink, t)
                    };
                    p.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        name,
                        bold_font(11.5),
                        col,
                    );
                    if resp.clicked() {
                        picked = Some((l, r));
                    }
                }
            });
        });
    picked
}

/// 底部文字动作按钮（恢复默认）：悬停时出现淡底与主题紫描边。
fn reset_button(ui: &mut egui::Ui, pal: &Palette) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(88.0, 28.0), Sense::click());
    let t = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.10);
    let p = ui.painter();
    if t > 0.01 {
        p.rect_filled(rect, CornerRadius::same(8), mix(pal.card, pal.hover_bg, t));
        p.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0, mix(pal.card_border, pal.hover_ring, t)),
            StrokeKind::Inside,
        );
    }
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "恢复默认",
        bold_font(11.5),
        mix(pal.ink_soft, pal.primary, t),
    );
    let resp = resp.on_hover_text("恢复为随视图 / 窗口自适应的默认边距");
    resp.clicked()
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
    let pos = egui::pos2(x, anchor.y + 8.0);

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
    let mut value_changed = false;
    let mut preset_changed = false;

    let dark = theme.kind.is_dark();
    let pal = Palette::from_dark(dark);
    let area = egui::Area::new(egui::Id::unique("markd_margin_popup"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_TOP)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            let frame = egui::Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(1.0, pal.card_border))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(Margin::same(POPUP_PAD as i8))
                .shadow(egui::Shadow {
                    offset: [0, 10],
                    blur: 28,
                    spread: 0,
                    color: if dark {
                        Color32::from_black_alpha(120)
                    } else {
                        pal.glow
                    },
                });
            frame.show(ui, |ui| {
                ui.set_width(CONTENT_W);
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

                // ---------- 头部：主题渐变图标 + 标题/副标题 + 关闭 ----------
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let (badge, _) =
                        ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
                    // 柔和主色光晕。
                    let mut glow = egui::epaint::RectShape::filled(
                        badge.translate(Vec2::new(0.0, 2.0)),
                        CornerRadius::same(10),
                        super::paint::lerp_color(pal.glow, Color32::TRANSPARENT, 0.25),
                    );
                    glow.blur_width = 8.0;
                    ui.painter().add(egui::Shape::Rect(glow));
                    super::paint::paint_gradient_rounded(
                        ui.painter(),
                        badge,
                        10,
                        pal.primary,
                        pal.primary2,
                    );
                    super::paint::toolbar_icon(
                        ui.painter(),
                        badge.shrink(5.5),
                        Color32::WHITE,
                        "ref_margin",
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            RichText::new("调整边距")
                                .size(15.0)
                                .strong()
                                .color(pal.ink),
                        );
                        ui.label(
                            RichText::new("调节正文到编辑区左右边缘的距离")
                                .size(10.5)
                                .color(pal.ink_soft),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if close_button(ui, &pal) {
                            close = true;
                        }
                    });
                });

                ui.add_space(2.0);
                preview_strip(ui, &pal, dark, left, right);
                ui.add_space(2.0);

                // ---------- 左右边距：各一行「− 数值 +」步进 ----------
                margin_row(ui, &pal, "左边距", &mut left, &mut value_changed);
                ui.add_space(1.0);
                margin_row(ui, &pal, "右边距", &mut right, &mut value_changed);

                ui.add_space(2.0);
                if let Some((l, r)) = preset_segments(ui, &pal, left, right) {
                    left = l;
                    right = r;
                    preset_changed = true;
                }
                ui.add_space(1.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("每步 4 px · 实时生效")
                            .size(10.5)
                            .color(pal.muted),
                    );
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if reset_button(ui, &pal) {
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
    } else if preset_changed || value_changed {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepper_moves_by_four_and_clamps() {
        assert_eq!(step_value(52.0, true), 56.0);
        assert_eq!(step_value(52.0, false), 48.0);
        assert_eq!(step_value(MARGIN_MAX, true), MARGIN_MAX);
        assert_eq!(step_value(0.0, false), 0.0);
        assert_eq!(step_value(2.0, false), 0.0);
    }
}