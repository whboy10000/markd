//! 「插入超链接」弹窗：按 `markdown-toolbar.html` 的通用 `form` / `md-box` 样式 1:1 复现。
//!
//! 卡片宽 520、内边距 22/24/18、圆角 20；标题左侧 38×38 蓝紫渐变链接图标；
//! 「链接文字」「链接地址」两个 40 高输入框（聚焦时 4px 紫色光圈）；底部右侧
//! 「取消」+ 蓝紫渐变「确定」按钮。全部用 egui 原生绘制与交互。

use super::super::toolbar_reference_icons;
use super::image_insert::{
    ImPalette, paint_close_button, paint_gradient, paint_primary_button, paint_secondary_button,
    paint_soft_shadow,
};
use super::*;

/// 卡片内容宽：`min(520px, 100%) - padding 24 × 2`。
const BODY_W: f32 = 472.0;
const FIELD_H: f32 = 40.0;
const BUTTON_H: f32 = 36.0;

enum LinkDialogAction {
    None,
    Close,
    Confirm,
}

impl MarkdApp {
    /// 每帧在 `windows()` 里调用：弹窗打开时绘制参考页同款超链接表单。
    pub(super) fn link_dialog_modal(&mut self, ctx: &egui::Context) {
        if !self.link_dialog.open {
            return;
        }
        let dark = self.theme.kind.is_dark();
        let pal = ImPalette::new(dark);
        let mut action = LinkDialogAction::None;

        let modal = egui::Modal::new(egui::Id::unique("markd_link_modal"))
            .backdrop_color(pal.mask)
            .frame(
                egui::Frame::new()
                    .fill(pal.card)
                    .stroke(egui::Stroke::new(1.0, pal.card_border))
                    .corner_radius(egui::CornerRadius::same(20))
                    .inner_margin(egui::Margin {
                        left: 24,
                        right: 24,
                        top: 22,
                        bottom: 18,
                    })
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 34],
                        blur: 86,
                        spread: 0,
                        color: if dark {
                            Color32::from_black_alpha(170)
                        } else {
                            Color32::from_rgba_unmultiplied(30, 40, 100, 72)
                        },
                    }),
            )
            .show(ctx, |ui| {
                self.link_dialog_ui(ui, &pal, &mut action);
            });

        if modal.backdrop_response.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            action = LinkDialogAction::Close;
        }

        match action {
            LinkDialogAction::None => {}
            LinkDialogAction::Close => self.link_dialog.open = false,
            LinkDialogAction::Confirm => self.confirm_link_dialog(),
        }
    }

    fn link_dialog_ui(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ImPalette,
        action: &mut LinkDialogAction,
    ) {
        ui.set_width(BODY_W);
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        ui.style_mut().interaction.selectable_labels = false;

        // 头部：38×38 渐变图标 + 16px 粗体标题（.md-head）。
        let (head, _) = ui.allocate_exact_size(egui::vec2(BODY_W, 38.0), egui::Sense::hover());
        let icon_rect = egui::Rect::from_min_size(head.left_top(), egui::vec2(38.0, 38.0));
        paint_soft_shadow(ui.painter(), icon_rect, 12, pal.glow, 8.0, 18.0);
        paint_gradient(ui.painter(), icon_rect, 12, pal.primary, pal.primary2);
        ui.painter().line_segment(
            [
                egui::pos2(icon_rect.left() + 10.0, icon_rect.top() + 1.0),
                egui::pos2(icon_rect.right() - 10.0, icon_rect.top() + 1.0),
            ],
            egui::Stroke::new(1.0, Color32::from_white_alpha(64)),
        );
        let _ = toolbar_reference_icons::paint_reference_icon(
            ui.painter(),
            egui::Rect::from_center_size(icon_rect.center(), egui::vec2(19.0, 19.0)),
            Color32::WHITE,
            "ref_link",
        );
        let title = ui.painter().layout_no_wrap(
            "插入超链接".to_string(),
            egui::FontId::new(16.0, egui::FontFamily::Name("markd-bold".into())),
            pal.ink,
        );
        ui.painter().galley(
            egui::pos2(icon_rect.right() + 12.0, head.top() + 1.0),
            title,
            pal.ink,
        );

        // 右上角关闭按钮：absolute top 14 / right 14 / 30×30。
        let close_rect = egui::Rect::from_min_size(
            egui::pos2(head.right() - 20.0, head.top() - 8.0),
            egui::vec2(30.0, 30.0),
        );
        let close_resp = ui
            .interact(
                close_rect,
                ui.make_persistent_id("link_dialog_close"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        paint_close_button(ui.painter(), close_rect, pal, close_resp.hovered());
        if close_resp.clicked() {
            *action = LinkDialogAction::Close;
        }

        // .md-head{margin-bottom:16px}
        ui.add_space(16.0);

        // 第一个字段：链接文字（选中文字预填；label margin-top 10 / 7 / 40 / 12）。
        ui.add_space(10.0);
        let text_resp = link_field(
            ui,
            pal,
            "链接文字",
            &mut self.link_dialog.text,
            None,
            "link_text",
        );
        ui.add_space(12.0);
        let url_resp = link_field(
            ui,
            pal,
            "链接地址",
            &mut self.link_dialog.url,
            Some("https://example.com"),
            "link_url",
        );

        if self.link_dialog.focus_text {
            text_resp.request_focus();
            self.link_dialog.focus_text = false;
        }
        if self.link_dialog.focus_url {
            url_resp.request_focus();
            self.link_dialog.focus_url = false;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter))
            && (text_resp.lost_focus()
                || url_resp.lost_focus()
                || text_resp.has_focus()
                || url_resp.has_focus())
        {
            *action = LinkDialogAction::Confirm;
        }

        // .md-foot{margin-top:18px;padding-top:14px;border-top:1px}
        ui.add_space(18.0);
        let foot_top = ui.cursor().min.y;
        ui.painter().line_segment(
            [
                egui::pos2(ui.cursor().min.x, foot_top + 0.5),
                egui::pos2(ui.cursor().min.x + BODY_W, foot_top + 0.5),
            ],
            egui::Stroke::new(1.0, pal.line),
        );
        ui.add_space(14.0);
        let (foot, _) = ui.allocate_exact_size(egui::vec2(BODY_W, BUTTON_H), egui::Sense::hover());
        let confirm_w = button_width(ui.painter(), "确定");
        let cancel_w = button_width(ui.painter(), "取消");
        let confirm_rect = egui::Rect::from_min_size(
            egui::pos2(foot.right() - confirm_w, foot.top()),
            egui::vec2(confirm_w, BUTTON_H),
        );
        let cancel_rect = egui::Rect::from_min_size(
            egui::pos2(confirm_rect.left() - 10.0 - cancel_w, foot.top()),
            egui::vec2(cancel_w, BUTTON_H),
        );

        let cancel_resp = ui
            .interact(
                cancel_rect,
                ui.make_persistent_id("link_dialog_cancel"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let confirm_resp = ui
            .interact(
                confirm_rect,
                ui.make_persistent_id("link_dialog_confirm"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let cancel_rect = button_feedback_rect(cancel_rect, &cancel_resp);
        let confirm_rect = button_feedback_rect(confirm_rect, &confirm_resp);
        paint_secondary_button(
            ui.painter(),
            cancel_rect,
            "取消",
            pal,
            cancel_resp.hovered() && !cancel_resp.is_pointer_button_down_on(),
        );
        paint_primary_button(
            ui.painter(),
            confirm_rect,
            "确定",
            pal,
            true,
            confirm_resp.hovered() && !confirm_resp.is_pointer_button_down_on(),
        );
        if cancel_resp.clicked() {
            *action = LinkDialogAction::Close;
        }
        if confirm_resp.clicked() {
            *action = LinkDialogAction::Confirm;
        }
    }
}

/// 一个 `.md-label` + `.md-field` 组合。返回输入框响应，用于聚焦与回车判定。
fn link_field(
    ui: &mut egui::Ui,
    pal: &ImPalette,
    label: &str,
    value: &mut String,
    hint: Option<&str>,
    id_salt: &str,
) -> egui::Response {
    let (label_rect, _) = ui.allocate_exact_size(egui::vec2(BODY_W, 16.0), egui::Sense::hover());
    let g = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::new(12.0, egui::FontFamily::Name("markd-bold".into())),
        pal.ink_soft,
    );
    ui.painter().galley(
        egui::pos2(label_rect.left(), label_rect.center().y - g.size().y * 0.5),
        g,
        pal.ink_soft,
    );
    // .md-field{margin:7px 0 12px;height:40px;padding:0 13px;border-radius:11px}
    ui.add_space(7.0);
    let field = ui
        .allocate_exact_size(egui::vec2(BODY_W, FIELD_H), egui::Sense::hover())
        .0;
    let painter = ui.painter().clone();
    painter.rect_filled(field, egui::CornerRadius::same(11), pal.hover_bg);
    painter.rect_stroke(
        field,
        egui::CornerRadius::same(11),
        egui::Stroke::new(1.0, pal.card_border),
        egui::StrokeKind::Inside,
    );

    let input_rect = egui::Rect::from_min_max(
        egui::pos2(field.left() + 13.0, field.top()),
        egui::pos2(field.right() - 13.0, field.bottom()),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(input_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 0.0;
    child.style_mut().visuals.weak_text_color = Some(pal.muted);
    child.style_mut().visuals.selection.bg_fill = pal.rgba(pal.primary, 70);
    child.style_mut().visuals.selection.stroke = egui::Stroke::new(1.0, pal.primary);
    let mut edit = egui::TextEdit::singleline(value)
        .id(ui.make_persistent_id(("link_field", id_salt)))
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::same(0))
        .desired_width(input_rect.width())
        .font(egui::FontId::proportional(13.0))
        .text_color(pal.ink);
    if let Some(h) = hint {
        edit = edit.hint_text(h);
    }
    let resp = child.add(edit).on_hover_cursor(egui::CursorIcon::Text);
    if resp.has_focus() {
        painter.rect_stroke(
            field,
            egui::CornerRadius::same(11),
            egui::Stroke::new(1.0, pal.primary),
            egui::StrokeKind::Inside,
        );
        // box-shadow: 0 0 0 4px var(--glow)
        painter.rect_stroke(
            field.expand(2.0),
            egui::CornerRadius::same(13),
            egui::Stroke::new(4.0, pal.glow),
            egui::StrokeKind::Middle,
        );
    }
    resp
}

fn button_width(painter: &egui::Painter, label: &str) -> f32 {
    let g = painter.layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(12.5),
        Color32::WHITE,
    );
    // padding: 0 18px
    g.size().x + 36.0
}

/// CSS `.btn:hover{transform:translateY(-1px)}` / `:active{transform:scale(.96)}`。
fn button_feedback_rect(rect: egui::Rect, resp: &egui::Response) -> egui::Rect {
    if resp.is_pointer_button_down_on() {
        let c = rect.center();
        egui::Rect::from_center_size(c, rect.size() * 0.96)
    } else if resp.hovered() {
        rect.translate(egui::vec2(0.0, -1.0))
    } else {
        rect
    }
}
