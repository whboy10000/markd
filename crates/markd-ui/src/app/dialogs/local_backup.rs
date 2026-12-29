//! 「本地备份设置」弹窗：按参考原型 `backup-center.html` 居中模态 1:1 还原，
//! 包含备份方式（自动 / 定时 / 关闭）、时间间隔、保存周期、手动立即备份。

use super::*;
use crate::app::dialogs::backup_center::paint_semibold_text;
use egui::{CornerRadius, FontId, Margin, Stroke};
use markd_core::workspace::BackupMode;

/// 本帧在弹窗里触发的动作，交给调用方落到应用状态（保存配置、清理旧版本、手动备份）。
#[derive(Default)]
pub(crate) struct LocalBackupAction {
    pub changed: bool,
    pub manual_backup: bool,
}

pub(crate) struct LocalBackupDialog {
    pub open: bool,
    hours: String,
    minutes: String,
    days: String,
    /// 手动备份后的简短反馈（底部浮层轻提示 + 链接悬停说明）。
    pub hint: String,
}

impl Default for LocalBackupDialog {
    fn default() -> Self {
        Self {
            open: false,
            hours: String::new(),
            minutes: String::new(),
            days: String::new(),
            hint: String::new(),
        }
    }
}

impl LocalBackupDialog {
    /// 打开弹窗时按当前配置同步输入框。
    pub(crate) fn open_with(&mut self, config: &Config) {
        self.open = true;
        self.hint.clear();
        self.sync(config);
    }

    pub(crate) fn close(&mut self) {
        self.open = false;
    }

    pub(crate) fn sync(&mut self, config: &Config) {
        let total = config.backup_interval_mins.min(719);
        self.hours = (total / 60).to_string();
        self.minutes = (total % 60).to_string();
        self.days = config.backup_retention_days.clamp(7, 120).to_string();
    }

    pub(crate) fn show(
        &mut self,
        ctx: &egui::Context,
        theme: &Theme,
        config: &mut Config,
    ) -> LocalBackupAction {
        if !self.open {
            return LocalBackupAction::default();
        }
        if self.hours.is_empty() && self.minutes.is_empty() && self.days.is_empty() {
            self.sync(config);
        }
        let mut action = LocalBackupAction::default();
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close();
            return action;
        }
        let dark = theme.kind.is_dark();
        let bg = if dark { rgb(0x2b2b2b) } else { rgb(0xffffff) };
        let input_bg = if dark { rgb(0x202020) } else { rgb(0xf5f6f8) };
        let input_border = if dark { rgb(0x3d3d3d) } else { rgb(0xdfe2e8) };
        let title_color = if dark { rgb(0xf2f2f2) } else { rgb(0x1f2329) };
        let text_main = if dark { rgb(0xe8e8e8) } else { rgb(0x1f2329) };
        let text_sub = if dark { rgb(0x8b8b8b) } else { rgb(0x8a919c) };
        let check_border = if dark { rgb(0x666666) } else { rgb(0xb5bcc6) };
        let dot_inactive = if dark { rgb(0x5a5a5a) } else { rgb(0xd0d5dd) };
        let blue = rgb(0x2b6ce6);
        let overlay_color = if dark {
            Color32::from_rgba_unmultiplied(0, 0, 0, 140)
        } else {
            Color32::from_rgba_unmultiplied(15, 20, 30, 89)
        };

        let screen = ctx.content_rect();
        let modal_w = 384.0f32.min(screen.width() - 32.0).max(280.0);
        let body_w = modal_w - 32.0;
        let desc_font = FontId::proportional(12.0);
        let body_left_rel = 16.0;
        let desc_wrap = (body_w - 30.0).max(80.0);
        let desc1_text = "文档修改后生成备份，智能调整备份频率，备份速度快且更节约存储空间。";
        let desc2_text = "文档修改后，按下方设置的时间间隔自动生成备份。";

