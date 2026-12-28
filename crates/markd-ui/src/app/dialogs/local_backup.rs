//! 状态栏「本地备份」设置弹窗：备份方式（自动 / 定时 / 关闭）、定时时间间隔、
//! 保存周期（7–120 天）以及手动立即备份。

use super::*;
use egui::{CornerRadius, Margin, Stroke};
use markd_core::workspace::BackupMode;

/// 本帧在弹窗里触发的动作，交给调用方落到应用状态（保存配置、清理旧版本、手动备份）。
#[derive(Default)]
pub(crate) struct LocalBackupAction {
    pub changed: bool,
    pub manual_backup: bool,
}

pub(crate) struct LocalBackupDialog {
    pub open: bool,
    /// 状态栏「本地备份」胶囊的矩形：轻弹窗贴在它正上方弹出（每帧刷新）。
    anchor: Option<egui::Rect>,
    /// 上一帧轻弹窗卡片矩形，用于点击外部关闭。
    popup_rect: Option<egui::Rect>,
    hours: String,
    minutes: String,
    days: String,
    /// 手动备份后的简短反馈（弹窗底部显示）。
    pub hint: String,
}

impl Default for LocalBackupDialog {
    fn default() -> Self {
        Self {
            open: false,
            anchor: None,
            popup_rect: None,
            hours: String::new(),
            minutes: String::new(),
            days: String::new(),
            hint: String::new(),
        }
    }
}

impl LocalBackupDialog {
    /// 打开轻弹窗时按当前配置同步输入框。
    pub(crate) fn open_with(&mut self, config: &Config) {
        self.open = true;
        self.popup_rect = None;
        self.hint.clear();
        self.sync(config);
    }

    pub(crate) fn toggle_with(&mut self, config: &Config, anchor: egui::Rect) {
        if self.open {
            self.close();
        } else {
            self.anchor = Some(anchor);
            self.open_with(config);
        }
    }

    pub(crate) fn close(&mut self) {
        self.open = false;
        self.popup_rect = None;
    }

