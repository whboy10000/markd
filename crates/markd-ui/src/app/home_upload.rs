//! 工作空间文件右键菜单与「上传到云服务器」弹窗。
//!
//! 下载过的文件会在 `home_ftp` 里记住来源服务器和远程目录；右键上传时优先回填
//! 这台服务器 + 上次下载的目录，同名文件通过 FTP `STOR` 直接覆盖。

use super::*;
use super::home::is_markdown_name;
use crate::remote::{FtpProfile, join_remote, normalize_remote};

const UPLOAD_GREEN: egui::Color32 = egui::Color32::from_rgb(16, 174, 96);
const UPLOAD_RED: egui::Color32 = egui::Color32::from_rgb(209, 73, 73);

#[derive(Clone)]
struct UploadCandidate {
    profile: FtpProfile,
    /// 选中这台服务器时默认填入的远程目录。
    default_dir: String,
}

pub(super) struct WorkspaceUploadDialog {
    open: bool,
    local: PathBuf,
    candidates: Vec<UploadCandidate>,
    selected: usize,
    password: String,
    remote_dir: String,
    error: Option<String>,
    started: bool,
}

impl Default for WorkspaceUploadDialog {
    fn default() -> Self {
        Self {
            open: false,
            local: PathBuf::new(),
            candidates: Vec::new(),
            selected: 0,
            password: String::new(),
            remote_dir: "/".to_string(),
            error: None,
            started: false,
        }
    }
}

#[cfg(test)]
impl WorkspaceUploadDialog {
    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    pub(super) fn candidate_hosts(&self) -> Vec<String> {
        self.candidates
            .iter()
            .map(|c| c.profile.host.clone())
            .collect()
    }

    pub(super) fn remote_dir(&self) -> &str {
        &self.remote_dir
    }

    pub(super) fn local_path(&self) -> &Path {
        &self.local
    }
}

enum WorkspaceMenuAction {
    Open,
    Upload,
    CopyPath,
}

fn size_label(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.1} KB", b / KB)
    } else if b < KB * KB * KB {
        format!("{:.1} MB", b / (KB * KB))
    } else {
        format!("{:.2} GB", b / (KB * KB * KB))
    }
}