        // 先测量文案换行后的高度，再决定模态框高度（与原型一致使用 1.55 行高）。
        let (desc1_h, desc2_h) = ctx.fonts_mut(|f| {
            let lh = 12.0 * 1.55;
            let job = |text: &str| {
                let mut j = egui::text::LayoutJob::default();
                j.wrap.max_width = desc_wrap;
                j.append(
                    text,
                    0.0,
                    egui::TextFormat {
                        font_id: desc_font.clone(),
                        color: text_sub,
                        line_height: Some(lh),
                        ..Default::default()
                    },
                );
                j
            };
            let g1 = f.layout_job(job(desc1_text));
            let g2 = f.layout_job(job(desc2_text));
            (g1.size().y, g2.size().y)
        });
        let section_title_h = 18.0;
        let modal_h = 36.0
            + 6.0
            + 6.0
            + section_title_h
            + 8.0
            + 22.0
            + 3.0
            + desc1_h
            + 8.0
            + 22.0
            + 3.0
            + desc2_h
            + 8.0
            - 2.0
            + 24.0
            + 8.0
            + 22.0
            + 16.0
            + section_title_h
            + 8.0
            + 24.0
            + 14.0;
        let modal_rect =
            egui::Rect::from_center_size(screen.center(), egui::vec2(modal_w, modal_h));