    /// 状态栏每帧把胶囊位置交给轻弹窗，窗口移动/缩放时跟随。
    pub(crate) fn set_anchor(&mut self, rect: egui::Rect) {
        self.anchor = Some(rect);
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
        let pointer_clicked_outside = ctx.input(|i| {
            i.pointer.any_click()
                && i.pointer.interact_pos().is_some_and(|pos| {
                    !self.anchor.is_some_and(|r| r.contains(pos))
                        && !self.popup_rect.is_some_and(|r| r.contains(pos))
                })
        });
        if pointer_clicked_outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close();
            return action;
        }
        let dark = theme.kind.is_dark();
        let bg = theme.bg;
        let border = theme.border;
        let text = theme.text;
        let dim = theme.dim;
        let accent = theme.accent;
        let input_bg = if dark {
            Color32::from_rgb(50, 50, 54)
        } else {
            Color32::from_rgb(244, 244, 247)
        };
        let input_border = if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 22)
        } else {
            Color32::from_rgba_unmultiplied(0, 0, 0, 22)
        };
        let shadow = if dark {
            Color32::from_rgba_unmultiplied(0, 0, 0, 120)
        } else {
            Color32::from_rgba_unmultiplied(25, 35, 80, 38)
        };
        let frame = egui::Frame::new()
            .fill(bg)
            .stroke(Stroke::new(1.0, border))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(0))
            .shadow(egui::epaint::Shadow {
                offset: [0, 8],
                blur: 22,
                spread: 0,
                color: shadow,
            });
        const POPUP_W: f32 = 420.0;
        let screen = ctx.content_rect();
        let anchor = self.anchor.unwrap_or_else(|| {
            egui::Rect::from_min_size(
                egui::pos2(screen.center().x - 40.0, screen.bottom() - 34.0),
                egui::vec2(80.0, 24.0),
            )
        });
        let t = ctx
            .animate_bool_with_time(
                egui::Id::unique("markd_local_backup_popup_anim"),
                true,
                0.18,
            )
            .clamp(0.0, 1.0);
        if t < 0.999 {
            ctx.request_repaint();
        }
        let min_cx = screen.left() + 8.0 + POPUP_W * 0.5;
        let max_cx = (screen.right() - 8.0 - POPUP_W * 0.5).max(min_cx);
        let cx = anchor.center().x.clamp(min_cx, max_cx);
        let final_y = anchor.top() - 8.0;
        let draw_pos = egui::pos2(cx, final_y + (1.0 - t) * 10.0);
        let mut open = self.open;
        let mut popup_rect = egui::Rect::NOTHING;
        egui::Area::new(egui::Id::unique("markd_local_backup_popup"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(draw_pos)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_opacity(0.25 + 0.75 * t);
                let inner = frame.show(ui, |ui| {
                    ui.set_width(420.0);
                    ui.style_mut().interaction.selectable_labels = false;
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    ui.visuals_mut().override_text_color = Some(text);
                    ui.visuals_mut().extreme_bg_color = input_bg;
                    ui.visuals_mut().selection.bg_fill =
                        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 90);
                    ui.visuals_mut().selection.stroke = Stroke::new(1.0, accent);

                    // ---- 标题栏：轻弹窗样式，左对齐标题 + 右侧关闭按钮 ----
                    egui::Frame::new()
                        .inner_margin(Margin {
                            left: 16,
                            right: 12,
                            top: 0,
                            bottom: 0,
                        })
                        .show(ui, |ui| {
                            let (bar, _) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 38.0),
                                egui::Sense::hover(),
                            );
                            let cy = bar.center().y;
                            let close_rect = egui::Rect::from_center_size(
                                egui::pos2(bar.right() - 12.0, cy),
                                egui::vec2(24.0, 24.0),
                            );
                            let close = ui.interact(
                                close_rect,
                                ui.make_persistent_id("local_backup_close"),
                                egui::Sense::click(),
                            );
                            if close.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let p = ui.painter();
                            if close.hovered() {
                                let hover_bg = if dark {
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 20)
                                } else {
                                    Color32::from_rgba_unmultiplied(0, 0, 0, 10)
                                };
                                p.rect_filled(close_rect, 6.0, hover_bg);
                            }
                            let title = p.layout_no_wrap(
                                "本地备份设置".to_string(),
                                egui::FontId::proportional(13.0),
                                text,
                            );
                            p.galley(
                                egui::pos2(bar.left(), cy - title.size().y * 0.5),
                                title,
                                text,
                            );
                            p.text(
                                close_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "×",
                                egui::FontId::proportional(16.0),
                                if close.hovered() { text } else { dim },
                            );
                            if close.clicked() {
                                open = false;
                            }
                        });
                    // 标题栏下细分隔线
                    let (line, _) =
                        ui.allocate_exact_size(egui::vec2(420.0, 1.0), egui::Sense::hover());
                    ui.painter().line_segment(
                        [line.left_top(), line.right_top()],
                        Stroke::new(1.0, border),
                    );

                    // ---- 内容区 ----
                    egui::Frame::new()
                    .inner_margin(Margin {
                        left: 18,
                        right: 18,
                        top: 14,
                        bottom: 14,
                    })
                    .show(ui, |ui| {
                        ui.style_mut().interaction.selectable_labels = false;
                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                        ui.label(RichText::new("备份方式").size(13.5).strong().color(text));
                        ui.add_space(8.0);

                        let mut mode = config.backup_mode;
                        if radio_row(ui, theme, mode == BackupMode::Auto, "自动备份") {
                            mode = BackupMode::Auto;
                        }
                        ui.add_space(1.0);
                        desc_row(
                            ui,
                            "文档修改后生成备份，智能调整备份频率，备份速度快且更节约存储空间。",
                            dim,
                        );
                        ui.add_space(8.0);

                        if radio_row(ui, theme, mode == BackupMode::Timed, "定时备份") {
                            mode = BackupMode::Timed;
                        }
                        ui.add_space(1.0);
                        desc_row(ui, "文档修改后，按下方设置的时间间隔自动生成备份。", dim);
                        ui.add_space(5.0);
                        let timed_enabled = mode == BackupMode::Timed;
                        ui.horizontal(|ui| {
                            ui.add_space(25.0);
                            ui.label(RichText::new("时间间隔").size(12.2).color(dim));
                            ui.add_space(10.0);
                            ui.add_enabled_ui(timed_enabled, |ui| {
                                let h_resp = num_box(
                                    ui,
                                    "local_backup_hours",
                                    &mut self.hours,
                                    48.0,
                                    input_bg,
                                    input_border,
                                    if timed_enabled { text } else { dim },
                                    13.0,
                                );
                                ui.add_space(6.0);
                                ui.label(RichText::new("小时").size(12.2).color(
                                    if timed_enabled {
                                        dim
                                    } else {
                                        dim.gamma_multiply(0.7)
                                    },
                                ));
                                ui.add_space(8.0);
                                let m_resp = num_box(
                                    ui,
                                    "local_backup_minutes",
                                    &mut self.minutes,
                                    48.0,
                                    input_bg,
                                    input_border,
                                    if timed_enabled { text } else { dim },
                                    13.0,
                                );
                                ui.add_space(6.0);
                                ui.label(RichText::new("分钟（小于12小时）").size(12.2).color(dim));
                                if timed_enabled {
                                    let h_edited =
                                        normalize_hours_field(&mut self.hours, h_resp.changed());
                                    let m_edited = normalize_minutes_field(
                                        &mut self.minutes,
                                        m_resp.changed(),
                                    );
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
                                    if h_edited
                                        || m_edited
                                        || h_resp.lost_focus()
                                        || m_resp.lost_focus()
                                    {
                                        let h =
                                            self.hours.trim().parse::<u64>().unwrap_or(0).min(11);
                                        let m =
                                            self.minutes.trim().parse::<u64>().unwrap_or(0).min(59);
                                        // 定时备份至少间隔 1 分钟；要停用备份请选「关闭备份」，避免 0 分钟静默不工作。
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
                            });
                        });
                        ui.add_space(8.0);

                        if radio_row(ui, theme, mode == BackupMode::Off, "关闭备份") {
                            mode = BackupMode::Off;
                        }
                        if mode != config.backup_mode {
                            config.backup_mode = mode;
                            // 从「关闭备份」切到「定时备份」时，旧配置可能是 0 分钟；给一个可用默认值，
                            // 否则定时备份会静默失效。
                            if mode == BackupMode::Timed && config.backup_interval_mins == 0 {
                                config.backup_interval_mins = 5;
                                self.hours = "0".to_string();
                                self.minutes = "5".to_string();
                            }
                            action.changed = true;
                        }
                        ui.add_space(12.0);

                        ui.label(RichText::new("保存周期").size(13.5).strong().color(text));
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("仅保存最近").size(12.8).color(text));
                            ui.add_space(8.0);
                            let d_resp = num_box(
                                ui,
                                "local_backup_days",
                                &mut self.days,
                                58.0,
                                input_bg,
                                input_border,
                                text,
                                13.0,
                            );
                            ui.add_space(6.0);
                            ui.label(RichText::new("天").size(12.8).color(text));
                            ui.add_space(7.0);
                            if d_resp.changed() {
                                let cleaned = self.days.trim().parse::<u64>();
                                if let Ok(v) = cleaned {
                                    if (7..=120).contains(&v) && config.backup_retention_days != v {
                                        config.backup_retention_days = v;
                                        action.changed = true;
                                    }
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
                            ui.label(RichText::new("（范围7–120）").size(12.2).color(dim));
                        });
                        ui.add_space(12.0);
                        // 分隔线 + 手动备份
                        let (sep, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 1.0),
                            egui::Sense::hover(),
                        );
                        ui.painter().line_segment(
                            [sep.left_top(), sep.right_top()],
                            Stroke::new(1.0, border),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let hint = if self.hint.is_empty() {
                                "手动备份：立即把当前文档记为本地版本".to_string()
                            } else {
                                self.hint.clone()
                            };
                            let hint_color = if self.hint.is_empty() { dim } else { text };
                            ui.label(RichText::new(hint).size(11.8).color(hint_color));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if action_button(ui, theme, "立即备份", input_bg, input_border)
                                    {
                                        action.manual_backup = true;
                                    }
                                },
                            );
                        });
                    });
                });
                popup_rect = inner.response.rect;
            });
        self.popup_rect = Some(popup_rect);
        self.open = open;
        action
    }
}