impl MarkdApp {
    /// 工作空间目录树里右键某个文件/文件夹后弹出的菜单。
    pub(super) fn workspace_context_menu(&mut self, ctx: &egui::Context) {
        let Some((path, pos)) = self.workspace_ctx_menu.clone() else {
            return;
        };
        let theme = self.theme.clone();
        let is_file = path.is_file();
        let mut chosen: Option<WorkspaceMenuAction> = None;

        let area = egui::Area::new(egui::Id::unique("workspace_file_ctx_menu"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme.panel)
                    .stroke(egui::Stroke::new(1.0, theme.border))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(6, 6))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 2],
                        blur: 8,
                        spread: 0,
                        color: egui::Color32::from_black_alpha(28),
                    })
                    .show(ui, |ui| {
                        ui.set_min_width(176.0);
                        ui.style_mut().interaction.selectable_labels = false;
                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
                        let row = |ui: &mut egui::Ui, text: &str, accent: bool| -> bool {
                            let color = if accent {
                                UPLOAD_GREEN
                            } else {
                                theme.text
                            };
                            let resp = ui.add(
                                egui::Button::new(RichText::new(text).size(13.5).color(color))
                                    .frame(false)
                                    .min_size(egui::vec2(164.0, 28.0)),
                            );
                            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                        };
                        if is_file {
                            if row(ui, "打开", false) {
                                chosen = Some(WorkspaceMenuAction::Open);
                            }
                            if row(ui, "上传到云服务器", true) {
                                chosen = Some(WorkspaceMenuAction::Upload);
                            }
                            ui.separator();
                        }
                        if row(ui, "复制路径", false) {
                            chosen = Some(WorkspaceMenuAction::CopyPath);
                        }
                    });
            });

        let pointer = ctx.input(|i| i.pointer.interact_pos().unwrap_or(egui::Pos2::ZERO));
        let clicked_outside = ctx.input(|i| {
            i.pointer.primary_clicked() || i.pointer.secondary_clicked()
        }) && !area.response.rect.contains(pointer);
        let escaped = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if chosen.is_some() || clicked_outside || escaped {
            self.workspace_ctx_menu = None;
        }
        match chosen {
            Some(WorkspaceMenuAction::Open) => {
                if path.is_file() {
                    if is_markdown_name(
                        &path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default(),
                    ) {
                        self.open_file(path);
                    } else {
                        match super::tabs::open_with_default_app(&path) {
                            Ok(()) => self.status = format!("已打开 {}", path.display()),
                            Err(e) => self.status = format!("打开失败：{e}"),
                        }
                    }
                }
            }
            Some(WorkspaceMenuAction::Upload) => {
                self.open_workspace_upload_dialog(ctx, path);
            }
            Some(WorkspaceMenuAction::CopyPath) => {
                let text = path.display().to_string();
                ctx.copy_text(text.clone());
                self.workspace_ctx_menu = None;
                self.notify(ctx, format!("已复制路径：{text}"));
            }
            None => {}
        }
    }

    /// 右键「上传到云服务器」：准备服务器/目录候选，优先下载来源。
    pub(super) fn open_workspace_upload_dialog(&mut self, ctx: &egui::Context, local: PathBuf) {
        let origin = self.home_ftp.origin_for(&local);
        let connected = self.home_ftp.connected_profile();
        let cwd = self.home_ftp.current_ftp_dir();
        let saved = self.home_ftp.profiles_snapshot();

        let mut candidates: Vec<UploadCandidate> = Vec::new();
        let mut push = |profile: FtpProfile, default_dir: String| {
            if profile.host.trim().is_empty() {
                return;
            }
            if candidates.iter().any(|c| {
                c.profile
                    .same_endpoint(&profile.host, profile.port, &profile.username)
            }) {
                return;
            }
            candidates.push(UploadCandidate {
                profile,
                default_dir: normalize_remote(&default_dir),
            });
        };

        // 1. 之前下载它的服务器 + 目录（最高优先级）
        if let Some(o) = &origin {
            push(
                FtpProfile {
                    host: o.host.clone(),
                    port: o.port,
                    username: o.username.clone(),
                    initial_dir: o.remote_dir.clone(),
                },
                o.remote_dir.clone(),
            );
        }
        // 2. 当前已连接的 FTP 服务器，默认当前浏览目录
        if let Some(c) = &connected {
            push(c.clone(), cwd.clone());
        }
        // 3. 其它已保存的服务器，默认其初始目录
        for p in saved {
            let dir = if p.initial_dir.trim().is_empty() {
                "/".to_string()
            } else {
                p.initial_dir.clone()
            };
            push(p, dir);
        }

        let remote_dir = candidates
            .first()
            .map(|c| c.default_dir.clone())
            .unwrap_or_else(|| "/".to_string());
        self.workspace_ctx_menu = None;
        self.ctx_menu = None;
        self.workspace_upload_dialog = WorkspaceUploadDialog {
            open: true,
            local,
            candidates,
            selected: 0,
            password: String::new(),
            remote_dir,
            error: None,
            started: false,
        };
        ctx.request_repaint();
    }

    /// 渲染「上传到云服务器」弹窗；上传过程中显示进度，完成后自动关闭并提示。
    pub(super) fn workspace_upload_window(&mut self, ctx: &egui::Context) {
        if !self.workspace_upload_dialog.open {
            return;
        }
        let mut dlg = std::mem::take(&mut self.workspace_upload_dialog);

        if let Some(result) = self.home_ftp.take_workspace_upload_result() {
            match result {
                home_ftp::WorkspaceUploadResult::Done {
                    local,
                    remote,
                    server_label,
                    bytes,
                } => {
                    let name = local
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| remote.clone());
                    dlg.open = false;
                    dlg.started = false;
                    dlg.password.clear();
                    self.notify(
                        ctx,
                        format!(
                            "已上传并覆盖 {name} → {server_label} {remote}（{}）",
                            size_label(bytes)
                        ),
                    );
                }
                home_ftp::WorkspaceUploadResult::Failed(message) => {
                    dlg.started = false;
                    dlg.error = Some(message);
                }
            }
        }

        let active = self.home_ftp.workspace_upload_info();
        let connected = self.home_ftp.connected_profile();
        let theme = self.theme.clone();
        let icons = &mut self.icons;
        let busy = dlg.started;
        let file_name = dlg
            .local
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| dlg.local.display().to_string());
        let local_size = std::fs::metadata(&dlg.local).map(|m| m.len()).ok();
        let local_parent = dlg
            .local
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default();

        let mut window_open = dlg.open;
        let mut cancel = false;
        let mut do_upload = false;

        egui::Window::new("上传到云服务器")
            .open(&mut window_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(414.0);
                ui.style_mut().interaction.selectable_labels = false;

                // 本地文件卡片
                egui::Frame::new()
                    .fill(theme.panel)
                    .stroke(egui::Stroke::new(1.0, theme.border))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(390.0);
                        ui.horizontal(|ui| {
                            let (icon_rect, _) = ui.allocate_exact_size(
                                egui::vec2(30.0, 30.0),
                                egui::Sense::hover(),
                            );
                            icons.paint_ui(
                                ui,
                                icon_rect.shrink(2.0),
                                "arch:file-3-line",
                                24.0,
                                theme.accent,
                            );
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(&file_name)
                                        .size(15.0)
                                        .strong()
                                        .color(theme.text),
                                );
                                let meta = match local_size {
                                    Some(n) => format!(
                                        "{} · {}",
                                        size_label(n),
                                        local_parent
                                    ),
                                    None => local_parent.clone(),
                                };
                                ui.label(RichText::new(meta).size(12.0).color(theme.dim));
                            });
                        });
                    });
                ui.add_space(12.0);

                if busy {
                    let info = active.clone();
                    ui.label(
                        RichText::new(format!("正在上传 {file_name}…"))
                            .size(14.5)
                            .strong()
                            .color(theme.text),
                    );
                    ui.add_space(4.0);
                    if let Some(a) = &info {
                        ui.label(
                            RichText::new(format!(
                                "目标：{}  {}",
                                a.server_label, a.remote
                            ))
                            .size(12.5)
                            .color(theme.dim),
                        );
                        ui.add_space(8.0);
                        let done = a.done;
                        let total = a.total;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} / {}",
                                    size_label(done),
                                    total.map(size_label).unwrap_or_else(|| "—".to_string())
                                ))
                                .size(12.5)
                                .color(theme.dim),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let pct = total
                                        .filter(|t| *t > 0)
                                        .map(|t| (done as f32 / t as f32 * 100.0).clamp(0.0, 100.0))
                                        .unwrap_or(0.0);
                                    ui.label(
                                        RichText::new(format!("{pct:.0}%"))
                                            .size(12.5)
                                            .color(theme.dim),
                                    );
                                },
                            );
                        });
                        ui.add_space(6.0);
                        let w = ui.available_width();
                        let (bar, _) = ui.allocate_exact_size(
                            egui::vec2(w, 7.0),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(
                            bar,
                            egui::CornerRadius::same(3),
                            theme.dim.gamma_multiply(0.16),
                        );
                        let frac = total
                            .filter(|t| *t > 0)
                            .map(|t| (done as f32 / t as f32).clamp(0.0, 1.0))
                            .unwrap_or(0.0);
                        if frac > 0.0 {
                            let filled = egui::Rect::from_min_size(
                                bar.min,
                                egui::vec2((bar.width() * frac).max(3.0), bar.height()),
                            );
                            ui.painter().rect_filled(
                                filled,
                                egui::CornerRadius::same(3),
                                UPLOAD_GREEN,
                            );
                        }
                    }
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("后台正在传输，请稍候；完成后会自动关闭窗口。")
                            .size(12.0)
                            .color(theme.dim),
                    );
                    return;
                }

                if dlg.candidates.is_empty() {
                    ui.label(
                        RichText::new("还没有可用的 FTP 服务器")
                            .size(14.5)
                            .strong()
                            .color(theme.text),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "请先到「云文件 → 云服务器」连接服务器并下载文件，再回到工作空间右键上传。",
                        )
                        .size(13.0)
                        .color(theme.dim),
                    );
                    ui.add_space(14.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                    return;
                }

                let selected_profile = dlg
                    .candidates
                    .get(dlg.selected)
                    .map(|c| c.profile.clone())
                    .unwrap_or_default();
                let is_connected = connected.as_ref().is_some_and(|c| {
                    c.same_endpoint(
                        &selected_profile.host,
                        selected_profile.port,
                        &selected_profile.username,
                    )
                });
                let anonymous = selected_profile.username.trim().is_empty()
                    || selected_profile
                        .username
                        .trim()
                        .eq_ignore_ascii_case("anonymous");
                let needs_password = !is_connected && !anonymous;

                // 服务器选择
                ui.label(RichText::new("上传到哪台服务器").size(13.0).color(theme.dim));
                ui.add_space(4.0);
                let candidates_now = dlg.candidates.clone();
                let selected_now = dlg.selected;
                let mut new_selected: Option<usize> = None;
                let selected_label = {
                    let p = &selected_profile;
                    if is_connected {
                        format!("{}（当前已连接）", p.display_name())
                    } else {
                        p.display_name()
                    }
                };
                egui::ComboBox::from_id_salt("workspace-upload-server")
                    .selected_text(RichText::new(selected_label).size(13.5).color(theme.text))
                    .width(414.0)
                    .show_ui(ui, |ui| {
                        for (i, c) in candidates_now.iter().enumerate() {
                            let conn = connected.as_ref().is_some_and(|cur| {
                                cur.same_endpoint(
                                    &c.profile.host,
                                    c.profile.port,
                                    &c.profile.username,
                                )
                            });
                            let label = if conn {
                                format!("{}（当前已连接）", c.profile.display_name())
                            } else {
                                c.profile.display_name()
                            };
                            if ui.selectable_label(selected_now == i, label).clicked() {
                                new_selected = Some(i);
                            }
                        }
                    });
                if let Some(i) = new_selected
                    && i != dlg.selected
                    && let Some(c) = dlg.candidates.get(i)
                {
                    dlg.selected = i;
                    dlg.remote_dir = c.default_dir.clone();
                    dlg.password.clear();
                    dlg.error = None;
                }
                ui.add_space(10.0);

                // 密码：已连接时不用再输；选其它服务器时输入，仅内存使用不保存
                if is_connected {
                    ui.label(
                        RichText::new("当前已连接这台服务器，无需重新输入密码")
                            .size(12.5)
                            .color(UPLOAD_GREEN),
                    );
                } else if needs_password {
                    ui.label(RichText::new("密码").size(13.0).color(theme.dim));
                    ui.add_space(4.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut dlg.password)
                            .password(true)
                            .hint_text("连接服务器所需密码（仅本次使用，不会保存）")
                            .desired_width(414.0),
                    );
                }
                if needs_password {
                    ui.add_space(10.0);
                }

                // 远程目录
                ui.label(RichText::new("上传到哪个目录").size(13.0).color(theme.dim));
                ui.add_space(4.0);
                ui.add(
                    egui::TextEdit::singleline(&mut dlg.remote_dir)
                        .hint_text("/")
                        .desired_width(414.0),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new("优先使用上次下载它的目录；留空视为根目录 /。目录中同名文件会被直接覆盖。")
                        .size(12.0)
                        .color(theme.dim),
                );
                ui.add_space(10.0);

                // 目标预览
                let remote_dir = normalize_remote(dlg.remote_dir.trim());
                let target = join_remote(&remote_dir, &file_name);
                egui::Frame::new()
                    .fill(theme.bg)
                    .stroke(egui::Stroke::new(1.0, theme.border))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_width(394.0);
                        ui.label(
                            RichText::new("将上传到")
                                .size(12.0)
                                .color(theme.dim),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(format!(
                                "{}  {}",
                                selected_profile.display_name(),
                                target
                            ))
                            .size(13.5)
                            .strong()
                            .color(theme.text),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("如果远程已有同名文件，将直接覆盖，不再二次确认。")
                                .size(12.0)
                                .color(UPLOAD_RED),
                        );
                    });

                if let Some(err) = &dlg.error {
                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(egui::Color32::from_rgba_unmultiplied(209, 73, 73, 18))
                        .stroke(egui::Stroke::new(
                            1.0,
                            UPLOAD_RED.gamma_multiply(0.4),
                        ))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_width(394.0);
                            ui.label(RichText::new(err).size(12.5).color(UPLOAD_RED));
                        });
                }

                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::Button::new(
                            RichText::new("上传并覆盖")
                                .size(14.0)
                                .color(egui::Color32::WHITE),
                        )
                        .fill(UPLOAD_GREEN)
                        .min_size(egui::vec2(112.0, 32.0)),
                    );
                    if resp.clicked() {
                        do_upload = true;
                    }
                    if ui
                        .add(egui::Button::new("取消").min_size(egui::vec2(64.0, 32.0)))
                        .clicked()
                    {
                        cancel = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new("上传中的进度会显示在这里")
                                .size(11.5)
                                .color(theme.dim),
                        );
                    });
                });
            });

        if busy {
            // 上传过程中不允许关闭弹窗，避免丢掉进度提示。
            window_open = true;
        }
        if cancel {
            window_open = false;
        }
        dlg.open = window_open;

        if do_upload {
            let Some(candidate) = dlg.candidates.get(dlg.selected).cloned() else {
                dlg.error = Some("请选择 FTP 服务器".to_string());
                self.workspace_upload_dialog = dlg;
                return;
            };
            let needs_password = !self.home_ftp.is_connected_to(&candidate.profile)
                && !(candidate.profile.username.trim().is_empty()
                    || candidate
                        .profile
                        .username
                        .trim()
                        .eq_ignore_ascii_case("anonymous"));
            if needs_password && dlg.password.trim().is_empty() {
                dlg.error = Some("请输入服务器密码".to_string());
                self.workspace_upload_dialog = dlg;
                return;
            }
            let password = dlg.password.clone();
            match self.home_ftp.begin_workspace_upload(
                ctx,
                dlg.local.clone(),
                candidate.profile.clone(),
                &password,
                &dlg.remote_dir,
            ) {
                Ok(()) => {
                    dlg.started = true;
                    dlg.error = None;
                    dlg.password.clear();
                }
                Err(e) => {
                    dlg.error = Some(e);
                }
            }
        }

        if dlg.open {
            self.workspace_upload_dialog = dlg;
        } else {
            self.workspace_upload_dialog = WorkspaceUploadDialog::default();
        }
    }
}