        egui::Area::new(egui::Id::unique("markd_local_backup_modal"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(ctx, |ui| {
                let p = ui.painter().clone();
                let (full_rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::hover());
                p.rect_filled(full_rect, 0.0, overlay_color);
                let overlay_resp = ui.interact(
                    full_rect,
                    ui.scope_id().with("local_backup_overlay"),
                    egui::Sense::click(),
                );
                let shadow = egui::epaint::Shadow {
                    offset: [0, 20],
                    blur: 56,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 115),
                };
                p.add(shadow.as_shape(modal_rect, CornerRadius::same(10)));
                p.rect_filled(modal_rect, 10.0, bg);

                // ---- 标题栏：红黄灰三点 + 居中标题 ----
                let bar_center_y = modal_rect.top() + 18.0;
                let red_center = egui::pos2(modal_rect.left() + 12.0 + 5.5, bar_center_y);
                let red_rect = egui::Rect::from_center_size(red_center, egui::vec2(18.0, 18.0));
                let red_resp = ui.interact(
                    red_rect,
                    ui.scope_id().with("local_backup_modal_close"),
                    egui::Sense::click(),
                );
                if red_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                p.circle_filled(red_center, 5.5, rgb(0xff5f57));
                p.circle_filled(
                    egui::pos2(red_center.x + 19.0, bar_center_y),
                    5.5,
                    rgb(0xfebc2e),
                );
                p.circle_filled(
                    egui::pos2(red_center.x + 38.0, bar_center_y),
                    5.5,
                    dot_inactive,
                );
                let title_galley = p.layout_no_wrap(
                    "本地备份设置".to_string(),
                    FontId::proportional(13.0),
                    title_color,
                );
                let title_pos = egui::pos2(
                    modal_rect.center().x - title_galley.size().x * 0.5,
                    bar_center_y - title_galley.size().y * 0.5,
                );
                paint_semibold_text(
                    &p,
                    title_pos,
                    "本地备份设置",
                    FontId::proportional(13.0),
                    title_color,
                );
                let mut open = self.open;
                if red_resp.clicked() {
                    open = false;
                }

                let mut mode = config.backup_mode;
                let mut y = modal_rect.top() + 36.0 + 6.0;
                let left = modal_rect.left() + body_left_rel;

                // ---- 备份方式 ----
                y += 6.0;
                paint_semibold_text(
                    &p,
                    egui::pos2(left, y),
                    "备份方式",
                    FontId::proportional(13.0),
                    title_color,
                );
                y += section_title_h + 8.0;

                // 自动备份
                let auto_clicked = radio_row_manual(
                    ui,
                    &p,
                    egui::Rect::from_min_size(egui::pos2(left, y), egui::vec2(body_w, 22.0)),
                    mode == BackupMode::Auto,
                    "自动备份",
                    check_border,
                    text_main,
                    blue,
                    ui.scope_id().with("local_backup_mode_auto"),
                );
                if auto_clicked {
                    mode = BackupMode::Auto;
                }
                y += 22.0 + 3.0;
                let desc1 = layout_desc(&p, desc1_text, desc_font.clone(), text_sub, desc_wrap);
                p.galley(egui::pos2(left + 30.0, y), desc1.clone(), text_sub);
                y += desc1.size().y + 8.0;

                // 定时备份
                let timed_clicked = radio_row_manual(
                    ui,
                    &p,
                    egui::Rect::from_min_size(egui::pos2(left, y), egui::vec2(body_w, 22.0)),
                    mode == BackupMode::Timed,
                    "定时备份",
                    check_border,
                    text_main,
                    blue,
                    ui.scope_id().with("local_backup_mode_timed"),
                );
                if timed_clicked {
                    mode = BackupMode::Timed;
                }
                y += 22.0 + 3.0;
                let desc2 = layout_desc(&p, desc2_text, desc_font.clone(), text_sub, desc_wrap);
                p.galley(egui::pos2(left + 30.0, y), desc2.clone(), text_sub);
                y += desc2.size().y + 8.0;

                // 时间间隔行（定时备份禁用时整体 55% 透明度）
                let timed_enabled = mode == BackupMode::Timed;
                let row_y = y - 2.0;
                let row_alpha = if timed_enabled { 1.0 } else { 0.55 };
                let dim_color = text_sub.gamma_multiply(row_alpha);
                let mut x = left + 30.0;
                p.text(
                    egui::pos2(x, row_y + 12.0),
                    egui::Align2::LEFT_CENTER,
                    "时间间隔",
                    FontId::proportional(12.0),
                    dim_color,
                );
                x += 12.0 * 4.0 + 6.0;
                let hours_rect =
                    egui::Rect::from_min_size(egui::pos2(x, row_y), egui::vec2(48.0, 24.0));
                let hours_resp = if timed_enabled {
                    Some(number_input(
                        ui,
                        &p,
                        hours_rect,
                        ui.scope_id().with("local_backup_hours"),
                        &mut self.hours,
                        input_bg,
                        input_border,
                        text_main,
                        blue,
                    ))
                } else {
                    paint_disabled_value(
                        &p,
                        hours_rect,
                        &self.hours,
                        input_bg,
                        input_border,
                        text_main.gamma_multiply(0.7),
                    );
                    None
                };
                x += 48.0 + 6.0;
                p.text(
                    egui::pos2(x, row_y + 12.0),
                    egui::Align2::LEFT_CENTER,
                    "小时",
                    FontId::proportional(12.0),
                    dim_color,
                );
                x += 12.0 * 2.0 + 6.0;
                let minutes_rect =
                    egui::Rect::from_min_size(egui::pos2(x, row_y), egui::vec2(48.0, 24.0));
                let minutes_resp = if timed_enabled {
                    Some(number_input(
                        ui,
                        &p,
                        minutes_rect,
                        ui.scope_id().with("local_backup_minutes"),
                        &mut self.minutes,
                        input_bg,
                        input_border,
                        text_main,
                        blue,
                    ))
                } else {
                    paint_disabled_value(
                        &p,
                        minutes_rect,
                        &self.minutes,
                        input_bg,
                        input_border,
                        text_main.gamma_multiply(0.7),
                    );
                    None
                };
                x += 48.0 + 6.0;
                p.text(
                    egui::pos2(x, row_y + 12.0),
                    egui::Align2::LEFT_CENTER,
                    "分钟（小于12小时）",
                    FontId::proportional(12.0),
                    dim_color,
                );
                if timed_enabled
                    && let (Some(h_resp), Some(m_resp)) =
                        (hours_resp.as_ref(), minutes_resp.as_ref())
                {
                    let h_edited = normalize_hours_field(&mut self.hours, h_resp.changed());
                    let m_edited = normalize_minutes_field(&mut self.minutes, m_resp.changed());
                    if h_resp.lost_focus() {
                        self.hours = self
                            .hours
                            .trim()
                            .parse::<u64>()
                            .unwrap_or(0)
                            .min(11)
                            .to_string();
                    }
                    if m_resp.lost_focus() {
                        self.minutes = self
                            .minutes
                            .trim()
                            .parse::<u64>()
                            .unwrap_or(0)
                            .min(59)
                            .to_string();
                    }
                    if h_edited || m_edited || h_resp.lost_focus() || m_resp.lost_focus() {
                        let h = self.hours.trim().parse::<u64>().unwrap_or(0).min(11);
                        let m = self.minutes.trim().parse::<u64>().unwrap_or(0).min(59);
                        let raw_total = h * 60 + m;
                        let total = raw_total.clamp(1, 719);
                        if raw_total == 0 {
                            self.minutes = "1".to_string();
                        }
                        if config.backup_interval_mins != total {
                            config.backup_interval_mins = total;
                            action.changed = true;
                        }
                    }
                }
                y = row_y + 24.0 + 8.0;

                // 关闭备份
                let off_clicked = radio_row_manual(
                    ui,
                    &p,
                    egui::Rect::from_min_size(egui::pos2(left, y), egui::vec2(body_w, 22.0)),
                    mode == BackupMode::Off,
                    "关闭备份",
                    check_border,
                    text_main,
                    blue,
                    ui.scope_id().with("local_backup_mode_off"),
                );
                if off_clicked {
                    mode = BackupMode::Off;
                }
                if mode != config.backup_mode {
                    config.backup_mode = mode;
                    if mode == BackupMode::Timed && config.backup_interval_mins == 0 {
                        config.backup_interval_mins = 5;
                        self.hours = "0".to_string();
                        self.minutes = "5".to_string();
                    }
                    action.changed = true;
                }
                y += 22.0 + 16.0;

                // ---- 保存周期 ----
                paint_semibold_text(
                    &p,
                    egui::pos2(left, y),
                    "保存周期",
                    FontId::proportional(13.0),
                    title_color,
                );
                y += section_title_h + 8.0;
                let mut sx = left;
                p.text(
                    egui::pos2(sx, y + 12.0),
                    egui::Align2::LEFT_CENTER,
                    "仅保存最近",
                    FontId::proportional(12.0),
                    text_main,
                );
                sx += 12.0 * 5.0 + 6.0;
                let days_rect =
                    egui::Rect::from_min_size(egui::pos2(sx, y), egui::vec2(62.0, 24.0));
                let d_resp = number_input(
                    ui,
                    &p,
                    days_rect,
                    ui.scope_id().with("local_backup_days"),
                    &mut self.days,
                    input_bg,
                    input_border,
                    text_main,
                    blue,
                );
                sx += 62.0 + 6.0;
                p.text(
                    egui::pos2(sx, y + 12.0),
                    egui::Align2::LEFT_CENTER,
                    "天（范围7~120）",
                    FontId::proportional(12.0),
                    text_main,
                );
                if d_resp.changed() {
                    if let Ok(v) = self.days.trim().parse::<u64>()
                        && (7..=120).contains(&v)
                        && config.backup_retention_days != v
                    {
                        config.backup_retention_days = v;
                        action.changed = true;
                    }
                }
                if d_resp.lost_focus() {
                    let v = self.days.trim().parse::<u64>().unwrap_or(90).clamp(7, 120);
                    self.days = v.to_string();
                    if config.backup_retention_days != v {
                        config.backup_retention_days = v;
                        action.changed = true;
                    }
                }

                // 手动立即备份：保留为右下角蓝色文字链接，不改变原型弹窗高度。
                let manual_text = "立即备份";
                let manual_w = p
                    .layout_no_wrap(
                        manual_text.to_string(),
                        FontId::proportional(12.0),
                        blue,
                    )
                    .size()
                    .x;
                let manual_rect = egui::Rect::from_min_max(
                    egui::pos2(modal_rect.right() - body_left_rel - manual_w, y + 2.0),
                    egui::pos2(modal_rect.right() - body_left_rel, y + 22.0),
                );
                let manual_resp = ui.interact(
                    manual_rect,
                    ui.scope_id().with("local_backup_manual"),
                    egui::Sense::click(),
                );
                if manual_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    p.line_segment(
                        [
                            egui::pos2(manual_rect.left(), y + 19.0),
                            egui::pos2(manual_rect.right(), y + 19.0),
                        ],
                        Stroke::new(1.0, blue),
                    );
                }
                p.text(
                    egui::pos2(manual_rect.left(), y + 12.0),
                    egui::Align2::LEFT_CENTER,
                    manual_text,
                    FontId::proportional(12.0),
                    blue,
                );
                if manual_resp.clicked() {
                    action.manual_backup = true;
                }

                if overlay_resp.clicked()
                    && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
                    && !modal_rect.contains(pos)
                {
                    open = false;
                }
                self.open = open;
            });
        action
    }
}

fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb(
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
    )
}

fn layout_desc(
    p: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    wrap_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = wrap_width;
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: font,
            color,
            line_height: Some(12.0 * 1.55),
            ..Default::default()
        },
    );
    p.layout_job(job)
}

#[allow(clippy::too_many_arguments)]
fn radio_row_manual(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: egui::Rect,
    selected: bool,
    label: &str,
    check_border: Color32,
    text_color: Color32,
    blue: Color32,
    id: egui::Id,
) -> bool {
    let resp = ui.interact(rect, id, egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let c = egui::pos2(rect.left() + 7.0, rect.center().y);
    p.circle_stroke(
        c,
        6.25,
        Stroke::new(1.5, if selected { blue } else { check_border }),
    );
    if selected {
        p.circle_filled(c, 3.0, blue);
    }
    p.text(
        egui::pos2(rect.left() + 14.0 + 8.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.0),
        text_color,
    );
    resp.clicked()
}

#[allow(clippy::too_many_arguments)]
fn number_input(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: egui::Rect,
    id: egui::Id,
    value: &mut String,
    bg: Color32,
    border: Color32,
    text_color: Color32,
    blue: Color32,
) -> egui::Response {
    p.rect_filled(rect, 4.0, bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let edit_rect = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 7.0, rect.top() + 2.0),
        egui::pos2(rect.right() - 5.0, rect.bottom() - 2.0),
    );
    let resp = ui.put(
        edit_rect,
        egui::TextEdit::singleline(value)
            .id(id)
            .font(FontId::proportional(12.0))
            .text_color(text_color)
            .margin(Margin::symmetric(0, 0))
            .align(egui::Align2::LEFT_CENTER)
            .frame(egui::Frame::NONE),
    );
    if resp.has_focus() {
        p.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0, blue),
            egui::StrokeKind::Inside,
        );
    }
    if resp.hovered() && !resp.has_focus() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
    resp
}