fn desc_row(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.add_space(25.0);
        ui.add(
            egui::Label::new(RichText::new(text).size(12.0).color(color))
                .wrap_mode(egui::TextWrapMode::Wrap),
        );
    });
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

#[allow(clippy::too_many_arguments)]
fn num_box(
    ui: &mut egui::Ui,
    id: &str,
    value: &mut String,
    width: f32,
    bg: Color32,
    border: Color32,
    text: Color32,
    size: f32,
) -> egui::Response {
    let resp = egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(value)
                    .id(ui.make_persistent_id(id))
                    .desired_width(width)
                    .font(egui::FontId::proportional(size))
                    .text_color(text)
                    .align(egui::Align2::CENTER_CENTER)
                    .margin(Margin::symmetric(8, 5))
                    .frame(egui::Frame::NONE),
            )
        })
        .inner;
    if resp.has_focus() {
        ui.painter().rect_stroke(
            resp.rect,
            CornerRadius::same(6),
            Stroke::new(1.0, ui.visuals().selection.stroke.color),
            egui::StrokeKind::Inside,
        );
    }
    if resp.hovered() && !resp.has_focus() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
    resp
}

fn radio_row(ui: &mut egui::Ui, theme: &Theme, selected: bool, label: &str) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 24.0), egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter();
    let c = egui::pos2(rect.left() + 8.0, rect.center().y);
    if selected {
        p.circle_filled(c, 7.0, theme.accent);
        p.circle_filled(c, 3.1, theme.bg);
    } else {
        p.circle_stroke(c, 6.2, Stroke::new(1.4, theme.dim.gamma_multiply(0.85)));
    }
    p.text(
        egui::pos2(rect.left() + 25.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(13.5),
        theme.text,
    );
    resp.clicked()
}

