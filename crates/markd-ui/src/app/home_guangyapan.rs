//! 主界面「云文件」→「光压网盘（光鸭云盘）」页面：开发者凭证连接、
//! 目录浏览、上传本地文件与新建文件夹。
//!
//! 网络请求都在 `markd-core-remote` 的 `GuangyaWorker` 后台线程中执行；
//! 凭证只保存在本机 `~/.markd/guangyapan.json`，不写入仓库。

use super::home_ftp::{
    BtnKind, breadcrumb_link, fit_name, form_field, format_size, ftp_button, status_banner,
};
use super::*;
use crate::remote::{
    GuangyaCredentials, GuangyaEntry, GuangyaEvent, GuangyaRequest, GuangyaWorker,
    load_credentials, save_credentials,
};

const GYP_GREEN: egui::Color32 = egui::Color32::from_rgb(16, 174, 96);
const GYP_FOLDER: egui::Color32 = egui::Color32::from_rgb(238, 168, 58);

#[derive(Clone)]
struct UploadView {
    name: String,
    total: Option<u64>,
}

pub(super) struct GuangyaUiState {
    worker: Option<GuangyaWorker>,
    credentials_loaded: bool,
    client_id: String,
    client_secret: String,

    connecting: bool,
    connected: bool,
    loading: bool,

    /// 当前目录 ID；空串表示根目录。
    cwd_id: String,
    /// 从根目录到当前目录的目录栈（排除根目录）。
    path: Vec<(String, String)>,
    entries: Vec<GuangyaEntry>,

    uploading: Option<UploadView>,
    error: Option<String>,
    notice: Option<String>,

    mkdir_open: bool,
    mkdir_name: String,
    creating_dir: bool,

    /// 用户点击「下载」时打开的说明弹窗（光鸭开发者 API 不提供下载）。
    download_notice: Option<String>,
}

impl Default for GuangyaUiState {
    fn default() -> Self {
        Self {
            worker: None,
            credentials_loaded: false,
            client_id: String::new(),
            client_secret: String::new(),
            connecting: false,
            connected: false,
            loading: false,
            cwd_id: String::new(),
            path: Vec::new(),
            entries: Vec::new(),
            uploading: None,
            error: None,
            notice: None,
            mkdir_open: false,
            mkdir_name: String::new(),
            creating_dir: false,
            download_notice: None,
        }
    }
}

impl GuangyaUiState {
    fn ensure_credentials(&mut self) {
        if self.credentials_loaded {
            return;
        }
        let saved = load_credentials();
        if self.client_id.trim().is_empty() {
            self.client_id = saved.client_id;
        }
        if self.client_secret.trim().is_empty() {
            self.client_secret = saved.client_secret;
        }
        self.credentials_loaded = true;
    }

    fn worker_mut(&mut self, ctx: &egui::Context) -> &mut GuangyaWorker {
        if self.worker.is_none() {
            let ctx = ctx.clone();
            self.worker = Some(GuangyaWorker::spawn(move || ctx.request_repaint()));
        }
        self.worker.as_mut().expect("刚创建光鸭云盘 worker")
    }

    fn send(&mut self, ctx: &egui::Context, req: GuangyaRequest) -> bool {
        let ok = self.worker_mut(ctx).requests.send(req).is_ok();
        if !ok {
            self.error = Some("后台连接线程已退出，请重试".to_string());
        }
        ok
    }

    fn start_connect(&mut self, ctx: &egui::Context) {
        let creds = GuangyaCredentials {
            client_id: self.client_id.trim().to_string(),
            client_secret: self.client_secret.trim().to_string(),
        };
        if creds.client_id.is_empty() {
            self.error = Some("请填写 Client ID".to_string());
            return;
        }
        if creds.client_secret.is_empty() {
            self.error = Some("请填写 Client Secret".to_string());
            return;
        }
        self.error = None;
        self.notice = None;
        self.connecting = true;
        if !self.send(
            ctx,
            GuangyaRequest::Connect {
                client_id: creds.client_id,
                client_secret: creds.client_secret,
            },
        ) {
            self.connecting = false;
        }
    }

