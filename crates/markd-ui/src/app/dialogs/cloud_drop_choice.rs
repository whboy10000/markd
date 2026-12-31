//! 云盘页面拖入 Markdown 文件时的三选一弹窗：
//! 「打开文件 / 上传到云文档 / 上传并打开」。
//!
//! 与删除确认等弹窗保持同一套视觉：圆角卡片 + 柔光阴影 + 主题遮罩；
//! 支持 Esc 取消、Enter 选择主操作（上传并打开）、点遮罩或右上 × 关闭。

use super::super::paint::{
    paint_crisp_rounded_fill, paint_crisp_rounded_stroke, paint_gradient_rounded,
};
use super::image_insert::{ImPalette, paint_close_button, paint_secondary_button, paint_soft_shadow};
use egui::Color32;

const CARD_W: f32 = 432.0;
const PAD_X: f32 = 22.0;
const CONTENT_W: f32 = CARD_W - PAD_X * 2.0;
const ROW_H: f32 = 56.0;
const ROW_GAP: f32 = 8.0;

/// 用户拖入云盘页面、尚未决定如何处理的一组 Markdown 文件。
#[derive(Clone, Debug)]
pub(crate) struct CloudDropDialog {
    pub paths: Vec<std::path::PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloudDropChoice {
    None,
    Cancel,
    Open,
    UploadOnly,
    UploadAndOpen,
}

fn bold(size: f32, family: &str) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(family.into()))
}

fn summary_line(paths: &[std::path::PathBuf]) -> String {
    let names: Vec<String> = paths
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
        .collect();
    if names.len() == 1 {
        names[0].clone()
    } else {
        format!("共 {} 个 Markdown 文件", names.len())
    }
}

fn truncate_chars(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max.saturating_sub(1)).collect();
    format!("{head}…")
}

fn paint_text(
    painter: &egui::Painter,
    pos: egui::Pos2,
    text: &str,
    font: egui::FontId,
    color: Color32,
) {
    let g = painter.layout_no_wrap(text.to_owned(), font, color);
    let color = color;
    painter.galley(pos, g, color);
}

/// 单个操作行：标题 + 说明 + 右侧箭头；`primary` 行用主题渐变填充。
fn action_row(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    pal: &ImPalette,
    id_salt: &'static str,
    rect: egui::Rect,
    title: &str,
    desc: &str,
    primary: bool,
) -> bool {
    let resp = ui.interact(rect, egui::Id::unique(id_salt), egui::Sense::click());
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hovered = resp.hovered();
    let p = ui.painter();
    let r = if hovered {
        rect.translate(egui::vec2(0.0, -1.0))
    } else {
        rect
    };
    if primary {
        paint_soft_shadow(
            p,
            r,
            12,
            pal.rgba(pal.primary, if hovered { 110 } else { 66 }),
            8.0,
            18.0,
        );
        let top = if hovered {
            Color32::from_rgb(
                pal.primary.r().saturating_add(10),
                pal.primary.g().saturating_add(10),
                pal.primary.b().saturating_add(10),
            )
        } else {
            pal.primary
        };
        paint_gradient_rounded(p, r, 12, top, pal.primary2);
        let title_color = Color32::WHITE;
        let desc_color = pal.rgba(Color32::WHITE, 210);
        paint_text(
            p,
            egui::pos2(r.left() + 15.0, r.top() + 9.0),
            title,
            bold(13.5, "markd-bold"),
            title_color,
        );
        paint_text(
            p,
            egui::pos2(r.left() + 15.0, r.top() + 30.0),
            desc,
            egui::FontId::proportional(11.5),
            desc_color,
        );
        paint_text(
            p,
            egui::pos2(r.right() - 21.0, r.center().y - 12.0),
            "›",
            egui::FontId::proportional(19.0),
            title_color,
        );
    } else {
        if hovered {
            paint_soft_shadow(p, r, 12, pal.glow, 3.0, 12.0);
        }
        paint_crisp_rounded_fill(p, r, 12, if hovered { pal.hover_bg } else { pal.pill });
        paint_crisp_rounded_stroke(
            p,
            r,
            12,
            1.0,
            if hovered { pal.primary } else { pal.pill_line },
        );
        let title_color = if hovered { pal.primary } else { pal.ink };
        paint_text(
            p,
            egui::pos2(r.left() + 15.0, r.top() + 9.0),
            title,
            bold(13.5, "markd-bold"),
            title_color,
        );
        paint_text(
            p,
            egui::pos2(r.left() + 15.0, r.top() + 30.0),
            desc,
            egui::FontId::proportional(11.5),
            pal.ink_soft,
        );
        paint_text(
            p,
            egui::pos2(r.right() - 21.0, r.center().y - 12.0),
            "›",
            egui::FontId::proportional(19.0),
            if hovered { pal.primary } else { pal.muted },
        );
    }
    resp.clicked()
}

