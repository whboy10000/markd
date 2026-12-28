//! 「插入超链接」轻弹窗：锚定在光标（或选区）上方，宽度 340 的主题卡片。
//!
//! 与文档内轻弹窗（本地备份 / 行内代码样式）保持同一套视觉：主题卡片底、
//! 细描边、柔和阴影、圆角；顶部是图标 + 标题 + 关闭按钮，中间是
//! 「链接文字」「链接地址」两个紧凑输入框，底部右侧是「取消」「确定」。
//! 输入期间快捷键让位给弹窗，不会改动或滚动主编辑区。

use super::super::toolbar_reference_icons;
use super::*;

const POPUP_W: f32 = 340.0;
const PAD_X: f32 = 14.0;
const INNER_W: f32 = POPUP_W - PAD_X * 2.0;
const FIELD_H: f32 = 32.0;
const BUTTON_H: f32 = 28.0;
const ANCHOR_GAP: f32 = 10.0;
/// 定位时用的高度估算（仅用于判断光标上方是否放得下）。
const POPUP_H_EST: f32 = 212.0;

enum LinkDialogAction {
    None,
    Close,
    Confirm,
}

#[derive(Clone, Copy)]
struct LinkPal {
    card: Color32,
    border: Color32,
    text: Color32,
    dim: Color32,
    accent: Color32,
    input_bg: Color32,
    input_border: Color32,
    hover_bg: Color32,
    close_hover: Color32,
    dark: bool,
}

impl LinkPal {
    fn from_theme(theme: &Theme) -> Self {
        let dark = theme.kind.is_dark();
        let rgba = Color32::from_rgba_unmultiplied;
        Self {
            card: theme.bg,
            border: theme.border,
            text: theme.text,
            dim: theme.dim,
            accent: theme.accent,
            input_bg: if dark {
                rgba(50, 50, 54, 255)
            } else {
                rgba(245, 246, 250, 255)
            },
            input_border: if dark {
                rgba(255, 255, 255, 22)
            } else {
                rgba(20, 30, 60, 26)
            },
            hover_bg: if dark {
                rgba(255, 255, 255, 14)
            } else {
                rgba(20, 30, 60, 8)
            },
            close_hover: if dark {
                rgba(255, 255, 255, 20)
            } else {
                rgba(0, 0, 0, 10)
            },
            dark,
        }
    }

    fn accent_alpha(&self, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(self.accent.r(), self.accent.g(), self.accent.b(), alpha)
    }
}

impl MarkdApp {
    /// 每帧在 `windows()` 里调用：轻弹窗打开时把它悬停在光标上方绘制。
    pub(super) fn link_dialog_modal(&mut self, ctx: &egui::Context) {
        if !self.link_dialog.open {
            return;
        }
        let pal = LinkPal::from_theme(&self.theme);
        let screen = ctx.content_rect();

        // 点击弹窗外任意处 / Esc 关闭；打开当帧的点击（来自工具条）不算。
        let pointer_clicked_outside = ctx.input(|i| {
            i.pointer.any_click()
                && i.pointer.interact_pos().is_some_and(|pos| {
                    !self
                        .link_dialog
                        .popup_rect
                        .is_some_and(|rect| rect.contains(pos))
                })
        });
        if self.link_dialog.just_opened {
            self.link_dialog.just_opened = false;
        } else if pointer_clicked_outside
            || ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.link_dialog.open = false;
            self.link_dialog.popup_rect = None;
            return;
        }

        // 锚点：最近一次光标矩形（或选区矩形）。没有时退回到视口中间偏下。
        let anchor = self.link_dialog.anchor.unwrap_or_else(|| {
            egui::Rect::from_min_size(
                egui::pos2(screen.center().x, screen.center().y + 20.0),
                egui::vec2(1.0, 18.0),
            )
        });
        // 优先放光标上方；上方放不下就翻到光标下方，并夹在窗口内。
        let fits_above = anchor.top() - ANCHOR_GAP - POPUP_H_EST >= screen.top() + 8.0;
        let place_below = !fits_above;
        let min_cx = screen.left() + 8.0 + POPUP_W * 0.5;
        let max_cx = (screen.right() - 8.0 - POPUP_W * 0.5).max(min_cx);
        let cx = anchor.center().x.clamp(min_cx, max_cx);
        let (pivot, pos) = if place_below {
            let y = (anchor.bottom() + ANCHOR_GAP)
                .min((screen.bottom() - 8.0 - POPUP_H_EST).max(screen.top() + 8.0));
            (egui::Align2::CENTER_TOP, egui::pos2(cx, y))
        } else {
            let y = (anchor.top() - ANCHOR_GAP)
                .max(screen.top() + POPUP_H_EST + 8.0)
                .min(screen.bottom() - 8.0);
            (egui::Align2::CENTER_BOTTOM, egui::pos2(cx, y))
        };