    fn open_dir(&mut self, ctx: &egui::Context, id: String, path: Vec<(String, String)>) {
        self.cwd_id = id.clone();
        self.path = path;
        self.loading = true;
        self.error = None;
        self.notice = None;
        if !self.send(ctx, GuangyaRequest::List { parent_id: id }) {
            self.loading = false;
        }
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        self.loading = true;
        if !self.send(
            ctx,
            GuangyaRequest::List {
                parent_id: self.cwd_id.clone(),
            },
        ) {
            self.loading = false;
        }
    }

    fn go_parent(&mut self, ctx: &egui::Context) {
        if self.path.is_empty() {
            return;
        }
        let mut path = std::mem::take(&mut self.path);
        path.pop();
        let id = path.last().map(|(id, _)| id.clone()).unwrap_or_default();
        self.open_dir(ctx, id, path);
    }

    fn disconnect(&mut self, ctx: &egui::Context) {
        let _ = self.send(ctx, GuangyaRequest::Disconnect);
        self.connected = false;
        self.connecting = false;
        self.loading = false;
        self.uploading = None;
        self.creating_dir = false;
        self.cwd_id.clear();
        self.path.clear();
        self.entries.clear();
        self.error = None;
        self.notice = None;
        self.download_notice = None;
    }

    /// 每帧消费后台线程事件；离开首页后上传仍会继续。
    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        let events: Vec<GuangyaEvent> = match self.worker.as_ref() {
            Some(w) => w.events.try_iter().collect(),
            None => return,
        };
        for ev in events {
            self.apply_event(ctx, ev);
        }
    }

    fn apply_event(&mut self, ctx: &egui::Context, ev: GuangyaEvent) {
        match ev {
            GuangyaEvent::Connected { entries } => {
                self.connecting = false;
                self.connected = true;
                self.loading = false;
                self.cwd_id.clear();
                self.path.clear();
                self.entries = entries;
                self.error = None;
                self.notice = Some("已连接光鸭云盘".to_string());
                let creds = GuangyaCredentials {
                    client_id: self.client_id.trim().to_string(),
                    client_secret: self.client_secret.trim().to_string(),
                };
                if let Err(e) = save_credentials(&creds) {
                    self.notice = Some(format!("已连接，但凭证保存失败：{e}"));
                }
            }
            GuangyaEvent::Listed { parent_id, entries } => {
                if parent_id == self.cwd_id {
                    self.entries = entries;
                    self.loading = false;
                    self.error = None;
                }
            }
            GuangyaEvent::Uploaded {
                name,
                file_id: _,
                size,
            } => {
                self.uploading = None;
                self.notice = Some(format!("已上传 {}（{}）", name, format_size(Some(size))));
                self.refresh(ctx);
            }
            GuangyaEvent::DirCreated { name, .. } => {
                self.creating_dir = false;
                self.mkdir_open = false;
                self.mkdir_name.clear();
                self.notice = Some(format!("已新建文件夹「{name}」"));
                self.refresh(ctx);
            }
            GuangyaEvent::Disconnected => {
                self.connected = false;
                self.connecting = false;
                self.loading = false;
                self.entries.clear();
                self.cwd_id.clear();
                self.path.clear();
            }
            GuangyaEvent::Error { context, message } => {
                self.connecting = false;
                self.loading = false;
                self.uploading = None;
                self.creating_dir = false;
                self.error = Some(match context.as_str() {
                    "上传文件" => format!("上传失败：{message}"),
                    "新建文件夹" => format!("新建文件夹失败：{message}"),
                    "读取目录" => format!("读取目录失败：{message}"),
                    _ => message,
                });
            }
        }
    }
}