/// 显示拖入云盘文件的选择弹窗，返回用户选择。
pub(crate) fn show_cloud_drop_choice(
    ctx: &egui::Context,
    theme: &crate::theme::Theme,
    icons: &mut crate::icons::IconCache,
    dialog: &CloudDropDialog,
) -> CloudDropChoice {
    let dark = theme.kind == crate::theme::ThemeKind::Dark;
    let pal = ImPalette::new(dark);
    let screen = ctx.content_rect();
    let mut choice = CloudDropChoice::None;

    let mask_resp = egui::Area::new(egui::Id::unique("cloud_drop_choice_mask"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(r, 0.0, pal.mask);
            resp.clicked()
        });
    if mask_resp.inner {
        choice = CloudDropChoice::Cancel;
    }

    let summary = truncate_chars(&summary_line(&dialog.paths), 44);
    let mut open = false;
    let mut upload_only = false;
    let mut upload_open = false;
    let mut cancel = false;

    egui::Area::new(egui::Id::unique("cloud_drop_choice_card"))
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
                    top: 20,
                    bottom: 18,
                })
                .shadow(shadow);
            let inner = frame.show(ui, |ui| {
                ui.set_width(CONTENT_W);
                let (head_rect, _) =
                    ui.allocate_exact_size(egui::Vec2::new(CONTENT_W, 46.0), egui::Sense::hover());
                let icon_c = egui::Pos2::new(head_rect.left() + 21.0, head_rect.top() + 23.0);
                {
                    let p = ui.painter();
                    p.circle_filled(icon_c, 21.0, pal.rgba(pal.primary, 24));
                    p.circle_filled(icon_c, 15.0, pal.rgba(pal.primary, 46));
                }
                let icon_rect = egui::Rect::from_center_size(icon_c, egui::vec2(18.0, 18.0));
                icons.paint_ui(ui, icon_rect, "arch:cloud", 17.0, pal.primary);
                let text_x = head_rect.left() + 56.0;
                let p = ui.painter();
                paint_text(
                    p,
                    egui::Pos2::new(text_x, head_rect.top() + 3.0),
                    "拖入了 Markdown 文件",
                    bold(15.5, "markd-bold"),
                    pal.ink,
                );
                paint_text(
                    p,
                    egui::Pos2::new(text_x, head_rect.top() + 27.0),
                    &summary,
                    egui::FontId::proportional(12.0),
                    pal.ink_soft,
                );
                ui.add_space(12.0);

                let (line_rect, _) =
                    ui.allocate_exact_size(egui::Vec2::new(CONTENT_W, 1.0), egui::Sense::hover());
                ui.painter().line_segment(
                    [
                        egui::Pos2::new(line_rect.left(), line_rect.center().y),
                        egui::Pos2::new(line_rect.right(), line_rect.center().y),
                    ],
                    egui::Stroke::new(1.0, pal.line),
                );
                ui.add_space(12.0);

                let (r0, _) = ui.allocate_exact_size(egui::Vec2::new(CONTENT_W, ROW_H), egui::Sense::hover());
                if action_row(
                    ui,
                    ctx,
                    &pal,
                    "cloud_drop_open",
                    r0,
                    "打开文件",
                    "仅在编辑器中打开本地文件，不上传到云端",
                    false,
                ) {
                    open = true;
                }
                ui.add_space(ROW_GAP);
                let (r1, _) = ui.allocate_exact_size(egui::Vec2::new(CONTENT_W, ROW_H), egui::Sense::hover());
                if action_row(
                    ui,
                    ctx,
                    &pal,
                    "cloud_drop_upload_only",
                    r1,
                    "上传到云文档",
                    "上传到当前云盘目录，不打开编辑器",
                    false,
                ) {
                    upload_only = true;
                }
                ui.add_space(ROW_GAP);
                let (r2, _) = ui.allocate_exact_size(egui::Vec2::new(CONTENT_W, ROW_H), egui::Sense::hover());
                if action_row(
                    ui,
                    ctx,
                    &pal,
                    "cloud_drop_upload_open",
                    r2,
                    "上传并打开",
                    "同步上传到云盘并在编辑器中打开，之后自动保持同步",
                    true,
                ) {
                    upload_open = true;
                }
                ui.add_space(14.0);

                // 底部取消按钮右对齐。
                let (foot_rect, _) =
                    ui.allocate_exact_size(egui::Vec2::new(CONTENT_W, 32.0), egui::Sense::hover());
                let cancel_rect = egui::Rect::from_min_size(
                    egui::Pos2::new(foot_rect.right() - 76.0, foot_rect.top()),
                    egui::Vec2::new(76.0, 32.0),
                );
                let cancel_resp = ui.interact(
                    cancel_rect,
                    egui::Id::unique("cloud_drop_cancel"),
                    egui::Sense::click(),
                );
                if cancel_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                paint_secondary_button(ui.painter(), cancel_rect, "取消", &pal, cancel_resp.hovered());
                if cancel_resp.clicked() {
                    cancel = true;
                }
            });
            let card = inner.response.rect;
            let x_rect = egui::Rect::from_min_size(
                egui::Pos2::new(card.right() - 14.0 - 30.0, card.top() + 14.0),
                egui::Vec2::splat(30.0),
            );
            let x_resp = ui.interact(
                x_rect,
                egui::Id::unique("cloud_drop_close"),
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

    let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if esc {
        cancel = true;
    }
    let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    if enter && !open && !upload_only && !upload_open && !cancel {
        upload_open = true;
    }

    if cancel || choice == CloudDropChoice::Cancel {
        CloudDropChoice::Cancel
    } else if open {
        CloudDropChoice::Open
    } else if upload_only {
        CloudDropChoice::UploadOnly
    } else if upload_open {
        CloudDropChoice::UploadAndOpen
    } else {
        CloudDropChoice::None
    }
}
