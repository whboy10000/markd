//! 「插入 → 内容提示」的类型选择弹窗。
//!
//! 取代原来的下拉菜单：居中的主题化卡片，列出五种提示框（提醒 / 建议 / 重要 /
//! 注意 / 警告）及其中文说明。卡片、圆角、阴影与悬停反馈对齐应用内其它弹窗
//! （插入表格 / 插入图片 / 未保存确认），浅色与深色主题都跟随 `ImPalette`。

use super::super::paint::{
    paint_crisp_rounded_fill, paint_crisp_rounded_stroke, paint_gradient_rounded, toolbar_icon,
};
use super::image_insert::{ImPalette, paint_close_button, paint_soft_shadow};
use crate::ast::CalloutKind;
use egui::Color32;

const CARD_W: f32 = 468.0;
const PAD_X: f32 = 22.0;
const CONTENT_W: f32 = CARD_W - PAD_X * 2.0;
const ROW_H: f32 = 58.0;
const ROW_GAP: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CalloutPick {
    None,
    Cancel,
    Pick(CalloutKind),
}

struct KindSkin {
    kind: CalloutKind,
    icon: &'static str,
    color_light: Color32,
    color_dark: Color32,
    desc: &'static str,
}

const SKINS: [KindSkin; 5] = [
    KindSkin {
        kind: CalloutKind::Note,
        icon: "note",
        color_light: Color32::from_rgb(47, 128, 237),
        color_dark: Color32::from_rgb(110, 168, 254),
        desc: "用于补充说明、背景信息，不打断正文节奏。",
    },
    KindSkin {
        kind: CalloutKind::Tip,
        icon: "tip",
        color_light: Color32::from_rgb(46, 158, 91),
        color_dark: Color32::from_rgb(86, 200, 128),
        desc: "用于分享小技巧、最佳实践或额外建议。",
    },
    KindSkin {
        kind: CalloutKind::Important,
        icon: "important",
        color_light: Color32::from_rgb(130, 80, 223),
        color_dark: Color32::from_rgb(179, 157, 255),
        desc: "用于突出必须重点关注的关键结论。",
    },
    KindSkin {
        kind: CalloutKind::Caution,
        icon: "caution",
        color_light: Color32::from_rgb(217, 119, 6),
        color_dark: Color32::from_rgb(245, 185, 113),
        desc: "用于提醒潜在风险或需谨慎处理的操作。",
    },
    KindSkin {
        kind: CalloutKind::Warning,
        icon: "warning",
        color_light: Color32::from_rgb(220, 38, 38),
        color_dark: Color32::from_rgb(248, 113, 113),
        desc: "用于强调严重风险、禁止事项或可能造成损失的情况。",
    },
];

fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("markd-bold".into()))
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(
        m(a.r(), b.r()),
        m(a.g(), b.g()),
        m(a.b(), b.b()),
        m(a.a(), b.a()),
    )
}

fn paint_chevron(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    let stroke = egui::Stroke::new(1.6, color);
    painter.line_segment(
        [
            center + egui::vec2(-2.5, -4.5),
            center + egui::vec2(2.0, 0.0),
        ],
        stroke,
    );
    painter.line_segment(
        [
            center + egui::vec2(2.0, 0.0),
            center + egui::vec2(-2.5, 4.5),
        ],
        stroke,
    );
}