/// 「云文件」→「光压网盘」右侧页面。
pub(super) fn guangya_page(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    state: &mut GuangyaUiState,
) {
    state.ensure_credentials();
    if !state.connected {
        guangya_connect_page(ui, ctx, theme, icons, state);
    } else {
        guangya_browser_page(ui, ctx, theme, icons, state);
    }
    if state.connecting || state.loading || state.uploading.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }
    guangya_mkdir_dialog(ctx, theme, icons, state);
    guangya_download_dialog(ctx, theme, icons, state);
}

fn guangya_connect_page(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    state: &mut GuangyaUiState,
) {
    let avail_w = ui.available_width();
    let card_w = (avail_w - 48.0).clamp(360.0, 560.0);
    let pad = ((avail_w - card_w) * 0.5).max(0.0);
    ui.add_space(22.0);
    ui.horizontal(|ui| {
        ui.add_space(pad);
        ui.vertical(|ui| {
            ui.set_width(card_w);

            ui.horizontal(|ui| {
                let (icon_bg, _) =
                    ui.allocate_exact_size(egui::vec2(46.0, 46.0), egui::Sense::hover());
                ui.painter().rect_filled(
                    icon_bg,
                    egui::CornerRadius::same(12),
                    egui::Color32::from_rgba_unmultiplied(16, 174, 96, 22),
                );
                icons.paint_ui(
                    ui,
                    icon_bg.shrink(11.0),
                    "arch:folder-4-line",
                    24.0,
                    GYP_GREEN,
                );
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("光压网盘")
                            .size(23.0)
                            .strong()
                            .color(theme.text),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("连接光鸭云盘，浏览云盘目录并上传本地文件")
                            .size(13.5)
                            .color(theme.dim),
                    );
                });
            });
            ui.add_space(16.0);

            if let Some(err) = state.error.clone() {
                let mut dismiss = false;
                status_banner(ui, theme, &err, true, &mut dismiss);
                if dismiss {
                    state.error = None;
                }
                ui.add_space(10.0);
            }
            if state.connecting {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgba_unmultiplied(16, 174, 96, 16))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width((ui.available_width() - 2.0).max(0.0));
                        ui.label(
                            RichText::new("正在验证开发者凭证并读取根目录…")
                                .size(13.5)
                                .color(GYP_GREEN),
                        );
                    });
                ui.add_space(10.0);
            }

            let field_w = card_w;
            let _ = form_field(
                ui,
                theme,
                "Client ID",
                "在光鸭云盘「TOKEN 管理 → 成为开发者」里复制",
                &mut state.client_id,
                false,
                field_w,
            );
            ui.add_space(10.0);
            let secret_resp = form_field(
                ui,
                theme,
                "Client Secret",
                "只保存在本机 ~/.markd/guangyapan.json",
                &mut state.client_secret,
                true,
                field_w,
            );
            ui.add_space(6.0);
            if secret_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                state.start_connect(ctx);
            }
            ui.label(
                RichText::new(
                    "凭证只用于访问你自己的光鸭云盘；当前支持浏览目录、上传文件、新建文件夹。",
                )
                .size(12.0)
                .color(theme.dim),
            );
            ui.add_space(14.0);

            ui.horizontal(|ui| {
                let resp = ui.add_enabled_ui(!state.connecting, |ui| {
                    ftp_button(
                        ui,
                        theme,
                        icons,
                        Some("arch:cloud"),
                        if state.connecting {
                            "正在连接…"
                        } else {
                            "连接云盘"
                        },
                        BtnKind::Primary,
                        36.0,
                    )
                });
                if resp.inner.clicked() && !state.connecting {
                    state.start_connect(ctx);
                }
                if state.client_id.trim().is_empty() && state.client_secret.trim().is_empty() {
                    ui.label(RichText::new("还没有填写凭证").size(12.5).color(theme.dim));
                }
            });
        });
    });
}