fn action_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    label: &str,
    bg: Color32,
    border: Color32,
) -> bool {
    let font = egui::FontId::proportional(12.5);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), theme.accent)
        .size()
        .x;
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(text_w + 26.0, 28.0), egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let r = if resp.hovered() {
        rect.translate(egui::vec2(0.0, -0.5))
    } else {
        rect
    };
    let fill = Color32::from_rgba_unmultiplied(
        theme.accent.r(),
        theme.accent.g(),
        theme.accent.b(),
        if resp.hovered() {
            if theme.kind.is_dark() { 46 } else { 30 }
        } else if theme.kind.is_dark() {
            30
        } else {
            18
        },
    );
    ui.painter().rect_filled(r, 8.0, fill);
    ui.painter().rect_stroke(
        r,
        CornerRadius::same(8),
        Stroke::new(1.0, theme.accent.gamma_multiply(0.45)),
        egui::StrokeKind::Inside,
    );
    let _ = (bg, border);
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        theme.accent,
    );
    resp.clicked()
}

impl MarkdApp {
    /// 每帧绘制状态栏「本地备份」设置弹窗，并把用户改动落到配置/版本库。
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
            // 用轻提示（底部浮层 + 状态栏）给出明确反馈，不能点了按钮像没反应一样。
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
