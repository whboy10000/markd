//! 媒体插入类窗口：视频、附件与图片插入弹窗。

use super::super::toolbar_reference_icons;
use super::image_insert::{
    ImPalette, paint_close_button, paint_gradient, paint_primary_button, paint_secondary_button,
    paint_soft_shadow,
};
use super::*;

/// 视频卡片内容宽：卡片总宽 500，左右各 24 内边距。
const VIDEO_BODY_W: f32 = 452.0;
const VIDEO_FIELD_H: f32 = 42.0;
const VIDEO_BUTTON_H: f32 = 36.0;

/// 插入文件卡片内容宽：总宽 520，左右各 24 内边距。
const ATTACH_BODY_W: f32 = 472.0;

enum VideoDialogAction {
    None,
    Close,
    Confirm,
}

enum AttachmentDialogAction {
    None,
    Close,
    Confirm,
    Pick,
}

impl MarkdApp {
    /// 主题化的「插入视频」模态弹窗：圆角卡片 + 渐变图标 + 主题化输入框 +
    /// 链接识别状态条 + 支持格式说明 + 底部操作区。
    pub(super) fn video_dialog_modal(&mut self, ctx: &egui::Context) {
        if !self.video_dialog.open {
            return;
        }
        let dark = self.theme.kind.is_dark();
        let pal = ImPalette::new(dark);
        let mut action = VideoDialogAction::None;

        let modal = egui::Modal::new(egui::Id::unique("markd_video_modal"))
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
                self.video_dialog_ui(ui, &pal, &mut action);
            });

        if modal.backdrop_response.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            action = VideoDialogAction::Close;
        }

        match action {
            VideoDialogAction::None => {}
            VideoDialogAction::Close => self.video_dialog.open = false,
            VideoDialogAction::Confirm => self.confirm_video_dialog(),
        }
    }

    fn video_dialog_ui(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ImPalette,
        action: &mut VideoDialogAction,
    ) {
        ui.set_width(VIDEO_BODY_W);
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        ui.style_mut().interaction.selectable_labels = false;

        // 头部：38×38 蓝紫渐变视频图标 + 标题 + 副标题。
        let (head, _) =
            ui.allocate_exact_size(egui::vec2(VIDEO_BODY_W, 40.0), egui::Sense::hover());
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
            "ref_video",
        );
        let title_font = egui::FontId::new(16.0, egui::FontFamily::Name("markd-bold".into()));
        let title = ui
            .painter()
            .layout_no_wrap("插入视频".to_string(), title_font, pal.ink);
        ui.painter().galley(
            egui::pos2(icon_rect.right() + 12.0, head.top() - 1.0),
            title,
            pal.ink,
        );
        let sub = ui.painter().layout_no_wrap(
            "B 站播放器卡片".to_string(),
            egui::FontId::proportional(11.5),
            pal.muted,
        );
        ui.painter().galley(
            egui::pos2(icon_rect.right() + 12.0, head.top() + 21.0),
            sub,
            pal.muted,
        );

        // 右上角关闭按钮。
        let close_rect = egui::Rect::from_min_size(
            egui::pos2(head.right() - 20.0, head.top() - 8.0),
            egui::vec2(30.0, 30.0),
        );
        let close_resp = ui
            .interact(
                close_rect,
                ui.make_persistent_id("video_dialog_close"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        paint_close_button(ui.painter(), close_rect, pal, close_resp.hovered());
        if close_resp.clicked() {
            *action = VideoDialogAction::Close;
        }

        ui.add_space(20.0);

        // 链接输入框：聚焦时主题色描边 + 4px 光圈。
        let field_resp = video_url_field(
            ui,
            pal,
            "B 站视频链接",
            &mut self.video_dialog.url,
            "https://www.bilibili.com/bangumi/play/ep406221",
        );
        if field_resp.changed() {
            self.video_dialog.error = None;
        }
        if self.video_dialog.focus_url {
            field_resp.request_focus();
            self.video_dialog.focus_url = false;
        }
        if field_resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            *action = VideoDialogAction::Confirm;
        }

        ui.add_space(10.0);

        // 识别状态条：已识别 / 空态提示 / 提交失败错误提示，三者共用同一高度不跳版。
        let url_now = self.video_dialog.url.trim().to_string();
        let parsed = if url_now.is_empty() {
            None
        } else {
            crate::video::parse_video(&url_now)
        };
        video_status_strip(ui, pal, parsed.as_ref(), self.video_dialog.error.as_deref());

        ui.add_space(12.0);

        // 支持格式 chips。
        video_format_row(ui, pal);

        // 底部：分隔线 + 左侧说明 + 右侧「取消 / 插入视频」。
        ui.add_space(18.0);
        let foot_top = ui.cursor().min.y;
        ui.painter().line_segment(
            [
                egui::pos2(ui.cursor().min.x, foot_top + 0.5),
                egui::pos2(ui.cursor().min.x + VIDEO_BODY_W, foot_top + 0.5),
            ],
            egui::Stroke::new(1.0, pal.line),
        );
        ui.add_space(14.0);
        let (foot, _) = ui.allocate_exact_size(
            egui::vec2(VIDEO_BODY_W, VIDEO_BUTTON_H),
            egui::Sense::hover(),
        );
        let note = ui.painter().layout_no_wrap(
            "导出 HTML 后可在页面内播放".to_string(),
            egui::FontId::proportional(11.5),
            pal.muted,
        );
        ui.painter().galley(
            egui::pos2(foot.left(), foot.center().y - note.size().y * 0.5),
            note,
            pal.muted,
        );

        let confirm_w = video_button_width(ui.painter(), "插入视频");
        let cancel_w = video_button_width(ui.painter(), "取消");
        let confirm_rect = egui::Rect::from_min_size(
            egui::pos2(foot.right() - confirm_w, foot.top()),
            egui::vec2(confirm_w, VIDEO_BUTTON_H),
        );
        let cancel_rect = egui::Rect::from_min_size(
            egui::pos2(confirm_rect.left() - 10.0 - cancel_w, foot.top()),
            egui::vec2(cancel_w, VIDEO_BUTTON_H),
        );
        let cancel_resp = ui
            .interact(
                cancel_rect,
                ui.make_persistent_id("video_dialog_cancel"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let confirm_resp = ui
            .interact(
                confirm_rect,
                ui.make_persistent_id("video_dialog_confirm"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let cancel_rect = video_button_feedback_rect(cancel_rect, &cancel_resp);
        let confirm_rect = video_button_feedback_rect(confirm_rect, &confirm_resp);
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
            "插入视频",
            pal,
            true,
            confirm_resp.hovered() && !confirm_resp.is_pointer_button_down_on(),
        );
        if cancel_resp.clicked() {
            *action = VideoDialogAction::Close;
        }
        if confirm_resp.clicked() {
            *action = VideoDialogAction::Confirm;
        }
    }

    /// 主题化的「插入文件」模态弹窗：与插入视频共用同一套圆角卡片语言，
    /// 额外提供「选择本地文件」入口、显示名与附件类型实时预览。
    pub(super) fn attachment_dialog_modal(&mut self, ctx: &egui::Context) {
        if !self.attachment_dialog.open {
            return;
        }
        let dark = self.theme.kind.is_dark();
        let pal = ImPalette::new(dark);
        let mut action = AttachmentDialogAction::None;

        let modal = egui::Modal::new(egui::Id::unique("markd_attachment_modal"))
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
                self.attachment_dialog_ui(ui, &pal, &mut action);
            });

        if modal.backdrop_response.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            action = AttachmentDialogAction::Close;
        }

        match action {
            AttachmentDialogAction::None => {}
            AttachmentDialogAction::Close => self.attachment_dialog.open = false,
            AttachmentDialogAction::Confirm => self.confirm_attachment_dialog(),
            AttachmentDialogAction::Pick => self.pick_attachment_file(),
        }
    }

    fn attachment_dialog_ui(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ImPalette,
        action: &mut AttachmentDialogAction,
    ) {
        ui.set_width(ATTACH_BODY_W);
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        ui.style_mut().interaction.selectable_labels = false;

        // 头部：渐变文件图标 + 标题 + 副标题 + 右上角关闭。
        let (head, _) =
            ui.allocate_exact_size(egui::vec2(ATTACH_BODY_W, 40.0), egui::Sense::hover());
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
            "ref_file",
        );
        let title = ui.painter().layout_no_wrap(
            "插入文件".to_string(),
            egui::FontId::new(16.0, egui::FontFamily::Name("markd-bold".into())),
            pal.ink,
        );
        ui.painter().galley(
            egui::pos2(icon_rect.right() + 12.0, head.top() - 1.0),
            title,
            pal.ink,
        );
        let sub = ui.painter().layout_no_wrap(
            "PDF · Office · 电子书 · 压缩包".to_string(),
            egui::FontId::proportional(11.5),
            pal.muted,
        );
        ui.painter().galley(
            egui::pos2(icon_rect.right() + 12.0, head.top() + 21.0),
            sub,
            pal.muted,
        );
        let close_rect = egui::Rect::from_min_size(
            egui::pos2(head.right() - 20.0, head.top() - 8.0),
            egui::vec2(30.0, 30.0),
        );
        let close_resp = ui
            .interact(
                close_rect,
                ui.make_persistent_id("attachment_dialog_close"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        paint_close_button(ui.painter(), close_rect, pal, close_resp.hovered());
        if close_resp.clicked() {
            *action = AttachmentDialogAction::Close;
        }

        ui.add_space(18.0);

        // 字段 1：链接或本地路径，输入框右端内嵌「选择文件」按钮。
        let (url_resp, pick_clicked) = attachment_path_field(
            ui,
            pal,
            "文件链接或本地路径",
            &mut self.attachment_dialog.url,
            "粘贴链接，或 /Users/me/报告.docx",
        );
        if pick_clicked {
            *action = AttachmentDialogAction::Pick;
        }
        if url_resp.changed() {
            self.attachment_dialog.error = None;
        }
        if self.attachment_dialog.focus_url {
            url_resp.request_focus();
            self.attachment_dialog.focus_url = false;
        }
        if url_resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            *action = AttachmentDialogAction::Confirm;
        }

        ui.add_space(12.0);

        // 字段 2：显示名（可选）。
        let name_resp = attachment_name_field(
            ui,
            pal,
            "显示名（可选）",
            &mut self.attachment_dialog.name,
            "留空则自动使用文件名",
        );
        if name_resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            *action = AttachmentDialogAction::Confirm;
        }

        ui.add_space(10.0);

        // 实时预览：已识别附件（类型 + 文件名 + 扩展名徽标）/ 空态提示 / 错误提示。
        let raw = self.attachment_dialog.url.trim().to_string();
        let target = if raw.is_empty() {
            String::new()
        } else {
            self.attachment_target(&raw)
        };
        let kind = if target.is_empty() {
            None
        } else {
            crate::attachment::kind_of(&target)
        };
        let typed = self.attachment_dialog.name.trim().to_string();
        let display_name = if typed.is_empty() {
            if target.is_empty() {
                String::new()
            } else {
                crate::attachment::name_of(&target)
            }
        } else {
            typed
        };
        let ext = attachment_ext(&target);
        attachment_status_strip(
            ui,
            pal,
            kind,
            &display_name,
            &ext,
            self.attachment_dialog.error.as_deref(),
            raw.is_empty(),
        );

        ui.add_space(10.0);

        // 提示：本地文件只写引用。
        let (tip, _) =
            ui.allocate_exact_size(egui::vec2(ATTACH_BODY_W, 16.0), egui::Sense::hover());
        let _ = toolbar_reference_icons::paint_reference_icon(
            ui.painter(),
            egui::Rect::from_center_size(
                egui::pos2(tip.left() + 8.0, tip.center().y),
                egui::vec2(13.0, 13.0),
            ),
            pal.muted,
            "ref_alert",
        );
        let tip_g = ui.painter().layout_no_wrap(
            "本地文件只写引用，不复制进文档目录；移动文档时请一并带走文件。".to_string(),
            egui::FontId::proportional(11.5),
            pal.muted,
        );
        ui.painter().galley(
            egui::pos2(tip.left() + 20.0, tip.center().y - tip_g.size().y * 0.5),
            tip_g,
            pal.muted,
        );

        // 底部：分隔线 + 左侧说明 + 右侧「取消 / 插入文件」。
        ui.add_space(16.0);
        let foot_top = ui.cursor().min.y;
        ui.painter().line_segment(
            [
                egui::pos2(ui.cursor().min.x, foot_top + 0.5),
                egui::pos2(ui.cursor().min.x + ATTACH_BODY_W, foot_top + 0.5),
            ],
            egui::Stroke::new(1.0, pal.line),
        );
        ui.add_space(14.0);
        let (foot, _) = ui.allocate_exact_size(
            egui::vec2(ATTACH_BODY_W, VIDEO_BUTTON_H),
            egui::Sense::hover(),
        );
        let note = ui.painter().layout_no_wrap(
            "插入后以附件卡片显示".to_string(),
            egui::FontId::proportional(11.5),
            pal.muted,
        );
        ui.painter().galley(
            egui::pos2(foot.left(), foot.center().y - note.size().y * 0.5),
            note,
            pal.muted,
        );
        let confirm_w = video_button_width(ui.painter(), "插入文件");
        let cancel_w = video_button_width(ui.painter(), "取消");
        let confirm_rect = egui::Rect::from_min_size(
            egui::pos2(foot.right() - confirm_w, foot.top()),
            egui::vec2(confirm_w, VIDEO_BUTTON_H),
        );
        let cancel_rect = egui::Rect::from_min_size(
            egui::pos2(confirm_rect.left() - 10.0 - cancel_w, foot.top()),
            egui::vec2(cancel_w, VIDEO_BUTTON_H),
        );
        let cancel_resp = ui
            .interact(
                cancel_rect,
                ui.make_persistent_id("attachment_dialog_cancel"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let confirm_resp = ui
            .interact(
                confirm_rect,
                ui.make_persistent_id("attachment_dialog_confirm"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let cancel_rect = video_button_feedback_rect(cancel_rect, &cancel_resp);
        let confirm_rect = video_button_feedback_rect(confirm_rect, &confirm_resp);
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
            "插入文件",
            pal,
            true,
            confirm_resp.hovered() && !confirm_resp.is_pointer_button_down_on(),
        );
        if cancel_resp.clicked() {
            *action = AttachmentDialogAction::Close;
        }
        if confirm_resp.clicked() {
            *action = AttachmentDialogAction::Confirm;
        }
    }

    pub(super) fn show_media_dialogs(&mut self, ctx: &egui::Context) {
        self.video_dialog_modal(ctx);

        self.attachment_dialog_modal(ctx);

        self.image_insert_dialog(ctx);
    }
}

/// 主题化链接输入框：12px 圆角、40+ 高、左侧链环图标，聚焦时主题色描边 + 4px 光圈。
fn video_url_field(
    ui: &mut egui::Ui,
    pal: &ImPalette,
    label: &str,
    value: &mut String,
    hint: &str,
) -> egui::Response {
    let (label_rect, _) =
        ui.allocate_exact_size(egui::vec2(VIDEO_BODY_W, 16.0), egui::Sense::hover());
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
    ui.add_space(7.0);
    let field = ui
        .allocate_exact_size(
            egui::vec2(VIDEO_BODY_W, VIDEO_FIELD_H),
            egui::Sense::hover(),
        )
        .0;
    let painter = ui.painter().clone();
    painter.rect_filled(field, egui::CornerRadius::same(12), pal.pill);
    painter.rect_stroke(
        field,
        egui::CornerRadius::same(12),
        egui::Stroke::new(1.0, pal.pill_line),
        egui::StrokeKind::Inside,
    );
    let _ = toolbar_reference_icons::paint_reference_icon(
        &painter,
        egui::Rect::from_center_size(
            egui::pos2(field.left() + 21.0, field.center().y),
            egui::vec2(15.0, 15.0),
        ),
        pal.muted,
        "ref_link",
    );

    let input_rect = egui::Rect::from_min_max(
        egui::pos2(field.left() + 36.0, field.top()),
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
    let resp = child
        .add(
            egui::TextEdit::singleline(value)
                .id(ui.make_persistent_id("video_dialog_url"))
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::same(0))
                .desired_width(input_rect.width())
                .font(egui::FontId::proportional(13.0))
                .text_color(pal.ink)
                .hint_text(hint),
        )
        .on_hover_cursor(egui::CursorIcon::Text);
    if resp.has_focus() {
        painter.rect_stroke(
            field,
            egui::CornerRadius::same(12),
            egui::Stroke::new(1.0, pal.primary),
            egui::StrokeKind::Inside,
        );
        painter.rect_stroke(
            field.expand(2.0),
            egui::CornerRadius::same(14),
            egui::Stroke::new(4.0, pal.glow),
            egui::StrokeKind::Middle,
        );
    }
    resp
}

/// 链接识别状态条：已识别（主题色卡片）/ 空态提示 / 提交失败错误提示。
fn video_status_strip(
    ui: &mut egui::Ui,
    pal: &ImPalette,
    parsed: Option<&crate::video::VideoSource>,
    error: Option<&str>,
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(VIDEO_BODY_W, 46.0), egui::Sense::hover());
    let painter = ui.painter();
    if let Some(err) = error {
        painter.rect_filled(rect, egui::CornerRadius::same(12), pal.rgba(pal.err, 18));
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(12),
            egui::Stroke::new(1.0, pal.rgba(pal.err, 86)),
            egui::StrokeKind::Inside,
        );
        let _ = toolbar_reference_icons::paint_reference_icon(
            painter,
            egui::Rect::from_center_size(
                egui::pos2(rect.left() + 23.0, rect.center().y),
                egui::vec2(16.0, 16.0),
            ),
            pal.err,
            "ref_alert",
        );
        let text = shorten_error(err);
        let g = painter.layout_no_wrap(text, egui::FontId::proportional(12.0), pal.err);
        painter.galley(
            egui::pos2(rect.left() + 40.0, rect.center().y - g.size().y * 0.5),
            g,
            pal.err,
        );
        return;
    }
    if let Some(src) = parsed {
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(12),
            pal.rgba(pal.primary, 16),
        );
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(12),
            egui::Stroke::new(1.0, pal.rgba(pal.primary, 54)),
            egui::StrokeKind::Inside,
        );
        let tile = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 10.0, rect.center().y - 14.0),
            egui::vec2(28.0, 28.0),
        );
        painter.rect_filled(tile, egui::CornerRadius::same(9), pal.rgba(pal.primary, 26));
        let _ = toolbar_reference_icons::paint_reference_icon(
            painter,
            egui::Rect::from_center_size(tile.center(), egui::vec2(15.0, 15.0)),
            pal.primary,
            "ref_video",
        );
        let top = painter.layout_no_wrap(
            "已识别 B 站视频".to_string(),
            egui::FontId::proportional(11.0),
            pal.muted,
        );
        painter.galley(
            egui::pos2(rect.left() + 48.0, rect.center().y - 17.0),
            top,
            pal.muted,
        );
        let id_text = video_source_title(src);
        let id = painter.layout_no_wrap(
            id_text,
            egui::FontId::new(13.0, egui::FontFamily::Name("markd-bold".into())),
            pal.ink,
        );
        painter.galley(
            egui::pos2(rect.left() + 48.0, rect.center().y - 1.0),
            id,
            pal.ink,
        );
        let kind = video_source_kind(src);
        let kg = painter.layout_no_wrap(
            kind.to_string(),
            egui::FontId::proportional(11.0),
            pal.primary,
        );
        let pill_w = kg.size().x + 20.0;
        let pill = egui::Rect::from_min_size(
            egui::pos2(rect.right() - 12.0 - pill_w, rect.center().y - 11.0),
            egui::vec2(pill_w, 22.0),
        );
        painter.rect_filled(
            pill,
            egui::CornerRadius::same(11),
            pal.rgba(pal.primary, 22),
        );
        painter.galley(
            egui::pos2(
                pill.center().x - kg.size().x * 0.5,
                pill.center().y - kg.size().y * 0.5,
            ),
            kg,
            pal.primary,
        );
        return;
    }
    // 空态 / 输入中未识别：中性提示盒。
    painter.rect_filled(rect, egui::CornerRadius::same(12), pal.pill);
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(12),
        egui::Stroke::new(1.0, pal.pill_line),
        egui::StrokeKind::Inside,
    );
    let _ = toolbar_reference_icons::paint_reference_icon(
        painter,
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 23.0, rect.center().y),
            egui::vec2(15.0, 15.0),
        ),
        pal.muted,
        "ref_link",
    );
    let g = painter.layout_no_wrap(
        "粘贴 B 站链接或 BV 号，下方会自动识别".to_string(),
        egui::FontId::proportional(12.0),
        pal.ink_soft,
    );
    painter.galley(
        egui::pos2(rect.left() + 40.0, rect.center().y - g.size().y * 0.5),
        g,
        pal.ink_soft,
    );
}