fn guangya_browser_page(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    state: &mut GuangyaUiState,
) {
    // ---------- 顶部：账号信息 + 断开 ----------
    ui.horizontal(|ui| {
        let (dot, _) = ui.allocate_exact_size(egui::vec2(14.0, 24.0), egui::Sense::hover());
        ui.painter().circle_filled(dot.center(), 5.0, GYP_GREEN);
        ui.label(
            RichText::new("光鸭云盘")
                .size(17.0)
                .strong()
                .color(theme.text),
        );
        ui.add_space(6.0);
        ui.label(RichText::new("开发者 API").size(12.5).color(theme.dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ftp_button(ui, theme, icons, None, "断开连接", BtnKind::Danger, 32.0).clicked() {
                state.disconnect(ctx);
            }
        });
    });
    ui.add_space(8.0);

    // ---------- 工具栏 ----------
    let busy = state.loading || state.uploading.is_some() || state.creating_dir;
    ui.horizontal(|ui| {
        let up_enabled = !state.path.is_empty() && !state.loading;
        let up_resp = ui
            .add_enabled_ui(up_enabled, |ui| {
                ftp_button(
                    ui,
                    theme,
                    icons,
                    Some("arch:arrow-go-back-line"),
                    "上级",
                    BtnKind::Secondary,
                    32.0,
                )
            })
            .inner;
        if up_resp.clicked() && up_enabled {
            state.go_parent(ctx);
        }

        let root_enabled = !state.path.is_empty() && !state.loading;
        let root_resp = ui
            .add_enabled_ui(root_enabled, |ui| {
                ftp_button(
                    ui,
                    theme,
                    icons,
                    Some("arch:home-3-line"),
                    "根目录",
                    BtnKind::Secondary,
                    32.0,
                )
            })
            .inner;
        if root_resp.clicked() && root_enabled {
            state.open_dir(ctx, String::new(), Vec::new());
        }

        let refresh_resp = ui
            .add_enabled_ui(!busy, |ui| {
                ftp_button(ui, theme, icons, None, "刷新", BtnKind::Secondary, 32.0)
            })
            .inner;
        if refresh_resp.clicked() && !busy {
            state.refresh(ctx);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let upload_enabled = !busy;
            let upload_resp = ui
                .add_enabled_ui(upload_enabled, |ui| {
                    ftp_button(
                        ui,
                        theme,
                        icons,
                        Some("arch:upload-fill"),
                        "上传文件",
                        BtnKind::Primary,
                        32.0,
                    )
                })
                .inner;
            if upload_resp.clicked() && upload_enabled {
                if let Some(local) = rfd::FileDialog::new().pick_file() {
                    let name = local
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "upload".to_string());
                    let total = local.metadata().ok().map(|m| m.len());
                    state.error = None;
                    state.notice = None;
                    state.uploading = Some(UploadView { name, total });
                    if !state.send(
                        ctx,
                        GuangyaRequest::Upload {
                            local,
                            parent_id: state.cwd_id.clone(),
                        },
                    ) {
                        state.uploading = None;
                    }
                }
            }
            let mkdir_enabled = !busy;
            let mkdir_resp = ui
                .add_enabled_ui(mkdir_enabled, |ui| {
                    ftp_button(
                        ui,
                        theme,
                        icons,
                        Some("arch:folder-4-line"),
                        "新建文件夹",
                        BtnKind::Secondary,
                        32.0,
                    )
                })
                .inner;
            if mkdir_resp.clicked() && mkdir_enabled {
                state.mkdir_name.clear();
                state.mkdir_open = true;
            }
        });
    });
    ui.add_space(8.0);

    // ---------- 路径面包屑 ----------
    egui::Frame::new()
        .fill(theme.panel)
        .stroke(egui::Stroke::new(1.0, theme.border))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 2.0).max(0.0));
            ui.horizontal(|ui| {
                let mut target: Option<(String, Vec<(String, String)>)> = None;
                let root_active = state.path.is_empty();
                if breadcrumb_link(ui, theme, "/", root_active).clicked() && !root_active {
                    target = Some((String::new(), Vec::new()));
                }
                let mut acc: Vec<(String, String)> = Vec::new();
                for (i, (id, name)) in state.path.iter().enumerate() {
                    acc.push((id.clone(), name.clone()));
                    ui.label(RichText::new("/").size(13.0).color(theme.dim));
                    let is_last = i + 1 == state.path.len();
                    if breadcrumb_link(ui, theme, name, is_last).clicked() && !is_last {
                        target = Some((id.clone(), acc.clone()));
                    }
                }
                if let Some((id, path)) = target {
                    state.open_dir(ctx, id, path);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if state.loading {
                        ui.label(RichText::new("正在读取目录…").size(12.5).color(theme.dim));
                    } else {
                        ui.label(
                            RichText::new(format!("{} 项", state.entries.len()))
                                .size(12.5)
                                .color(theme.dim),
                        );
                    }
                });
            });
        });
    ui.add_space(8.0);

    // ---------- 错误 / 提示 ----------
    if let Some(err) = state.error.clone() {
        let mut dismiss = false;
        status_banner(ui, theme, &err, true, &mut dismiss);
        if dismiss {
            state.error = None;
        }
        ui.add_space(8.0);
    }
    if let Some(msg) = state.notice.clone() {
        let mut dismiss = false;
        status_banner(ui, theme, &msg, false, &mut dismiss);
        if dismiss {
            state.notice = None;
        }
        ui.add_space(8.0);
    }

    // ---------- 上传进度 ----------
    if let Some(t) = state.uploading.clone() {
        egui::Frame::new()
            .fill(theme.panel)
            .stroke(egui::Stroke::new(1.0, theme.border))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width((ui.available_width() - 2.0).max(0.0));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("正在上传 {}", t.name))
                            .size(13.0)
                            .color(theme.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format_size(t.total))
                                .size(12.5)
                                .color(theme.dim),
                        );
                    });
                });
                ui.add_space(6.0);
                let w = ui.available_width();
                let (bar, _) = ui.allocate_exact_size(egui::vec2(w, 6.0), egui::Sense::hover());
                ui.painter().rect_filled(
                    bar,
                    egui::CornerRadius::same(3),
                    theme.dim.gamma_multiply(0.16),
                );
                // 后台接口不回调逐字节进度，用一段来回移动的进度块表示正在传输。
                let t_secs = ctx.input(|i| i.time);
                let phase = ((t_secs * 0.6).fract()) as f32;
                let len = (bar.width() * 0.32).max(24.0);
                let x = (bar.width() - len) * phase;
                let filled = egui::Rect::from_min_size(
                    egui::pos2(bar.left() + x, bar.top()),
                    egui::vec2(len, bar.height()),
                );
                ui.painter()
                    .rect_filled(filled, egui::CornerRadius::same(3), GYP_GREEN);
            });
        ui.add_space(8.0);
    }

    // ---------- 文件列表 ----------
    let mut enter_dir: Option<GuangyaEntry> = None;
    let mut blocked_download: Option<String> = None;
    egui::Frame::new()
        .fill(theme.panel)
        .stroke(egui::Stroke::new(1.0, theme.border))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            let w = (ui.available_width() - 2.0).max(200.0);
            ui.set_width(w);
            let show_meta = w >= 500.0;
            let show_size = w >= 340.0;
            let action_w = 58.0;
            let modified_w = if show_meta { 138.0 } else { 0.0 };
            let size_w = if show_size { 82.0 } else { 0.0 };

            let (head_rect, _) = ui.allocate_exact_size(egui::vec2(w, 30.0), egui::Sense::hover());
            ui.painter().rect_filled(
                head_rect,
                egui::CornerRadius::same(6),
                theme.dim.gamma_multiply(0.08),
            );
            let head_font = egui::FontId::proportional(12.5);
            let dim = theme.dim;
            ui.painter().text(
                egui::pos2(head_rect.left() + 40.0, head_rect.center().y),
                egui::Align2::LEFT_CENTER,
                "名称",
                head_font.clone(),
                dim,
            );
            if show_size {
                let x = head_rect.right() - action_w - modified_w - size_w + 4.0;
                ui.painter().text(
                    egui::pos2(x, head_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "大小",
                    head_font.clone(),
                    dim,
                );
            }
            if show_meta {
                let x = head_rect.right() - action_w - modified_w + 4.0;
                ui.painter().text(
                    egui::pos2(x, head_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "更新时间",
                    head_font.clone(),
                    dim,
                );
            }
            ui.painter().text(
                egui::pos2(head_rect.right() - action_w * 0.5, head_rect.center().y),
                egui::Align2::CENTER_CENTER,
                "操作",
                head_font,
                dim,
            );

            if state.loading && state.entries.is_empty() {
                ui.add_space(28.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("正在读取目录…").size(14.0).color(theme.dim));
                });
                ui.add_space(28.0);
                return;
            }
            if state.entries.is_empty() {
                ui.add_space(34.0);
                ui.vertical_centered(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
                    icons.paint_ui(
                        ui,
                        icon_rect.shrink(4.0),
                        "arch:folder-4-line",
                        28.0,
                        theme.dim.gamma_multiply(0.65),
                    );
                    ui.add_space(6.0);
                    ui.label(RichText::new("这个目录是空的").size(14.5).color(theme.text));
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("点击右上角「上传文件」把本地文件传到这里")
                            .size(12.5)
                            .color(theme.dim),
                    );
                });
                ui.add_space(34.0);
                return;
            }

            let row_h = 40.0;
            let viewport = ui.clip_rect().expand2(egui::vec2(0.0, row_h * 2.0));
            for entry in &state.entries {
                let row_top = ui.cursor().min.y;
                let row_rect_guess = egui::Rect::from_min_size(
                    egui::pos2(ui.cursor().min.x, row_top),
                    egui::vec2(w, row_h),
                );
                if !viewport.intersects(row_rect_guess) {
                    ui.add_space(row_h);
                    continue;
                }
                let row_sense = if entry.is_dir {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                };
                let (rect, row_resp) = ui.allocate_exact_size(egui::vec2(w, row_h), row_sense);
                let painter = ui.painter().clone();
                if row_resp.hovered() {
                    painter.rect_filled(
                        rect,
                        egui::CornerRadius::same(6),
                        theme.dim.gamma_multiply(0.09),
                    );
                }
                let icon_rect = egui::Rect::from_center_size(
                    egui::pos2(rect.left() + 20.0, rect.center().y),
                    egui::vec2(18.0, 18.0),
                );
                if entry.is_dir {
                    icons.paint_ui(ui, icon_rect, "arch:folder-4-line", 18.0, GYP_FOLDER);
                } else {
                    let lower = entry.name.to_ascii_lowercase();
                    let tint = if lower.ends_with(".md") || lower.ends_with(".markdown") {
                        theme.accent
                    } else {
                        theme.dim
                    };
                    icons.paint_ui(ui, icon_rect, "arch:file-3-line", 18.0, tint);
                }

                let name_right = rect.right() - action_w - modified_w - size_w - 4.0;
                let name_max_w = (name_right - (rect.left() + 38.0)).max(24.0);
                let name_galley = fit_name(
                    &painter,
                    &entry.name,
                    egui::FontId::proportional(14.0),
                    theme.text,
                    name_max_w,
                );
                painter.galley(
                    egui::pos2(
                        rect.left() + 38.0,
                        rect.center().y - name_galley.size().y * 0.5,
                    ),
                    name_galley,
                    theme.text,
                );

                if show_size {
                    let size_text = if entry.is_dir {
                        "—".to_string()
                    } else {
                        format_size(entry.size)
                    };
                    let x = rect.right() - action_w - modified_w - size_w + 4.0;
                    painter.text(
                        egui::pos2(x, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        size_text,
                        egui::FontId::proportional(12.5),
                        theme.dim,
                    );
                }
                if show_meta {
                    let x = rect.right() - action_w - modified_w + 4.0;
                    let modified = match &entry.modified {
                        Some(v) if !v.is_empty() => v.as_str(),
                        _ => "—",
                    };
                    painter.text(
                        egui::pos2(x, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        modified,
                        egui::FontId::proportional(12.0),
                        theme.dim,
                    );
                }

                painter.line_segment(
                    [
                        egui::pos2(rect.left() + 8.0, rect.bottom()),
                        egui::pos2(rect.right() - 8.0, rect.bottom()),
                    ],
                    egui::Stroke::new(1.0, theme.border.gamma_multiply(0.55)),
                );

                if entry.is_dir {
                    if row_resp.clicked() || row_resp.double_clicked() {
                        enter_dir = Some(entry.clone());
                    }
                } else {
                    let dl_rect = egui::Rect::from_center_size(
                        egui::pos2(rect.right() - action_w * 0.5, rect.center().y),
                        egui::vec2(48.0, 26.0),
                    );
                    let dl_resp = ui.interact(
                        dl_rect,
                        ui.make_persistent_id(("gyp-download", entry.file_id.as_str())),
                        egui::Sense::click(),
                    );
                    let dl_hover = dl_resp.hovered();
                    if dl_hover {
                        painter.rect_filled(
                            dl_rect,
                            egui::CornerRadius::same(6),
                            theme.dim.gamma_multiply(0.12),
                        );
                    }
                    painter.text(
                        dl_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "下载",
                        egui::FontId::proportional(12.5),
                        if dl_hover { theme.text } else { theme.accent },
                    );
                    if dl_resp.clicked() {
                        blocked_download = Some(entry.name.clone());
                    }
                }
            }
        });

    if let Some(entry) = enter_dir {
        let mut path = state.path.clone();
        path.push((entry.file_id.clone(), entry.name.clone()));
        state.open_dir(ctx, entry.file_id, path);
    }
    if blocked_download.is_some() {
        state.download_notice = blocked_download;
    }

    if !state.entries.is_empty() {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            icons.paint_ui(
                ui,
                egui::Rect::from_center_size(
                    ui.cursor().min + egui::vec2(7.0, 7.0),
                    egui::vec2(14.0, 14.0),
                ),
                "arch:cloud",
                14.0,
                theme.dim,
            );
            ui.add_space(18.0);
            ui.label(
                RichText::new("单击文件夹进入目录；右上角可上传本地文件或新建文件夹")
                    .size(12.5)
                    .color(theme.dim),
            );
        });
    }
}

