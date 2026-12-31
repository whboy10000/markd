//! 云功能设置弹窗的调色板与自绘控件。

use super::style::*;
use super::*;

#[derive(Clone, Copy)]
pub(super) struct CsPal {
    pub(super) panel: Color32,
    pub(super) header_bg: Color32,
    pub(super) surface: Color32,
    pub(super) surface_soft: Color32,
    pub(super) muted: Color32,
    pub(super) border: Color32,
    pub(super) border_strong: Color32,
    pub(super) text: Color32,
    pub(super) secondary: Color32,
    pub(super) muted_text: Color32,
    pub(super) placeholder: Color32,
    pub(super) brand: Color32,
    pub(super) brand_deep: Color32,
    pub(super) brand_soft: Color32,
    pub(super) brand_border: Color32,
    pub(super) success: Color32,
    pub(super) success_deep: Color32,
    pub(super) input_bg: Color32,
    pub(super) banner_bg: Color32,
    pub(super) banner_border: Color32,
    pub(super) linked_bg: Color32,
    pub(super) linked_border: Color32,
    pub(super) dest_bg: Color32,
    pub(super) dest_border: Color32,
    pub(super) code_bg: Color32,
    pub(super) danger: Color32,
    pub(super) on_brand: Color32,
}

impl CsPal {
    pub(super) fn new(theme: &Theme) -> Self {
        if is_dark(theme) {
            Self {
                panel: Color32::from_rgb(24, 27, 37),
                header_bg: Color32::from_rgb(28, 32, 43),
                surface: Color32::from_rgb(31, 35, 47),
                surface_soft: Color32::from_rgb(37, 42, 55),
                muted: Color32::from_rgb(43, 49, 64),
                border: Color32::from_rgb(52, 59, 76),
                border_strong: Color32::from_rgb(66, 75, 96),
                text: Color32::from_rgb(237, 242, 250),
                secondary: Color32::from_rgb(176, 187, 207),
                muted_text: Color32::from_rgb(118, 131, 154),
                placeholder: Color32::from_rgb(98, 110, 132),
                brand: Color32::from_rgb(96, 165, 250),
                brand_deep: Color32::from_rgb(147, 197, 253),
                brand_soft: Color32::from_rgba_unmultiplied(59, 130, 246, 44),
                brand_border: Color32::from_rgba_unmultiplied(96, 165, 250, 92),
                success: Color32::from_rgb(16, 185, 129),
                success_deep: Color32::from_rgb(52, 211, 153),
                input_bg: Color32::from_rgb(34, 38, 51),
                banner_bg: Color32::from_rgb(34, 39, 52),
                banner_border: Color32::from_rgb(50, 57, 74),
                linked_bg: Color32::from_rgb(28, 44, 54),
                linked_border: Color32::from_rgb(44, 78, 88),
                dest_bg: Color32::from_rgb(31, 41, 58),
                dest_border: Color32::from_rgb(48, 65, 92),
                code_bg: Color32::from_rgb(43, 49, 64),
                danger: Color32::from_rgb(248, 113, 113),
                on_brand: Color32::WHITE,
            }
        } else {
            Self {
                panel: Color32::from_rgba_unmultiplied(255, 255, 255, 247),
                header_bg: Color32::from_rgb(252, 253, 255),
                surface: Color32::WHITE,
                surface_soft: Color32::from_rgb(248, 250, 252),
                muted: Color32::from_rgb(241, 245, 249),
                border: Color32::from_rgb(231, 236, 244),
                border_strong: Color32::from_rgb(219, 227, 239),
                text: Color32::from_rgb(15, 23, 42),
                secondary: Color32::from_rgb(71, 85, 105),
                muted_text: Color32::from_rgb(148, 163, 184),
                placeholder: Color32::from_rgb(174, 185, 201),
                brand: Color32::from_rgb(59, 130, 246),
                brand_deep: Color32::from_rgb(37, 99, 235),
                brand_soft: Color32::from_rgb(239, 246, 255),
                brand_border: Color32::from_rgb(219, 234, 254),
                success: Color32::from_rgb(16, 185, 129),
                success_deep: Color32::from_rgb(5, 150, 105),
                input_bg: Color32::from_rgb(251, 253, 255),
                banner_bg: Color32::from_rgb(247, 249, 252),
                banner_border: Color32::from_rgb(236, 240, 246),
                linked_bg: Color32::from_rgb(242, 251, 252),
                linked_border: Color32::from_rgb(219, 238, 254),
                dest_bg: Color32::from_rgb(246, 250, 254),
                dest_border: Color32::from_rgb(232, 240, 250),
                code_bg: Color32::from_rgb(241, 245, 249),
                danger: Color32::from_rgb(220, 38, 38),
                on_brand: Color32::WHITE,
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CsBtnKind {
    Primary,
    Outline,
    BrandOutline,
    Text,
    DangerText,
    DangerSoft,
}

pub(super) fn cs_text_galley(
    ui: &Ui,
    text: &str,
    size: f32,
    color: Color32,
    strong: bool,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::single_section(
        text.to_string(),
        TextFormat {
            font_id: FontId::proportional(size),
            color: if strong { Color32::PLACEHOLDER } else { color },
            ..Default::default()
        },
    );
    job.wrap = TextWrapping {
        max_width: 2000.0,
        max_rows: 1,
        break_anywhere: false,
        overflow_character: None,
    };
    let _ = strong;
    ui.painter().layout_job(job)
}

pub(super) fn cs_label(ui: &mut Ui, text: &str, size: f32, color: Color32, strong: bool) {
    let g = cs_text_galley(ui, text, size, color, strong);
    let (rect, _) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(rect.min, g.clone(), color);
    if strong {
        // egui 没有独立字重，轻微重描模拟设计稿的 600+ 字重
        ui.painter()
            .galley(rect.min + vec2(0.35, 0.0), g, color.gamma_multiply(0.9));
    }
}

pub(super) fn cs_wrapped(ui: &mut Ui, _pal: &CsPal, text: &str, size: f32, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).size(size).color(color)).wrap());
}

pub(super) fn cs_divider(ui: &mut Ui, pal: &CsPal, top: f32, bottom: f32) {
    ui.add_space(top);
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, pal.border);
    ui.add_space(bottom);
}