/// 支持格式一行小胶囊：与整体低饱和主题色一致。
fn video_format_row(ui: &mut egui::Ui, pal: &ImPalette) {
    let (row, _) = ui.allocate_exact_size(egui::vec2(VIDEO_BODY_W, 22.0), egui::Sense::hover());
    let painter = ui.painter();
    let label = painter.layout_no_wrap(
        "支持格式".to_string(),
        egui::FontId::proportional(11.5),
        pal.muted,
    );
    let mut x = row.left();
    painter.galley(
        egui::pos2(x, row.center().y - label.size().y * 0.5),
        label.clone(),
        pal.muted,
    );
    x += label.size().x + 10.0;
    for item in ["BV 投稿", "av 旧版", "ep 番剧", "ss 季度"] {
        let g = painter.layout_no_wrap(
            item.to_string(),
            egui::FontId::proportional(11.0),
            pal.ink_soft,
        );
        let w = g.size().x + 18.0;
        let chip =
            egui::Rect::from_min_size(egui::pos2(x, row.center().y - 10.0), egui::vec2(w, 20.0));
        painter.rect_filled(chip, egui::CornerRadius::same(10), pal.pill);
        painter.rect_stroke(
            chip,
            egui::CornerRadius::same(10),
            egui::Stroke::new(1.0, pal.pill_line),
            egui::StrokeKind::Inside,
        );
        painter.galley(
            egui::pos2(
                chip.center().x - g.size().x * 0.5,
                chip.center().y - g.size().y * 0.5,
            ),
            g,
            pal.ink_soft,
        );
        x += w + 6.0;
    }
}