/// 点击下载时弹出的说明：光鸭开发者 API 目前没有下载能力。
fn guangya_download_dialog(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    state: &mut GuangyaUiState,
) {
    if state.download_notice.is_none() {
        return;
    }
    let mut close = false;
    egui::Window::new("暂不支持下载")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(380.0);
            ui.add_space(2.0);
            ui.label(
                RichText::new(
                    "光压云盘还没有给开发者提供下载服务。这不是本程序的错误，而是光压云盘的错误。",
                )
                .size(14.0)
                .color(theme.text),
            );
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ftp_button(ui, theme, icons, None, "我知道了", BtnKind::Primary, 32.0)
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
        });
    if close {
        state.download_notice = None;
    }
}

fn guangya_mkdir_dialog(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    state: &mut GuangyaUiState,
) {
    if !state.mkdir_open {
        return;
    }
    let mut name = state.mkdir_name.clone();
    let mut submit = false;
    let mut cancel = false;
    let creating = state.creating_dir;
    egui::Window::new("新建文件夹")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(RichText::new("文件夹名称").size(12.5).color(theme.dim));
            ui.add_space(4.0);
            egui::Frame::new()
                .fill(theme.bg)
                .stroke(egui::Stroke::new(1.0, theme.border))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(318.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut name)
                            .frame(egui::Frame::NONE)
                            .hint_text(RichText::new("例如：笔记").size(13.5).color(theme.dim))
                            .desired_width(ui.available_width()),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = true;
                    }
                });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let create = ui.add_enabled_ui(!creating, |ui| {
                        ftp_button(ui, theme, icons, None, "创建", BtnKind::Primary, 32.0)
                    });
                    if create.inner.clicked() && !creating {
                        submit = true;
                    }
                    let cancel_resp = ui.add_enabled_ui(!creating, |ui| {
                        ftp_button(ui, theme, icons, None, "取消", BtnKind::Secondary, 32.0)
                    });
                    if cancel_resp.inner.clicked() && !creating {
                        cancel = true;
                    }
                });
            });
        });
    state.mkdir_name = name;
    if cancel {
        state.mkdir_open = false;
        state.mkdir_name.clear();
        return;
    }
    if submit && !state.creating_dir {
        let trimmed = state.mkdir_name.trim().to_string();
        if trimmed.is_empty() {
            state.error = Some("文件夹名称不能为空".to_string());
            state.mkdir_open = false;
            return;
        }
        state.error = None;
        state.notice = None;
        state.creating_dir = true;
        if !state.send(
            ctx,
            GuangyaRequest::CreateDir {
                parent_id: state.cwd_id.clone(),
                name: trimmed,
            },
        ) {
            state.creating_dir = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_page_renders_toolbar_and_entries() {
        let ctx = egui::Context::default();
        let theme = Theme::get(crate::theme::ThemeKind::Light);
        let mut icons = crate::icons::IconCache::default();
        let mut state = GuangyaUiState {
            credentials_loaded: true,
            connected: true,
            entries: vec![
                GuangyaEntry {
                    file_id: "dir-1".to_string(),
                    name: "笔记".to_string(),
                    is_dir: true,
                    size: None,
                    modified: Some("2026-12-22 10:00".to_string()),
                    ext: String::new(),
                },
                GuangyaEntry {
                    file_id: "file-1".to_string(),
                    name: "资料.md".to_string(),
                    is_dir: false,
                    size: Some(2048),
                    modified: Some("2026-12-22 09:30".to_string()),
                    ext: ".md".to_string(),
                },
            ],
            ..Default::default()
        };
        let mut texts = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(980.0, 620.0),
                )),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let c = ui.ctx().clone();
                guangya_page(ui, &c, &theme, &mut icons, &mut state);
            });
            out.textures_delta.clear();
            texts.clear();
            for cs in &out.shapes {
                if let egui::Shape::Text(t) = &cs.shape {
                    texts.push(t.galley.text().to_string());
                }
            }
        }

        for want in [
            "光鸭云盘",
            "上级",
            "根目录",
            "刷新",
            "新建文件夹",
            "上传文件",
            "操作",
            "下载",
            "笔记",
            "资料.md",
            "2.0 KB",
        ] {
            assert!(
                texts.iter().any(|t| t == want),
                "连接后的光鸭页面应显示「{want}」，实际文本：{texts:?}"
            );
        }
    }

    #[test]
    fn download_dialog_shows_not_supported_message() {
        let ctx = egui::Context::default();
        let theme = Theme::get(crate::theme::ThemeKind::Light);
        let mut icons = crate::icons::IconCache::default();
        let mut state = GuangyaUiState {
            credentials_loaded: true,
            connected: true,
            download_notice: Some("资料.md".to_string()),
            ..Default::default()
        };
        let mut texts = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(980.0, 620.0),
                )),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let c = ui.ctx().clone();
                guangya_page(ui, &c, &theme, &mut icons, &mut state);
            });
            out.textures_delta.clear();
            texts.clear();
            for cs in &out.shapes {
                if let egui::Shape::Text(t) = &cs.shape {
                    texts.push(t.galley.text().to_string());
                }
            }
        }
        let message =
            "光压云盘还没有给开发者提供下载服务。这不是本程序的错误，而是光压云盘的错误。";
        assert!(
            texts.iter().any(|t| t == message),
            "下载提示弹窗应显示说明文案，实际文本：{texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "我知道了"),
            "下载提示弹窗应有「我知道了」按钮"
        );
    }
}
