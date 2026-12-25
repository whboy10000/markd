//! 粘贴代码时的语言识别确认卡片（对齐参考网页 `.cb-guess`）。

use super::*;
use crate::render::LangGuess;
use egui::{Color32, FontFamily, FontId, Order, Sense, Stroke, StrokeKind};

/// 待确认的粘贴识别结果。
pub struct CodeGuess {
    pub idx: usize,
    pub guess: LangGuess,
    pub created: f64,
    pub lines: usize,
}

pub enum GuessOutcome {
    None,
    Apply,
    Dismiss,
}

const LIFETIME: f64 = 20.0;

pub fn show(ctx: &egui::Context, theme: &Theme, state: &mut Option<CodeGuess>) -> GuessOutcome {
    let Some(g) = state.as_mut() else {
        return GuessOutcome::None;
    };
    let now = ctx.input(|i| i.time);
    if now - g.created > LIFETIME {
        *state = None;
        return GuessOutcome::Dismiss;
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(160));
    let dark = theme.kind.is_dark();
    let card = if dark {
        Color32::from_rgb(0x15, 0x1c, 0x30)
    } else {
        Color32::from_rgb(0xff, 0xff, 0xff)
    };
    let ink = if dark {
        Color32::from_rgb(0xf0, 0xf3, 0xff)
    } else {
        Color32::from_rgb(0x1a, 0x24, 0x38)
    };
    let soft = if dark {
        Color32::from_rgb(0xb6, 0xc0, 0xd9)
    } else {
        Color32::from_rgb(0x55, 0x61, 0x7b)
    };
    let muted = if dark {
        Color32::from_rgb(0x7f, 0x8a, 0xa7)
    } else {
        Color32::from_rgb(0x8b, 0x95, 0xad)
    };
    let line = if dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 35)
    } else {
        Color32::from_rgba_unmultiplied(27, 34, 51, 30)
    };
    let a = if dark {
        Color32::from_rgb(0x9a, 0xa2, 0xff)
    } else {
        Color32::from_rgb(0x63, 0x66, 0xf1)
    };
    let a2 = if dark {
        Color32::from_rgb(0xb7, 0x9c, 0xff)
    } else {
        Color32::from_rgb(0x8b, 0x5c, 0xf6)
    };
    let a_soft = if dark {
        Color32::from_rgba_unmultiplied(139, 147, 255, 38)
    } else {
        Color32::from_rgba_unmultiplied(99, 102, 241, 26)
    };
    let ok = if dark {
        Color32::from_rgb(0x4a, 0xde, 0x80)
    } else {
        Color32::from_rgb(0x0f, 0x9f, 0x6e)
    };
    let ok_soft = if dark {
        Color32::from_rgba_unmultiplied(74, 222, 128, 31)
    } else {
        Color32::from_rgba_unmultiplied(16, 185, 129, 26)
    };

    let screen = ctx.content_rect();
    let w = 430.0;
    let h = 112.0;
    let appear = ctx.animate_bool_with_time(egui::Id::unique("markd_code_guess_in"), true, 0.22);
    // 入场时从下方 14px 滑入。
    let pos = egui::pos2(
        screen.center().x - w * 0.5,
        screen.bottom() - 76.0 - h + (1.0 - appear) * 14.0,
    );
    let mut out = GuessOutcome::None;
    let mut close = false;
    let area = egui::Area::new(egui::Id::unique("markd_code_guess_card"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let shadow = egui::epaint::Shadow {
                offset: [0, 18],
                blur: 44,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(20, 25, 60, if dark { 190 } else { 70 }),
            };
            egui::Frame::new()
                .fill(card)
                .stroke(Stroke::new(1.0, line))
                .corner_radius(16.0)
                .shadow(shadow)
                .inner_margin(0.0)
                .show(ui, |ui| {
                    ui.set_width(w);
                    ui.set_height(h);
                    let (r, _) = ui.allocate_exact_size(egui::vec2(w, h), Sense::hover());
                    let p = ui.painter().clone();
                    let o = r.min;
                    let t = |x: f32, y: f32| o + egui::vec2(x, y);
                    // 顶边一条很淡的紫蓝渐变线
                    let mut x = 14.0;
                    while x < w - 14.0 {
                        let k = ((x - 14.0) / (w - 28.0)).clamp(0.0, 1.0);
                        let col = Color32::from_rgba_unmultiplied(
                            (a.r() as f32 + (a2.r() as f32 - a.r() as f32) * k) as u8,
                            (a.g() as f32 + (a2.g() as f32 - a.g() as f32) * k) as u8,
                            (a.b() as f32 + (a2.b() as f32 - a.b() as f32) * k) as u8,
                            130,
                        );
                        p.line_segment([t(x, 0.8), t(x + 4.0, 0.8)], Stroke::new(1.6, col));
                        x += 4.0;
                    }
                    // 图标：紫蓝渐变方块 + 星芒
                    let ic = egui::Rect::from_min_size(t(15.0, 16.0), egui::vec2(36.0, 36.0));
                    p.rect_filled(ic, egui::CornerRadius::same(10), a);
                    p.rect_filled(
                        egui::Rect::from_min_max(egui::pos2(ic.center().x, ic.top()), ic.max),
                        egui::CornerRadius {
                            nw: 0,
                            sw: 0,
                            ne: 10,
                            se: 10,
                        },
                        Color32::from_rgba_unmultiplied(a2.r(), a2.g(), a2.b(), 170),
                    );
                    // sparkle 星
                    let c = ic.center();
                    let sp = |dx: f32, dy: f32| c + egui::vec2(dx, dy);
                    p.add(egui::Shape::closed_line(
                        vec![
                            sp(0.0, -10.0),
                            sp(2.4, -2.6),
                            sp(9.0, 0.0),
                            sp(2.4, 2.6),
                            sp(0.0, 10.0),
                            sp(-2.4, 2.6),
                            sp(-9.0, 0.0),
                            sp(-2.4, -2.6),
                        ],
                        Stroke::new(1.9, Color32::WHITE),
                    ));
                    // 标题
                    p.text(
                        t(61.0, 26.0),
                        egui::Align2::LEFT_CENTER,
                        format!("检测到 {} 代码", g.guess.name),
                        FontId::new(13.5, FontFamily::Name("markd-bold".into())),
                        ink,
                    );
                    // 置信度徽标
                    let conf_txt = format!("置信度 {}%", g.guess.confidence);
                    let cw =
                        p.layout_no_wrap(
                            conf_txt.clone(),
                            FontId::new(9.8, FontFamily::Name("markd-bold".into())),
                            ok,
                        )
                        .size()
                        .x + 14.0;
                    let cr = egui::Rect::from_min_size(t(61.0, 39.0), egui::vec2(cw, 18.0));
                    p.rect_filled(cr, egui::CornerRadius::same(9), ok_soft);
                    p.rect_stroke(
                        cr,
                        egui::CornerRadius::same(9),
                        Stroke::new(
                            1.0,
                            Color32::from_rgba_unmultiplied(ok.r(), ok.g(), ok.b(), 70),
                        ),
                        StrokeKind::Inside,
                    );
                    p.text(
                        cr.center(),
                        egui::Align2::CENTER_CENTER,
                        conf_txt,
                        FontId::new(9.8, FontFamily::Name("markd-bold".into())),
                        ok,
                    );
                    // 说明
                    let why = if g.guess.reasons.is_empty() {
                        "根据粘贴内容的关键词特征推测".to_string()
                    } else {
                        format!("特征：{} · 共 {} 行", g.guess.reasons.join("、"), g.lines)
                    };
                    p.text(
                        t(61.0, 68.0),
                        egui::Align2::LEFT_CENTER,
                        why,
                        FontId::proportional(10.5),
                        muted,
                    );
                    // 右上关闭
                    let xr = egui::Rect::from_min_size(t(w - 34.0, 10.0), egui::vec2(26.0, 26.0));
                    let xresp = ui.interact(xr, egui::Id::unique("cb_guess_x"), Sense::click());
                    if xresp.hovered() {
                        p.rect_filled(xr, egui::CornerRadius::same(8), a_soft);
                    }
                    let xc = xr.center();
                    let xs = Stroke::new(1.8, if xresp.hovered() { ink } else { muted });
                    p.line_segment([xc + egui::vec2(-5.0, -5.0), xc + egui::vec2(5.0, 5.0)], xs);
                    p.line_segment([xc + egui::vec2(5.0, -5.0), xc + egui::vec2(-5.0, 5.0)], xs);
                    if xresp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        close = true;
                    }
                    // 按钮
                    let keep_r =
                        egui::Rect::from_min_size(t(w - 226.0, 78.0), egui::vec2(88.0, 30.0));
                    let apply_r = egui::Rect::from_min_size(
                        t(w - 134.0 + 12.0, 78.0),
                        egui::vec2(122.0, 30.0),
                    );
                    let resp_keep =
                        ui.interact(keep_r, egui::Id::unique("cb_guess_keep"), Sense::click());
                    let kht = ctx.animate_bool_with_time(
                        egui::Id::unique("cb_guess_keep_h"),
                        resp_keep.hovered(),
                        0.14,
                    );
                    if kht > 0.0 {
                        p.rect_filled(
                            keep_r,
                            egui::CornerRadius::same(9),
                            Color32::from_rgba_unmultiplied(
                                a.r(),
                                a.g(),
                                a.b(),
                                (255.0 * 0.08 * kht) as u8,
                            ),
                        );
                    }
                    p.rect_stroke(
                        keep_r,
                        egui::CornerRadius::same(9),
                        Stroke::new(
                            1.0,
                            if resp_keep.hovered() {
                                Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), 110)
                            } else {
                                line
                            },
                        ),
                        StrokeKind::Inside,
                    );
                    p.text(
                        keep_r.center(),
                        egui::Align2::CENTER_CENTER,
                        "保持现状",
                        FontId::new(11.0, FontFamily::Name("markd-bold".into())),
                        soft,
                    );
                    if resp_keep
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        close = true;
                    }
                    let resp_apply =
                        ui.interact(apply_r, egui::Id::unique("cb_guess_apply"), Sense::click());
                    let aht = ctx.animate_bool_with_time(
                        egui::Id::unique("cb_guess_apply_h"),
                        resp_apply.hovered(),
                        0.14,
                    );
                    let base = Color32::from_rgb(
                        (a.r() as f32 + (a2.r() as f32 - a.r() as f32) * 0.55) as u8,
                        (a.g() as f32 + (a2.g() as f32 - a.g() as f32) * 0.55) as u8,
                        (a.b() as f32 + (a2.b() as f32 - a.b() as f32) * 0.55) as u8,
                    );
                    let fill = if aht > 0.0 {
                        base.lerp_to_gamma(Color32::from_rgb(0x7c, 0x6c, 0xff), aht * 0.5)
                    } else {
                        base
                    };
                    p.rect_filled(apply_r, egui::CornerRadius::same(9), fill);
                    if resp_apply.hovered() {
                        p.rect_stroke(
                            apply_r.expand(2.5),
                            egui::CornerRadius::same(11),
                            Stroke::new(
                                2.5,
                                Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), 55),
                            ),
                            StrokeKind::Inside,
                        );
                    }
                    p.text(
                        apply_r.center(),
                        egui::Align2::CENTER_CENTER,
                        format!("切换为 {}", g.guess.name),
                        FontId::new(11.0, FontFamily::Name("markd-bold".into())),
                        Color32::WHITE,
                    );
                    if resp_apply
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        out = GuessOutcome::Apply;
                    }
                });
        });
    let _ = area;
    if matches!(out, GuessOutcome::Apply) {
        *state = None;
    } else if close {
        *state = None;
        return GuessOutcome::Dismiss;
    }
    out
}