pub(super) fn cs_card<R>(ui: &mut Ui, pal: &CsPal, add: impl FnOnce(&mut Ui) -> R) -> R {
    let shadow = if pal.text.r() > 200 {
        Color32::from_rgba_unmultiplied(15, 23, 42, 10)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 40)
    };
    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(18)
        .inner_margin(Margin {
            left: 20,
            right: 20,
            top: 19,
            bottom: 18,
        })
        .shadow(egui::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: shadow,
        })
        .show(ui, |ui| {
            ui.set_width((ui.available_width()).max(0.0));
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            add(ui)
        })
        .inner
}

pub(super) fn cs_badge(ui: &mut Ui, pal: &CsPal, text: &str) {
    let g = cs_text_galley(ui, text, 10.5, pal.brand_deep, true);
    let w = g.size().x + 16.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(6), pal.brand_soft);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, pal.brand_border),
        StrokeKind::Inside,
    );
    ui.painter().galley(
        pos2(rect.left() + 8.0, rect.center().y - g.size().y * 0.5),
        g,
        pal.brand_deep,
    );
}

pub(super) fn cs_tag(ui: &mut Ui, pal: &CsPal, text: &str, color: Color32) {
    let g = cs_text_galley(ui, text, 10.5, color, true);
    let w = g.size().x + 16.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
    let bg = alpha(color, if pal.text.r() > 200 { 24 } else { 42 });
    ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, alpha(color, 70)),
        StrokeKind::Inside,
    );
    ui.painter().galley(
        pos2(rect.left() + 8.0, rect.center().y - g.size().y * 0.5),
        g,
        color,
    );
}

pub(super) fn cs_switch(ui: &mut Ui, pal: &CsPal, id: &str, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(46.0, 26.0), Sense::click());
    let t = ui.ctx().animate_value_with_time(
        ui.make_persistent_id(("cs_switch_anim", id)),
        if on { 1.0 } else { 0.0 },
        0.22,
    );
    let off_bg = if pal.text.r() > 200 {
        Color32::from_rgb(223, 229, 238)
    } else {
        Color32::from_rgb(62, 68, 84)
    };
    let bg = mix(off_bg, pal.success, t);
    ui.painter().rect_filled(rect, CornerRadius::same(13), bg);
    if t > 0.05 {
        let glow = alpha(pal.success, (t * 34.0) as u8);
        ui.painter().rect_filled(
            rect.expand(1.5),
            CornerRadius::same(14),
            alpha(pal.success, (t * 14.0) as u8),
        );
        let _ = glow;
    }
    let knob_x = rect.left() + 13.0 + t * 20.0;
    let center = pos2(knob_x, rect.center().y);
    ui.painter().circle_filled(
        center + vec2(0.0, 1.0),
        10.0,
        Color32::from_rgba_unmultiplied(15, 23, 42, 42),
    );
    ui.painter().circle_filled(center, 10.0, Color32::WHITE);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