fn video_source_kind(src: &crate::video::VideoSource) -> &'static str {
    match src {
        crate::video::VideoSource::Bv { .. } | crate::video::VideoSource::Av { .. } => "投稿视频",
        crate::video::VideoSource::Ep { .. } => "番剧单集",
        crate::video::VideoSource::Ss { .. } => "番剧季度",
    }
}

fn video_source_title(src: &crate::video::VideoSource) -> String {
    match src {
        crate::video::VideoSource::Bv { bvid, page } if *page > 1 => format!("{bvid} · P{page}"),
        crate::video::VideoSource::Av { aid, page } if *page > 1 => format!("av{aid} · P{page}"),
        other => other.id(),
    }
}

/// 状态条只有一行：过长的错误说明做截断，避免撑破卡片。
fn shorten_error(err: &str) -> String {
    const MAX_CHARS: usize = 33;
    if err.chars().count() <= MAX_CHARS {
        return err.to_string();
    }
    let mut s: String = err.chars().take(MAX_CHARS - 1).collect();
    s.push('…');
    s
}

fn video_button_width(painter: &egui::Painter, label: &str) -> f32 {
    let g = painter.layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(12.5),
        Color32::WHITE,
    );
    // 左右各 18px 内边距。
    g.size().x + 36.0
}