        let shadow = if pal.dark {
            Color32::from_rgba_unmultiplied(0, 0, 0, 120)
        } else {
            Color32::from_rgba_unmultiplied(25, 35, 80, 38)
        };
        let frame = egui::Frame::new()
            .fill(pal.card)
            .stroke(egui::Stroke::new(1.0, pal.border))
            .corner_radius(egui::CornerRadius::same(12))
            .inner_margin(egui::Margin {
                left: PAD_X as i8,
                right: PAD_X as i8,
                top: 12,
                bottom: 12,
            })
            .shadow(egui::epaint::Shadow {
                offset: [0, 8],
                blur: 22,
                spread: 0,
                color: shadow,
            });

        let mut action = LinkDialogAction::None;
        let output = egui::Area::new(egui::Id::unique("markd_link_popup"))
            .order(egui::Order::Foreground)
            .pivot(pivot)
            .fixed_pos(pos)
            .interactable(true)
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    self.link_dialog_ui(ui, &pal, &mut action);
                });
            });
        self.link_dialog.popup_rect = Some(output.response.rect);

        match action {
            LinkDialogAction::None => {}
            LinkDialogAction::Close => {
                self.link_dialog.open = false;
                self.link_dialog.popup_rect = None;
            }
            LinkDialogAction::Confirm => self.confirm_link_dialog(),
        }
    }

    fn link_dialog_ui(
        &mut self,
        ui: &mut egui::Ui,
        pal: &LinkPal,
        action: &mut LinkDialogAction,
    ) {
        ui.set_width(INNER_W);
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        ui.style_mut().interaction.selectable_labels = false;
        ui.style_mut().visuals.selection.bg_fill = pal.accent_alpha(70);
        ui.style_mut().visuals.selection.stroke = egui::Stroke::new(1.0, pal.accent);

        // 头部：小号主题色链接图标 + 标题 + 右上角关闭。
        let (head, _) = ui.allocate_exact_size(egui::vec2(INNER_W, 26.0), egui::Sense::hover());
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(head.left() + 11.0, head.center().y),
            egui::vec2(22.0, 22.0),
        );
        ui.painter()
            .rect_filled(icon_rect, egui::CornerRadius::same(6), pal.accent_alpha(30));
        let _ = toolbar_reference_icons::paint_reference_icon(
            ui.painter(),
            egui::Rect::from_center_size(icon_rect.center(), egui::vec2(13.0, 13.0)),
            pal.accent,
            "ref_link",
        );
        let title = ui.painter().layout_no_wrap(
            "插入超链接".to_string(),
            egui::FontId::new(13.5, egui::FontFamily::Name("markd-bold".into())),
            pal.text,
        );
        ui.painter().galley(
            egui::pos2(
                icon_rect.right() + 8.0,
                head.center().y - title.size().y * 0.5,
            ),
            title,
            pal.text,
        );
        let close_rect = egui::Rect::from_center_size(
            egui::pos2(head.right() - 10.0, head.center().y),
            egui::vec2(24.0, 24.0),
        );
        let close_resp = ui
            .interact(
                close_rect,
                ui.make_persistent_id("link_dialog_close"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if close_resp.hovered() {
            ui.painter()
                .rect_filled(close_rect, egui::CornerRadius::same(6), pal.close_hover);
        }
        let c = close_rect.center();
        let s = 4.5;
        let x_stroke = egui::Stroke::new(
            1.4,
            if close_resp.hovered() { pal.text } else { pal.dim },
        );
        ui.painter().line_segment(
            [egui::pos2(c.x - s, c.y - s), egui::pos2(c.x + s, c.y + s)],
            x_stroke,
        );
        ui.painter().line_segment(
            [egui::pos2(c.x + s, c.y - s), egui::pos2(c.x - s, c.y + s)],
            x_stroke,
        );
        if close_resp.clicked() {
            *action = LinkDialogAction::Close;
        }

        ui.add_space(10.0);
        let text_resp = link_field(
            ui,
            pal,
            "链接文字",
            &mut self.link_dialog.text,
            None,
            "link_text",
        );
        ui.add_space(9.0);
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

        ui.add_space(12.0);
        let (foot, _) =
            ui.allocate_exact_size(egui::vec2(INNER_W, BUTTON_H), egui::Sense::hover());
        let confirm_w = button_width(ui.painter(), "确定");
        let cancel_w = button_width(ui.painter(), "取消");
        let confirm_rect = egui::Rect::from_min_size(
            egui::pos2(foot.right() - confirm_w, foot.top()),
            egui::vec2(confirm_w, BUTTON_H),
        );
        let cancel_rect = egui::Rect::from_min_size(
            egui::pos2(confirm_rect.left() - 8.0 - cancel_w, foot.top()),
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
        paint_popup_button(
            ui.painter(),
            cancel_rect,
            "取消",
            false,
            pal,
            cancel_resp.hovered() && !cancel_resp.is_pointer_button_down_on(),
        );
        paint_popup_button(
            ui.painter(),
            confirm_rect,
            "确定",
            true,
            pal,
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

/// 一个紧凑的「标签 + 输入框」组合，返回输入框响应（聚焦 / 回车判定用）。
fn link_field(
    ui: &mut egui::Ui,
    pal: &LinkPal,
    label: &str,
    value: &mut String,
    hint: Option<&str>,
    id_salt: &str,
) -> egui::Response {
    let (label_rect, _) = ui.allocate_exact_size(egui::vec2(INNER_W, 15.0), egui::Sense::hover());
    let g = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::new(11.5, egui::FontFamily::Name("markd-bold".into())),
        pal.dim,
    );
    ui.painter().galley(
        egui::pos2(label_rect.left(), label_rect.center().y - g.size().y * 0.5),
        g,
        pal.dim,
    );
    ui.add_space(4.0);
    let field = ui
        .allocate_exact_size(egui::vec2(INNER_W, FIELD_H), egui::Sense::hover())
        .0;
    let painter = ui.painter().clone();
    painter.rect_filled(field, egui::CornerRadius::same(8), pal.input_bg);
    painter.rect_stroke(
        field,
        egui::CornerRadius::same(8),
        egui::Stroke::new(1.0, pal.input_border),
        egui::StrokeKind::Inside,
    );

    let input_rect = egui::Rect::from_min_max(
        egui::pos2(field.left() + 10.0, field.top()),
        egui::pos2(field.right() - 10.0, field.bottom()),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(input_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 0.0;
    child.style_mut().visuals.weak_text_color = Some(pal.dim);
    child.style_mut().visuals.selection.bg_fill = pal.accent_alpha(70);
    child.style_mut().visuals.selection.stroke = egui::Stroke::new(1.0, pal.accent);
    let mut edit = egui::TextEdit::singleline(value)
        .id(ui.make_persistent_id(("link_field", id_salt)))
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::same(0))
        .desired_width(input_rect.width())
        .font(egui::FontId::proportional(12.5))
        .text_color(pal.text);
    if let Some(h) = hint {
        edit = edit.hint_text(h);
    }
    let resp = child.add(edit).on_hover_cursor(egui::CursorIcon::Text);
    if resp.has_focus() {
        painter.rect_stroke(
            field,
            egui::CornerRadius::same(8),
            egui::Stroke::new(1.0, pal.accent),
            egui::StrokeKind::Inside,
        );
        painter.rect_stroke(
            field.expand(1.5),
            egui::CornerRadius::same(9),
            egui::Stroke::new(2.0, pal.accent_alpha(26)),
            egui::StrokeKind::Middle,
        );
    }
    resp
}

fn button_width(painter: &egui::Painter, label: &str) -> f32 {
    let g = painter.layout_no_wrap(
        label.to_string(),
        egui::FontId::new(12.0, egui::FontFamily::Name("markd-bold".into())),
        Color32::WHITE,
    );
    (g.size().x + 26.0).max(52.0)
}

fn paint_popup_button(
    painter: &egui::Painter,
    rect: egui::Rect,
    label: &str,
    primary: bool,
    pal: &LinkPal,
    hovered: bool,
) {
    let radius = egui::CornerRadius::same(7);
    let text_color = if primary {
        painter.rect_filled(
            rect,
            radius,
            if hovered {
                pal.accent.gamma_multiply(0.9)
            } else {
                pal.accent
            },
        );
        Color32::WHITE
    } else {
        painter.rect_filled(
            rect,
            radius,
            if hovered { pal.hover_bg } else { pal.input_bg },
        );
        painter.rect_stroke(
            rect,
            radius,
            egui::Stroke::new(1.0, pal.input_border),
            egui::StrokeKind::Inside,
        );
        pal.text
    };
    let g = painter.layout_no_wrap(
        label.to_string(),
        egui::FontId::new(12.0, egui::FontFamily::Name("markd-bold".into())),
        text_color,
    );
    painter.galley(
        egui::pos2(
            rect.center().x - g.size().x * 0.5,
            rect.center().y - g.size().y * 0.5,
        ),
        g,
        text_color,
    );
}