pub(super) fn cs_button(
    ui: &mut Ui,
    pal: &CsPal,
    text: &str,
    kind: CsBtnKind,
    height: f32,
) -> Response {
    let enabled = ui.is_enabled();
    let font_size = if height <= 28.0 { 11.0 } else { 12.5 };
    let strong = !matches!(kind, CsBtnKind::Text | CsBtnKind::DangerText);
    let g = cs_text_galley(ui, text, font_size, pal.text, strong);
    let pad_x = match kind {
        CsBtnKind::Text | CsBtnKind::DangerText if height <= 28.0 => 8.0,
        CsBtnKind::Text | CsBtnKind::DangerText => 10.0,
        CsBtnKind::BrandOutline if height <= 28.0 => 10.0,
        _ => 14.0,
    };
    let w = g.size().x + pad_x * 2.0;
    let (rect, resp) = ui.allocate_exact_size(
        vec2(w, height),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hovered = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();
    let radius = CornerRadius::same(9);

    let (fill, stroke, fg) = match kind {
        CsBtnKind::Primary => {
            if !enabled {
                let fill = if pal.text.r() > 200 {
                    Color32::from_rgb(219, 234, 254)
                } else {
                    Color32::from_rgb(48, 60, 84)
                };
                let fg = if pal.text.r() > 200 {
                    Color32::from_rgb(147, 192, 245)
                } else {
                    Color32::from_rgb(102, 126, 160)
                };
                (fill, Stroke::NONE, fg)
            } else {
                let base = if down {
                    mix(pal.brand, Color32::BLACK, 0.12)
                } else if hovered {
                    mix(pal.brand, Color32::WHITE, 0.10)
                } else {
                    pal.brand
                };
                (base, Stroke::NONE, pal.on_brand)
            }
        }
        CsBtnKind::Outline => {
            let base = if down {
                pal.muted
            } else if hovered {
                if pal.text.r() > 200 {
                    Color32::from_rgb(246, 249, 255)
                } else {
                    pal.surface_soft
                }
            } else {
                pal.input_bg
            };
            let stroke = if hovered && pal.text.r() > 200 {
                Color32::from_rgb(191, 208, 234)
            } else {
                pal.border_strong
            };
            (base, Stroke::new(1.0, stroke), pal.text)
        }
        CsBtnKind::BrandOutline => {
            let base = if down {
                pal.brand_soft
            } else if hovered {
                pal.brand_soft
            } else {
                pal.surface
            };
            let stroke = if hovered && pal.text.r() > 200 {
                Color32::from_rgb(157, 199, 248)
            } else if pal.text.r() > 200 {
                Color32::from_rgb(207, 228, 251)
            } else {
                pal.brand_border
            };
            (base, Stroke::new(1.0, stroke), pal.brand_deep)
        }
        CsBtnKind::Text => {
            let base = if hovered {
                pal.muted
            } else {
                Color32::TRANSPARENT
            };
            let fg = if hovered {
                pal.secondary
            } else {
                pal.muted_text
            };
            (base, Stroke::NONE, fg)
        }
        CsBtnKind::DangerText => {
            let base = if hovered {
                alpha(pal.danger, if pal.text.r() > 200 { 18 } else { 34 })
            } else {
                Color32::TRANSPARENT
            };
            let fg = if hovered { pal.danger } else { pal.muted_text };
            (base, Stroke::NONE, fg)
        }
        CsBtnKind::DangerSoft => {
            let base = alpha(pal.danger, if hovered { 32 } else { 20 });
            (base, Stroke::new(1.0, alpha(pal.danger, 70)), pal.danger)
        }
    };
    if ui.is_rect_visible(rect) {
        if fill.a() > 0 {
            ui.painter().rect_filled(rect, radius, fill);
        }
        if stroke != Stroke::NONE {
            ui.painter()
                .rect_stroke(rect, radius, stroke, StrokeKind::Inside);
        }
        let pos = pos2(
            rect.center().x - g.size().x * 0.5,
            rect.center().y - g.size().y * 0.5,
        );
        ui.painter().galley(pos, g.clone(), fg);
        if strong {
            ui.painter()
                .galley(pos + vec2(0.3, 0.0), g, fg.gamma_multiply(0.9));
        }
    }
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub(super) fn cs_icon_button(ui: &mut Ui, pal: &CsPal, size: f32, close: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), pal.muted);
    }
    let col = if resp.hovered() {
        pal.secondary
    } else {
        pal.muted_text
    };
    let c = rect.center();
    if close {
        let stroke = Stroke::new(1.8, col);
        ui.painter()
            .line_segment([c + vec2(-4.5, -4.5), c + vec2(4.5, 4.5)], stroke);
        ui.painter()
            .line_segment([c + vec2(4.5, -4.5), c + vec2(-4.5, 4.5)], stroke);
    } else {
        let stroke = Stroke::new(1.8, col);
        ui.painter()
            .line_segment([pos2(c.x - 4.5, c.y - 2.3), pos2(c.x, c.y + 2.5)], stroke);
        ui.painter()
            .line_segment([pos2(c.x, c.y + 2.5), pos2(c.x + 4.5, c.y - 2.3)], stroke);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub(super) fn cs_dropdown(
    ui: &mut Ui,
    pal: &CsPal,
    current: &str,
    trigger_w: f32,
    height: f32,
    items: &[String],
) -> Option<usize> {
    let (rect, resp) = ui.allocate_exact_size(vec2(trigger_w, height), Sense::click());
    let hovered = resp.hovered();
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(9), pal.input_bg);
        let stroke = if hovered && pal.text.r() > 200 {
            Color32::from_rgb(191, 208, 234)
        } else {
            pal.border_strong
        };
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0, stroke),
            StrokeKind::Inside,
        );
        let g = ellipsis_galley(ui, current, 12.0, pal.text, (trigger_w - 38.0).max(20.0));
        ui.painter().galley(
            pos2(rect.left() + 12.0, rect.center().y - g.size().y * 0.5),
            g,
            pal.text,
        );
        let ax = rect.right() - 17.0;
        let ay = rect.center().y;
        let stroke = Stroke::new(1.8, pal.muted_text);
        ui.painter()
            .line_segment([pos2(ax - 4.0, ay - 2.0), pos2(ax, ay + 2.2)], stroke);
        ui.painter()
            .line_segment([pos2(ax, ay + 2.2), pos2(ax + 4.0, ay - 2.0)], stroke);
    }
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let mut chosen = None;
    let popup_w = trigger_w.max(138.0);
    egui::Popup::menu(&resp)
        .gap(8.0)
        .width(popup_w)
        .frame(
            egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(
                    1.0,
                    if pal.text.r() > 200 {
                        Color32::from_rgba_unmultiplied(222, 231, 244, 242)
                    } else {
                        pal.border_strong
                    },
                ))
                .corner_radius(14)
                .inner_margin(Margin::same(6))
                .shadow(egui::Shadow {
                    offset: [0, 14],
                    blur: 32,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(
                        15,
                        23,
                        42,
                        if pal.text.r() > 200 { 42 } else { 90 },
                    ),
                }),
        )
        .show(|ui| {
            ui.set_width(popup_w - 12.0);
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            for (i, item) in items.iter().enumerate() {
                let (ir, iresp) =
                    ui.allocate_exact_size(vec2(popup_w - 12.0, 33.0), Sense::click());
                let selected = item == current;
                let hovered = iresp.hovered();
                if selected {
                    ui.painter()
                        .rect_filled(ir, CornerRadius::same(9), pal.brand_soft);
                    ui.painter().rect_stroke(
                        ir,
                        CornerRadius::same(9),
                        Stroke::new(1.0, pal.brand_border),
                        StrokeKind::Inside,
                    );
                } else if hovered {
                    ui.painter()
                        .rect_filled(ir, CornerRadius::same(9), pal.muted);
                }
                let color = if selected {
                    pal.brand_deep
                } else if hovered {
                    pal.text
                } else {
                    pal.secondary
                };
                let g = ellipsis_galley(ui, item, 12.5, color, popup_w - 36.0);
                ui.painter().galley(
                    pos2(ir.left() + 12.0, ir.center().y - g.size().y * 0.5),
                    g,
                    color,
                );
                if iresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    chosen = Some(i);
                    ui.close();
                }
            }
        });
    chosen
}