/// 按钮悬停上浮 1px、按下缩小 4% 的反馈。
fn video_button_feedback_rect(rect: egui::Rect, resp: &egui::Response) -> egui::Rect {
    if resp.is_pointer_button_down_on() {
        egui::Rect::from_center_size(rect.center(), rect.size() * 0.96)
    } else if resp.hovered() {
        rect.translate(egui::vec2(0.0, -1.0))
    } else {
        rect
    }
}

/// 链接 / 本地路径输入框：右端内嵌「选择文件」按钮。返回（输入框响应, 是否点了选择）。
fn attachment_path_field(
    ui: &mut egui::Ui,
    pal: &ImPalette,
    label: &str,
    value: &mut String,
    hint: &str,
) -> (egui::Response, bool) {
    let (label_rect, _) =
        ui.allocate_exact_size(egui::vec2(ATTACH_BODY_W, 16.0), egui::Sense::hover());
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
    ui.add_space(7.0);
    let field = ui
        .allocate_exact_size(
            egui::vec2(ATTACH_BODY_W, VIDEO_FIELD_H),
            egui::Sense::hover(),
        )
        .0;
    let painter = ui.painter().clone();
    painter.rect_filled(field, egui::CornerRadius::same(12), pal.pill);
    painter.rect_stroke(
        field,
        egui::CornerRadius::same(12),
        egui::Stroke::new(1.0, pal.pill_line),
        egui::StrokeKind::Inside,
    );
    let _ = toolbar_reference_icons::paint_reference_icon(
        &painter,
        egui::Rect::from_center_size(
            egui::pos2(field.left() + 21.0, field.center().y),
            egui::vec2(15.0, 15.0),
        ),
        pal.muted,
        "ref_link",
    );

    // 输入框右端的「选择文件」小按钮：与输入框同一高度体系内嵌，不另起一行。
    let pick_w = 82.0;
    let pick_rect = egui::Rect::from_min_size(
        egui::pos2(field.right() - 6.0 - pick_w, field.center().y - 15.0),
        egui::vec2(pick_w, 30.0),
    );
    let pick_resp = ui
        .interact(
            pick_rect,
            ui.make_persistent_id("attachment_dialog_pick"),
            egui::Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let pick_hover = pick_resp.hovered() && !pick_resp.is_pointer_button_down_on();
    let pick_press = pick_resp.is_pointer_button_down_on();
    let pick_draw = if pick_press {
        egui::Rect::from_center_size(pick_rect.center(), pick_rect.size() * 0.96)
    } else {
        pick_rect
    };
    let pick_fg = if pick_hover || pick_press {
        pal.primary
    } else {
        pal.ink_soft
    };
    painter.rect_filled(
        pick_draw,
        egui::CornerRadius::same(9),
        if pick_hover || pick_press {
            pal.rgba(pal.primary, if pick_press { 32 } else { 22 })
        } else {
            pal.hover_bg
        },
    );
    painter.rect_stroke(
        pick_draw,
        egui::CornerRadius::same(9),
        egui::Stroke::new(
            1.0,
            if pick_hover || pick_press {
                pal.primary
            } else {
                pal.pill_line
            },
        ),
        egui::StrokeKind::Inside,
    );
    let _ = toolbar_reference_icons::paint_reference_icon(
        &painter,
        egui::Rect::from_center_size(
            egui::pos2(pick_draw.left() + 17.0, pick_draw.center().y),
            egui::vec2(13.0, 13.0),
        ),
        pick_fg,
        "ref_file",
    );
    let pg = painter.layout_no_wrap(
        "选择文件".to_string(),
        egui::FontId::proportional(11.5),
        pick_fg,
    );
    painter.galley(
        egui::pos2(
            pick_draw.left() + 27.0,
            pick_draw.center().y - pg.size().y * 0.5,
        ),
        pg,
        pick_fg,
    );

    let input_rect = egui::Rect::from_min_max(
        egui::pos2(field.left() + 36.0, field.top()),
        egui::pos2(pick_rect.left() - 8.0, field.bottom()),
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
    let resp = child
        .add(
            egui::TextEdit::singleline(value)
                .id(ui.make_persistent_id("attachment_dialog_url"))
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::same(0))
                .desired_width(input_rect.width())
                .font(egui::FontId::proportional(13.0))
                .text_color(pal.ink)
                .hint_text(hint),
        )
        .on_hover_cursor(egui::CursorIcon::Text);
    if resp.has_focus() {
        painter.rect_stroke(
            field,
            egui::CornerRadius::same(12),
            egui::Stroke::new(1.0, pal.primary),
            egui::StrokeKind::Inside,
        );
        painter.rect_stroke(
            field.expand(2.0),
            egui::CornerRadius::same(14),
            egui::Stroke::new(4.0, pal.glow),
            egui::StrokeKind::Middle,
        );
    }
    (resp, pick_resp.clicked())
}

/// 显示名（可选）输入框：没有前置图标，圆角与上面的地址框保持一致。
fn attachment_name_field(
    ui: &mut egui::Ui,
    pal: &ImPalette,
    label: &str,
    value: &mut String,
    hint: &str,
) -> egui::Response {
    let (label_rect, _) =
        ui.allocate_exact_size(egui::vec2(ATTACH_BODY_W, 16.0), egui::Sense::hover());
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
    ui.add_space(7.0);
    let field = ui
        .allocate_exact_size(
            egui::vec2(ATTACH_BODY_W, VIDEO_FIELD_H),
            egui::Sense::hover(),
        )
        .0;
    let painter = ui.painter().clone();
    painter.rect_filled(field, egui::CornerRadius::same(12), pal.pill);
    painter.rect_stroke(
        field,
        egui::CornerRadius::same(12),
        egui::Stroke::new(1.0, pal.pill_line),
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
    let resp = child
        .add(
            egui::TextEdit::singleline(value)
                .id(ui.make_persistent_id("attachment_dialog_name"))
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::same(0))
                .desired_width(input_rect.width())
                .font(egui::FontId::proportional(13.0))
                .text_color(pal.ink)
                .hint_text(hint),
        )
        .on_hover_cursor(egui::CursorIcon::Text);
    if resp.has_focus() {
        painter.rect_stroke(
            field,
            egui::CornerRadius::same(12),
            egui::Stroke::new(1.0, pal.primary),
            egui::StrokeKind::Inside,
        );
        painter.rect_stroke(
            field.expand(2.0),
            egui::CornerRadius::same(14),
            egui::Stroke::new(4.0, pal.glow),
            egui::StrokeKind::Middle,
        );
    }
    resp
}

/// 附件识别状态条：已识别附件（类型 + 文件名 + 扩展名徽标）/ 空态提示 / 错误提示。
#[allow(clippy::too_many_arguments)]
fn attachment_status_strip(
    ui: &mut egui::Ui,
    pal: &ImPalette,
    kind: Option<crate::attachment::Kind>,
    display_name: &str,
    ext: &str,
    error: Option<&str>,
    empty: bool,
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ATTACH_BODY_W, 54.0), egui::Sense::hover());
    let painter = ui.painter();
    if let Some(err) = error {
        painter.rect_filled(rect, egui::CornerRadius::same(12), pal.rgba(pal.err, 18));
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(12),
            egui::Stroke::new(1.0, pal.rgba(pal.err, 86)),
            egui::StrokeKind::Inside,
        );
        let _ = toolbar_reference_icons::paint_reference_icon(
            painter,
            egui::Rect::from_center_size(
                egui::pos2(rect.left() + 23.0, rect.center().y),
                egui::vec2(16.0, 16.0),
            ),
            pal.err,
            "ref_alert",
        );
        let g = painter.layout_no_wrap(
            shorten_error(err),
            egui::FontId::proportional(12.0),
            pal.err,
        );
        painter.galley(
            egui::pos2(rect.left() + 40.0, rect.center().y - g.size().y * 0.5),
            g,
            pal.err,
        );
        return;
    }
    if let Some(kind) = kind {
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(12),
            pal.rgba(pal.primary, 16),
        );
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(12),
            egui::Stroke::new(1.0, pal.rgba(pal.primary, 54)),
            egui::StrokeKind::Inside,
        );
        let tile = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 10.0, rect.center().y - 15.0),
            egui::vec2(30.0, 30.0),
        );
        painter.rect_filled(tile, egui::CornerRadius::same(9), pal.rgba(pal.primary, 26));
        let _ = toolbar_reference_icons::paint_reference_icon(
            painter,
            egui::Rect::from_center_size(tile.center(), egui::vec2(16.0, 16.0)),
            pal.primary,
            "ref_file",
        );
        let top = painter.layout_no_wrap(
            format!("已识别 · {}", kind.describe()),
            egui::FontId::proportional(11.0),
            pal.muted,
        );
        painter.galley(
            egui::pos2(rect.left() + 50.0, rect.center().y - 19.0),
            top,
            pal.muted,
        );

        // 右侧扩展名徽标（长扩展名截断到 5 个字符）。
        let badge_text: String = ext.chars().take(5).collect();
        let bg = painter.layout_no_wrap(
            badge_text,
            egui::FontId::new(10.5, egui::FontFamily::Name("markd-bold".into())),
            pal.primary,
        );
        let pill_w = bg.size().x + 20.0;
        let pill = egui::Rect::from_min_size(
            egui::pos2(rect.right() - 12.0 - pill_w, rect.center().y - 11.0),
            egui::vec2(pill_w, 22.0),
        );
        painter.rect_filled(
            pill,
            egui::CornerRadius::same(11),
            pal.rgba(pal.primary, 24),
        );
        painter.galley(
            egui::pos2(
                pill.center().x - bg.size().x * 0.5,
                pill.center().y - bg.size().y * 0.5,
            ),
            bg,
            pal.primary,
        );

        let name_font = egui::FontId::new(13.0, egui::FontFamily::Name("markd-bold".into()));
        let max_w = (pill.left() - 10.0 - (rect.left() + 50.0)).max(40.0);
        let name_g = ellipsize_galley(painter, display_name, name_font, pal.ink, max_w);
        painter.galley(
            egui::pos2(rect.left() + 50.0, rect.center().y - 1.0),
            name_g,
            pal.ink,
        );
        return;
    }
    // 空态或地址还没带扩展名：中性提示盒。
    painter.rect_filled(rect, egui::CornerRadius::same(12), pal.pill);
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(12),
        egui::Stroke::new(1.0, pal.pill_line),
        egui::StrokeKind::Inside,
    );
    let _ = toolbar_reference_icons::paint_reference_icon(
        painter,
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 23.0, rect.center().y),
            egui::vec2(15.0, 15.0),
        ),
        pal.muted,
        "ref_file",
    );
    let msg = if empty {
        "支持 PDF、Word、Excel、PPT、电子书、压缩包等常见文件"
    } else {
        "地址需要带文件扩展名，例如 .pdf / .docx / .zip"
    };
    let g = painter.layout_no_wrap(
        msg.to_string(),
        egui::FontId::proportional(12.0),
        pal.ink_soft,
    );
    painter.galley(
        egui::pos2(rect.left() + 40.0, rect.center().y - g.size().y * 0.5),
        g,
        pal.ink_soft,
    );
}

/// 过长文件名按像素宽度裁切并追加省略号。
fn ellipsize_galley(
    painter: &egui::Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let full = painter.layout_no_wrap(text.to_string(), font.clone(), color);
    if full.size().x <= max_w {
        return full;
    }
    let mut chars: Vec<char> = text.chars().collect();
    loop {
        chars.pop();
        let mut candidate: String = chars.iter().collect();
        candidate.push('…');
        let g = painter.layout_no_wrap(candidate, font.clone(), color);
        if g.size().x <= max_w || chars.is_empty() {
            return g;
        }
    }
}

/// 取地址末段的扩展名并大写；没有扩展名时给通用 FILE 徽标。
fn attachment_ext(target: &str) -> String {
    let path = target.split(['?', '#']).next().unwrap_or(target);
    let last = path.rsplit(['/', '\\']).next().unwrap_or("");
    match last.rsplit_once('.') {
        Some((_, ext)) if !ext.is_empty() => ext.to_ascii_uppercase(),
        _ => "FILE".to_string(),
    }
}