fn paint_disabled_value(
    p: &egui::Painter,
    rect: egui::Rect,
    value: &str,
    bg: Color32,
    border: Color32,
    text_color: Color32,
) {
    p.rect_filled(rect, 4.0, bg.gamma_multiply(0.7));
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, border.gamma_multiply(0.7)),
        egui::StrokeKind::Inside,
    );
    p.text(
        egui::pos2(rect.left() + 7.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        value,
        FontId::proportional(12.0),
        text_color,
    );
}

fn normalize_hours_field(buf: &mut String, changed: bool) -> bool {
    if !changed {
        return false;
    }
    let digits: String = buf.chars().filter(|c| c.is_ascii_digit()).take(2).collect();
    *buf = digits;
    true
}

fn normalize_minutes_field(buf: &mut String, changed: bool) -> bool {
    if !changed {
        return false;
    }
    let digits: String = buf.chars().filter(|c| c.is_ascii_digit()).take(2).collect();
    *buf = digits;
    true
}

impl MarkdApp {
    /// 每帧绘制「本地备份设置」居中模态，并把用户改动落到配置/版本库。
    pub(super) fn show_local_backup_settings_dialog(&mut self, ctx: &egui::Context) {
        if !self.local_backup_settings.open {
            return;
        }
        let action = self
            .local_backup_settings
            .show(ctx, &self.theme, &mut self.config);
        if action.manual_backup {
            self.manual_local_backup(ctx);
        }
        if action.changed {
            self.config.backup_retention_days = self.config.backup_retention_days.clamp(7, 120);
            self.config.backup_interval_mins = self.config.backup_interval_mins.min(719);
            #[cfg(not(test))]
            self.config.save();
            // 切换方式/周期后从当前时刻重新计时，并立即按新周期清理过期版本。
            let now = now_secs();
            self.last_backup = now;
            self.backup_seen_rev = self.doc.rev;
            self.backup_pending_at = if self.config.backup_mode
                == markd_core::workspace::BackupMode::Auto
                && self.doc.path.is_some()
            {
                // 切到自动备份时，当前文档若有尚未备份的修改，也在静止窗口后补一份版本。
                now
            } else {
                0
            };
            self.backup
                .prune_old_versions(self.config.backup_retention_days as u32);
            ctx.request_repaint();
        }
    }

    /// 手动立即备份当前文档（不受自动备份关闭影响）。
    pub(crate) fn manual_local_backup(&mut self, ctx: &egui::Context) {
        let Some(path) = self.doc.path.clone() else {
            let hint = "当前文档尚未保存，请先保存后再手动备份".to_string();
            self.local_backup_settings.hint = hint.clone();
            self.notify(ctx, hint);
            ctx.request_repaint();
            return;
        };
        let content = self.doc.source();
        match self.backup.manual_backup(&path, &content) {
            Ok(true) => {
                let n = now_secs();
                self.last_backup = n;
                self.backup_last_auto_at = n;
                self.backup_pending_at = 0;
                self.backup_seen_rev = self.doc.rev;
                let hint = "已手动备份当前文档".to_string();
                self.local_backup_settings.hint = hint.clone();
                self.notify(ctx, hint);
            }
            Ok(false) => {
                let hint = "内容未变化，已是最新备份".to_string();
                self.local_backup_settings.hint = hint.clone();
                self.notify(ctx, hint);
            }
            Err(e) => {
                self.local_backup_settings.hint = format!("备份失败：{e}");
                self.notify(ctx, format!("手动备份失败：{e}"));
            }
        }
        self.backup
            .prune_old_versions(self.config.backup_retention_days as u32);
        ctx.request_repaint();
    }
}