pub(super) fn cs_input(
    ui: &mut Ui,
    pal: &CsPal,
    value: &mut String,
    hint: &str,
    width: f32,
    height: f32,
    mono: bool,
) -> Response {
    let (rect, outer) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let inner = Rect::from_min_max(
        pos2(rect.left() + 11.0, rect.top() + 1.0),
        pos2(rect.right() - 11.0, rect.bottom() - 1.0),
    );
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), pal.input_bg);
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.style_mut().visuals.weak_text_color = Some(pal.placeholder);
    let font = if mono {
        FontId::monospace(11.5)
    } else {
        FontId::proportional(12.5)
    };
    let resp = child.add(
        egui::TextEdit::singleline(value)
            .frame(egui::Frame::NONE)
            .margin(Margin::same(0))
            .font(font)
            .text_color(pal.text)
            .min_size(vec2(inner.width(), inner.height()))
            .align(Align2::LEFT_CENTER)
            .desired_width(f32::INFINITY)
            .hint_text(RichText::new(hint).size(12.0).color(pal.placeholder)),
    );
    let focused = resp.has_focus();
    let border = if focused {
        pal.brand
    } else if outer.hovered() {
        if pal.text.r() > 200 {
            Color32::from_rgb(198, 213, 235)
        } else {
            pal.border_strong
        }
    } else {
        pal.border_strong
    };
    if focused {
        ui.painter().rect_stroke(
            rect.expand(1.5),
            CornerRadius::same(11),
            Stroke::new(1.5, alpha(pal.brand, 36)),
            StrokeKind::Outside,
        );
    }
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    if outer.clicked() {
        resp.request_focus();
    }
    resp
}