/// 绘制提示类型选择弹窗。未选中时返回 `None` 继续显示。
pub(crate) fn show_callout_picker(ctx: &egui::Context, theme: &crate::theme::Theme) -> CalloutPick {
    let pal = ImPalette::new(theme.kind.is_dark());
    let screen = ctx.content_rect();
    let mut pick = CalloutPick::None;
    let mut cancel = false;

    // 遮罩层：拦住背后的点击，点遮罩即取消。
    let mask = egui::Area::new(egui::Id::unique("callout_picker_mask"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(rect, 0.0, pal.mask);
            if resp.clicked() {
                cancel = true;
            }
        });

    let header_h = 58.0;
    let footer_h = 32.0;
    let rows_h = SKINS.len() as f32 * ROW_H + (SKINS.len() - 1) as f32 * ROW_GAP;
    let card_h = 20.0 + header_h + 10.0 + rows_h + footer_h + 14.0;
    let card_pos = egui::pos2(
        screen.center().x - CARD_W * 0.5,
        screen.center().y - card_h * 0.5,
    );
    let card_rect = egui::Rect::from_min_size(card_pos, egui::vec2(CARD_W, card_h));

    // 入场动画：轻微下移 + 淡入（180ms）。
    let appear = ctx.animate_bool_with_time(egui::Id::unique("callout_picker_appear"), true, 0.18);
    if appear < 1.0 {
        ctx.request_repaint();
    }
    let offset_y = (1.0 - appear) * 10.0;
    let alpha = (appear * 255.0).round() as u8;
    let pal = ImPalette {
        card: Color32::from_rgba_unmultiplied(pal.card.r(), pal.card.g(), pal.card.b(), alpha),
        card_border: Color32::from_rgba_unmultiplied(
            pal.card_border.r(),
            pal.card_border.g(),
            pal.card_border.b(),
            (pal.card_border.a() as f32 * appear) as u8,
        ),
        ink: Color32::from_rgba_unmultiplied(pal.ink.r(), pal.ink.g(), pal.ink.b(), alpha),
        ink_soft: Color32::from_rgba_unmultiplied(
            pal.ink_soft.r(),
            pal.ink_soft.g(),
            pal.ink_soft.b(),
            alpha,
        ),
        muted: Color32::from_rgba_unmultiplied(pal.muted.r(), pal.muted.g(), pal.muted.b(), alpha),
        ..pal
    };
    let shown_rect = card_rect.translate(egui::vec2(0.0, offset_y));

    egui::Area::new(egui::Id::unique("callout_picker_card"))
        .order(egui::Order::Tooltip)
        .fixed_pos(shown_rect.min)
        .show(ctx, |ui| {
            let (_, _) = ui.allocate_exact_size(card_rect.size(), egui::Sense::hover());
            let p = ui.painter();
            // 柔光阴影 + 卡片主体 + 1px 描边（圆角均在内容之前铺好）。
            if appear > 0.02 {
                paint_soft_shadow(p, shown_rect, 20, pal.rgba(pal.primary, 42), 14.0, 34.0);
            }
            paint_crisp_rounded_fill(p, shown_rect, 20, pal.card);
            paint_crisp_rounded_stroke(p, shown_rect, 20, 1.0, pal.card_border);

            // 顶部：渐变图标 + 标题 + 副标题 + 关闭按钮
            let icon_rect = egui::Rect::from_min_size(
                shown_rect.min + egui::vec2(PAD_X, 20.0),
                egui::vec2(38.0, 38.0),
            );
            paint_gradient_rounded(p, icon_rect, 11, pal.primary, pal.primary2);
            toolbar_icon(
                p,
                egui::Rect::from_center_size(icon_rect.center(), egui::vec2(22.0, 22.0)),
                Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
                "callout",
            );

            let title_pos = egui::pos2(icon_rect.right() + 12.0, shown_rect.top() + 22.0);
            p.text(
                title_pos,
                egui::Align2::LEFT_TOP,
                "选择内容提示类型",
                bold(16.0),
                pal.ink,
            );
            p.text(
                title_pos + egui::vec2(0.0, 23.0),
                egui::Align2::LEFT_TOP,
                "点击一种类型插入提示框，随后可直接输入内容。",
                egui::FontId::proportional(11.5),
                pal.muted,
            );

            let close_rect = egui::Rect::from_center_size(
                egui::pos2(shown_rect.right() - PAD_X - 4.0, shown_rect.top() + 28.0),
                egui::vec2(30.0, 30.0),
            );
            let close_resp = ui.interact(
                close_rect,
                egui::Id::unique("callout_picker_close"),
                egui::Sense::click(),
            );
            if close_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            paint_close_button(p, close_rect, &pal, close_resp.hovered());
            if close_resp.clicked() {
                cancel = true;
            }

            // 类型列表
            let list_top = shown_rect.top() + 20.0 + header_h + 10.0;
            for (i, skin) in SKINS.iter().enumerate() {
                let raw = egui::Rect::from_min_size(
                    egui::pos2(
                        shown_rect.left() + PAD_X,
                        list_top + i as f32 * (ROW_H + ROW_GAP),
                    ),
                    egui::vec2(CONTENT_W, ROW_H),
                );
                let id = egui::Id::unique(("callout_picker_row", i));
                let resp = ui.interact(raw, id, egui::Sense::click());
                let hover_t = ctx.animate_bool_with_time(
                    egui::Id::unique(("callout_picker_row_hover", i)),
                    resp.hovered(),
                    0.14,
                );
                if hover_t > 0.0 && hover_t < 1.0 {
                    ctx.request_repaint();
                }
                if resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let accent = if pal.dark {
                    skin.color_dark
                } else {
                    skin.color_light
                };
                let rect = raw.translate(egui::vec2(0.0, -hover_t));
                let p = ui.painter();
                // 行底：静置为淡中性底，悬停渐变为强调色的浅色底 + 描边 + 轻阴影
                let base = if pal.dark {
                    pal.rgba(Color32::WHITE, 7)
                } else {
                    pal.rgba(pal.ink, 6)
                };
                let hover_bg = mix(
                    if pal.dark {
                        pal.rgba(Color32::WHITE, 18)
                    } else {
                        Color32::WHITE
                    },
                    pal.rgba(accent, if pal.dark { 34 } else { 20 }),
                    hover_t,
                );
                let fill = mix(base, hover_bg, hover_t);
                if hover_t > 0.02 {
                    paint_soft_shadow(
                        p,
                        rect,
                        13,
                        pal.rgba(accent, (46.0 * hover_t) as u8),
                        3.0,
                        14.0,
                    );
                }
                paint_crisp_rounded_fill(p, rect, 13, fill);
                let border = mix(
                    if pal.dark {
                        pal.rgba(Color32::WHITE, 16)
                    } else {
                        pal.rgba(pal.ink, 18)
                    },
                    pal.rgba(accent, 190),
                    hover_t,
                );
                paint_crisp_rounded_stroke(p, rect, 13, 1.0, border);

                // 左侧图标盒：强调色浅底 + 强调色图标
                let icon_box = egui::Rect::from_min_size(
                    rect.min + egui::vec2(12.0, (ROW_H - 34.0) * 0.5),
                    egui::vec2(34.0, 34.0),
                );
                paint_crisp_rounded_fill(
                    p,
                    icon_box,
                    10,
                    pal.rgba(accent, if pal.dark { 40 } else { 26 }),
                );
                toolbar_icon(
                    p,
                    egui::Rect::from_center_size(icon_box.center(), egui::vec2(18.0, 18.0)),
                    accent,
                    skin.icon,
                );

                // 标题 + 说明
                let text_x = icon_box.right() + 12.0;
                p.text(
                    egui::pos2(text_x, rect.center().y - 12.5),
                    egui::Align2::LEFT_CENTER,
                    skin.kind.title(),
                    bold(13.5),
                    pal.ink,
                );
                p.text(
                    egui::pos2(text_x, rect.center().y + 10.0),
                    egui::Align2::LEFT_CENTER,
                    skin.desc,
                    egui::FontId::proportional(11.5),
                    mix(pal.muted, accent, hover_t * 0.55),
                );

                // 右侧箭头：悬停时染成强调色并向右微移
                paint_chevron(
                    p,
                    egui::pos2(rect.right() - 18.0 + hover_t * 2.0, rect.center().y),
                    mix(pal.muted, accent, hover_t),
                );

                if resp.clicked() {
                    pick = CalloutPick::Pick(skin.kind);
                }
            }

            // 底部提示
            let footer_rect = egui::Rect::from_min_size(
                egui::pos2(shown_rect.left() + PAD_X, list_top + rows_h + 8.0),
                egui::vec2(CONTENT_W, footer_h - 8.0),
            );
            p.text(
                egui::pos2(footer_rect.left(), footer_rect.center().y),
                egui::Align2::LEFT_CENTER,
                "提示：插入后写入对应的引用标记，如 > [!NOTE]",
                egui::FontId::proportional(11.0),
                pal.muted,
            );
            p.text(
                egui::pos2(footer_rect.right(), footer_rect.center().y),
                egui::Align2::RIGHT_CENTER,
                "Esc 取消",
                egui::FontId::proportional(11.0),
                pal.muted,
            );
        });

    // 遮罩点击 / 关闭按钮 / Esc：取消
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        cancel = true;
    }
    if pick != CalloutPick::None {
        return pick;
    }
    if cancel {
        return CalloutPick::Cancel;
    }
    // 遮罩 Area 只用于拦截点击，避免 unused 警告
    let _ = mask;
    CalloutPick::None
}