pub(super) fn cs_segmented(
    ui: &mut Ui,
    pal: &CsPal,
    selected: &mut usize,
    options: &[&str],
) -> bool {
    let size = 12.0;
    let widths: Vec<f32> = options
        .iter()
        .map(|t| cs_text_galley(ui, t, size, pal.text, false).size().x + 26.0)
        .collect();
    let track_w = widths.iter().sum::<f32>() + 8.0;
    let h = 29.0;
    let (track, _) = ui.allocate_exact_size(vec2(track_w, h), Sense::hover());
    ui.painter()
        .rect_filled(track, CornerRadius::same(11), pal.muted);
    ui.painter().rect_stroke(
        track,
        CornerRadius::same(11),
        Stroke::new(1.0, pal.border),
        StrokeKind::Inside,
    );
    let mut changed = false;
    let mut x = track.left() + 3.0;
    for (i, (_opt, w)) in options.iter().zip(widths.iter()).enumerate() {
        let r = Rect::from_min_size(pos2(x, track.top() + 3.0), vec2(*w, h - 6.0));
        let resp = ui
            .interact(r, ui.scope_id().with(("cs_seg", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() && *selected != i {
            *selected = i;
            changed = true;
        }
        x += *w;
    }
    // 绘制选中指示（覆盖在轨道上、文字下面）
    let mut ind_x = track.left() + 3.0;
    for (i, w) in widths.iter().enumerate() {
        if i == *selected {
            let r = Rect::from_min_size(pos2(ind_x, track.top() + 3.0), vec2(*w, h - 6.0));
            ui.painter().rect_filled(
                r.translate(vec2(0.0, 1.0)),
                CornerRadius::same(8),
                Color32::from_rgba_unmultiplied(15, 23, 42, 18),
            );
            ui.painter()
                .rect_filled(r, CornerRadius::same(8), pal.surface);
            break;
        }
        ind_x += *w;
    }
    let mut tx = track.left() + 3.0;
    for (i, (opt, w)) in options.iter().zip(widths.iter()).enumerate() {
        let r = Rect::from_min_size(pos2(tx, track.top() + 3.0), vec2(*w, h - 6.0));
        let on = i == *selected;
        let color = if on { pal.text } else { pal.muted_text };
        let g = cs_text_galley(ui, opt, size, color, on);
        ui.painter().galley(
            pos2(
                r.center().x - g.size().x * 0.5,
                r.center().y - g.size().y * 0.5,
            ),
            g,
            color,
        );
        tx += *w;
    }
    changed
}

pub(super) fn cs_code_chip(ui: &mut Ui, pal: &CsPal, text: &str) {
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::monospace(10.5), pal.secondary);
    let (r, _) = ui.allocate_exact_size(vec2(g.size().x + 10.0, g.size().y + 3.0), Sense::hover());
    ui.painter()
        .rect_filled(r, CornerRadius::same(5), pal.code_bg);
    ui.painter().galley(
        pos2(r.left() + 5.0, r.center().y - g.size().y * 0.5),
        g,
        pal.secondary,
    );
}

pub(super) fn paint_cloud_up_icon(
    ui: &Ui,
    icons: &mut IconCache,
    rect: Rect,
    color: Color32,
    size: f32,
) {
    icons.paint_ui(ui, rect, "arch:cloud", size, color);
}

pub(super) fn cs_info_icon(ui: &mut Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(14.0, 16.0), Sense::hover());
    let c = pos2(r.center().x, r.top() + 9.0);
    ui.painter().circle_stroke(c, 6.0, Stroke::new(1.4, color));
    ui.painter().line_segment(
        [c + vec2(0.0, -2.0), c + vec2(0.0, 2.5)],
        Stroke::new(1.5, color),
    );
    ui.painter().circle_filled(c + vec2(0.0, -4.0), 0.9, color);
}
