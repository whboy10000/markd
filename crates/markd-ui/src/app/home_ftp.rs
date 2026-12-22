//! 主界面「云文件」入口：FTP 连接表单、远程目录浏览与上传/下载。
//!
//! 所有网络 I/O 都在 `markd-core-remote` 的后台线程里执行，这里只负责把
//! `FtpEvent` 转成界面状态并绘制页面。密码只保存在内存里，不写入配置文件。

use super::*;
use crate::remote::{
    EntryKind, FtpEntry, FtpEvent, FtpOrigin, FtpProfile, FtpRequest, FtpWorker, TransferKind,
    join_remote, load_profiles, normalize_remote, parent_remote, save_profiles,
};
#[cfg(not(test))]
use crate::remote::{load_origins, save_origins};

const FTP_GREEN: egui::Color32 = egui::Color32::from_rgb(16, 174, 96);
const FTP_RED: egui::Color32 = egui::Color32::from_rgb(209, 73, 73);
const FTP_FOLDER: egui::Color32 = egui::Color32::from_rgb(238, 168, 58);

#[derive(Clone)]
struct TransferView {
    kind: TransferKind,
    name: String,
    done: u64,
    total: Option<u64>,
    /// 远程文档「打开」任务：下载完成后自动在编辑器里打开，不走保存弹窗。
    opening: bool,
}

/// 正在下载并准备打开的远程 Markdown 文件。
struct OpenJob {
    local: PathBuf,
}

/// 工作空间右键「上传到云服务器」正在进行的一次上传任务。
#[derive(Clone)]
pub(super) struct WorkspaceUploadInfo {
    pub local: PathBuf,
    pub remote: String,
    pub server_label: String,
    pub done: u64,
    pub total: Option<u64>,
    host: String,
    port: u16,
    username: String,
    remote_dir: String,
}

/// 工作空间上传任务的最终结果，由弹窗取走。
#[derive(Clone)]
pub(super) enum WorkspaceUploadResult {
    Done {
        local: PathBuf,
        remote: String,
        server_label: String,
        bytes: u64,
    },
    Failed(String),
}

pub(super) struct FtpUiState {
    worker: Option<FtpWorker>,
    profiles: Vec<FtpProfile>,
    profiles_loaded: bool,

    // 连接表单
    host: String,
    port: String,
    username: String,
    password: String,
    initial_dir: String,

    // 连接状态
    connecting: bool,
    connected: bool,
    conn_host: String,
    conn_port: u16,
    conn_user: String,
    cwd: String,
    entries: Vec<FtpEntry>,
    loading: bool,
    error: Option<String>,
    notice: Option<String>,
    transfer: Option<TransferView>,
    opening: Option<OpenJob>,
    pending_open: Option<PathBuf>,
    /// 已下载文件的来源（本地绝对路径 → 服务器 + 远程目录），用于优先回传覆盖。
    origins: HashMap<String, FtpOrigin>,
    origins_loaded: bool,
    /// 从工作空间右键触发的上传任务。
    workspace_upload: Option<WorkspaceUploadInfo>,
    workspace_upload_result: Option<WorkspaceUploadResult>,
    selected: Option<String>,

    // 小弹窗
    mkdir_open: bool,
    mkdir_name: String,
    delete_target: Option<(String, bool, String)>,
}

impl Default for FtpUiState {
    fn default() -> Self {
        Self {
            worker: None,
            profiles: Vec::new(),
            profiles_loaded: false,
            host: String::new(),
            port: "21".to_string(),
            username: String::new(),
            password: String::new(),
            initial_dir: "/".to_string(),
            connecting: false,
            connected: false,
            conn_host: String::new(),
            conn_port: 21,
            conn_user: String::new(),
            cwd: "/".to_string(),
            entries: Vec::new(),
            loading: false,
            error: None,
            notice: None,
            transfer: None,
            opening: None,
            pending_open: None,
            origins: HashMap::new(),
            origins_loaded: false,
            workspace_upload: None,
            workspace_upload_result: None,
            selected: None,
            mkdir_open: false,
            mkdir_name: String::new(),
            delete_target: None,
        }
    }
}

impl FtpUiState {
    #[cfg(test)]
    pub(super) fn seed_connected_for_test(&mut self, cwd: &str, entries: Vec<FtpEntry>) {
        self.connected = true;
        self.connecting = false;
        self.loading = false;
        self.conn_host = "ftp.example.com".to_string();
        self.conn_port = 21;
        self.conn_user = "alice".to_string();
        self.cwd = cwd.to_string();
        self.entries = entries;
        self.error = None;
        self.notice = None;
        self.transfer = None;
        self.opening = None;
        self.pending_open = None;
        self.workspace_upload = None;
        self.workspace_upload_result = None;
        self.profiles.clear();
        self.profiles_loaded = true;
        self.origins.clear();
        self.origins_loaded = true;
    }

    /// 取出已完成下载、等待主线程打开的本地路径。
    pub(super) fn take_pending_open(&mut self) -> Option<PathBuf> {
        self.pending_open.take()
    }

    pub(super) fn profiles_snapshot(&mut self) -> Vec<FtpProfile> {
        self.ensure_profiles();
        self.profiles.clone()
    }

    pub(super) fn connected_profile(&self) -> Option<FtpProfile> {
        if !self.connected || self.conn_host.trim().is_empty() {
            return None;
        }
        Some(FtpProfile {
            host: self.conn_host.clone(),
            port: self.conn_port,
            username: self.conn_user.clone(),
            initial_dir: self.cwd.clone(),
        })
    }

    pub(super) fn is_connected_to(&self, p: &FtpProfile) -> bool {
        self.connected
            && p.host.eq_ignore_ascii_case(self.conn_host.trim())
            && p.port == self.conn_port
            && p.username.trim() == self.conn_user.trim()
    }

    pub(super) fn current_ftp_dir(&self) -> String {
        if self.connected {
            self.cwd.clone()
        } else {
            "/".to_string()
        }
    }

    fn ensure_origins(&mut self) {
        if !self.origins_loaded {
            #[cfg(not(test))]
            {
                self.origins = load_origins();
            }
            #[cfg(test)]
            {
                self.origins.clear();
            }
            self.origins_loaded = true;
        }
    }

    fn origin_key(path: &Path) -> String {
        std::fs::canonicalize(path)
            .unwrap_or_else(|_| path.to_path_buf())
            .to_string_lossy()
            .to_string()
    }

    pub(super) fn origin_for(&mut self, local: &Path) -> Option<FtpOrigin> {
        self.ensure_origins();
        self.origins.get(&Self::origin_key(local)).cloned()
    }

    fn record_origin_with(
        &mut self,
        local: &Path,
        remote: &str,
        host: &str,
        port: u16,
        username: &str,
    ) {
        if host.trim().is_empty() {
            return;
        }
        self.ensure_origins();
        let key = Self::origin_key(local);
        self.origins.insert(
            key,
            FtpOrigin {
                host: host.trim().to_string(),
                port,
                username: username.trim().to_string(),
                remote_dir: parent_remote(remote),
            },
        );
        #[cfg(not(test))]
        {
            let _ = save_origins(&self.origins);
        }
    }

    fn record_origin_from_conn(&mut self, local: &Path, remote: &str) {
        let host = self.conn_host.clone();
        let port = self.conn_port;
        let user = self.conn_user.clone();
        self.record_origin_with(local, remote, &host, port, &user);
    }

    pub(super) fn workspace_upload_info(&self) -> Option<WorkspaceUploadInfo> {
        self.workspace_upload.clone()
    }

    pub(super) fn take_workspace_upload_result(&mut self) -> Option<WorkspaceUploadResult> {
        self.workspace_upload_result.take()
    }

    /// 从工作空间右键触发上传：如果当前 FTP 已连接到目标服务器就直接传，
    /// 否则先排队 Connect（使用弹窗输入的密码），紧接着排队 Upload 覆盖同名文件。
    pub(super) fn begin_workspace_upload(
        &mut self,
        ctx: &egui::Context,
        local: PathBuf,
        profile: FtpProfile,
        password: &str,
        remote_dir: &str,
    ) -> Result<(), String> {
        if self.workspace_upload.is_some() {
            return Err("正在上传其他文件，请稍候".to_string());
        }
        if !local.is_file() {
            return Err(format!("本地文件不存在：{}", local.display()));
        }
        let host = profile.host.trim().to_string();
        if host.is_empty() {
            return Err("请选择 FTP 服务器".to_string());
        }
        let username = profile.username.trim().to_string();
        let remote_dir = normalize_remote(remote_dir.trim());
        let file_name = local
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .ok_or_else(|| "本地文件没有文件名".to_string())?;
        let remote = join_remote(&remote_dir, &file_name);
        let server_label = profile.display_name();
        let total = local.metadata().ok().map(|m| m.len());

        let same_conn = self.is_connected_to(&profile);
        self.error = None;
        self.notice = None;
        self.workspace_upload = Some(WorkspaceUploadInfo {
            local: local.clone(),
            remote: remote.clone(),
            server_label,
            done: 0,
            total,
            host: host.clone(),
            port: profile.port,
            username: username.clone(),
            remote_dir,
        });

        if !same_conn {
            self.connecting = true;
            let ok = self.send(
                ctx,
                FtpRequest::Connect {
                    host,
                    port: profile.port,
                    username: username.clone(),
                    password: password.to_string(),
                    initial_dir: Some(self.workspace_upload.as_ref().unwrap().remote_dir.clone()),
                },
            );
            if !ok {
                self.connecting = false;
                self.workspace_upload = None;
                return Err("后台连接线程已退出，请重试".to_string());
            }
        }
        if !self.send(ctx, FtpRequest::Upload { local, remote }) {
            self.connecting = false;
            self.workspace_upload = None;
            return Err("后台连接线程已退出，请重试".to_string());
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn queue_pending_open_for_test(&mut self, path: PathBuf) {
        self.pending_open = Some(path);
    }

    #[cfg(test)]
    pub(super) fn set_origin_for_test(
        &mut self,
        local: &Path,
        host: &str,
        port: u16,
        username: &str,
        remote_dir: &str,
    ) {
        self.origins_loaded = true;
        self.origins.insert(
            Self::origin_key(local),
            FtpOrigin {
                host: host.to_string(),
                port,
                username: username.to_string(),
                remote_dir: remote_dir.to_string(),
            },
        );
    }

    #[cfg(test)]
    pub(super) fn set_workspace_upload_for_test(
        &mut self,
        local: PathBuf,
        remote: String,
        host: &str,
        port: u16,
        username: &str,
        remote_dir: &str,
    ) {
        self.workspace_upload = Some(WorkspaceUploadInfo {
            local,
            remote,
            server_label: format!("{username}@{host}:{port}"),
            done: 0,
            total: None,
            host: host.to_string(),
            port,
            username: username.to_string(),
            remote_dir: remote_dir.to_string(),
        });
    }

    #[cfg(test)]
    pub(super) fn workspace_upload_pending_for_test(&self) -> bool {
        self.workspace_upload.is_some()
    }

    #[cfg(test)]
    pub(super) fn seed_connected_endpoint_for_test(
        &mut self,
        host: &str,
        port: u16,
        user: &str,
        cwd: &str,
    ) {
        self.seed_connected_for_test(cwd, Vec::new());
        self.conn_host = host.to_string();
        self.conn_port = port;
        self.conn_user = user.to_string();
    }

    #[cfg(test)]
    pub(super) fn clear_host_for_test(&mut self) {
        self.host.clear();
        self.profiles.clear();
        // 隔离真实用户目录里的 ~/.markd/ftp_profiles.json，避免测试布局随本机记录漂移。
        self.profiles_loaded = true;
    }

    fn ensure_profiles(&mut self) {
        if !self.profiles_loaded {
            self.profiles = load_profiles();
            self.profiles_loaded = true;
        }
    }

    fn worker_mut(&mut self, ctx: &egui::Context) -> &mut FtpWorker {
        if self.worker.is_none() {
            let ctx = ctx.clone();
            self.worker = Some(FtpWorker::spawn(move || ctx.request_repaint()));
        }
        self.worker.as_mut().expect("刚创建 ftp worker")
    }

    fn send(&mut self, ctx: &egui::Context, req: FtpRequest) -> bool {
        let ok = self.worker_mut(ctx).requests.send(req).is_ok();
        if !ok {
            self.error = Some("后台连接线程已退出，请重试".to_string());
        }
        ok
    }

    fn refresh(&mut self, ctx: &egui::Context, path: impl Into<String>) {
        let path = path.into();
        self.loading = true;
        self.send(ctx, FtpRequest::List { path });
    }

    /// 双击/打开远程文件：
    /// - 仅允许 `.md` / `.markdown`（后缀大小写不敏感，`.MD` 同样允许）；
    /// - 其他后缀直接提示「禁止打开」；
    /// - 允许时直接把请求交给后台线程：无弹窗下载到默认工作空间，
    ///   下载完成后通过 `pending_open` 交给主线程打开。
    fn open_entry(&mut self, ctx: &egui::Context, entry: &FtpEntry, workspace_dir: &Path) {
        let Some(req) = self.prepare_open(entry, workspace_dir) else {
            return;
        };
        if !self.send(ctx, req) {
            self.transfer = None;
            self.opening = None;
        }
    }

    /// 校验扩展名并生成「打开远程文档」的下载请求；校验失败时直接写入错误提示。
    fn prepare_open(&mut self, entry: &FtpEntry, workspace_dir: &Path) -> Option<FtpRequest> {
        self.selected = Some(entry.name.clone());
        if !is_openable_markdown(&entry.name) {
            self.notice = None;
            self.error = Some(format!(
                "禁止打开「{}」：仅支持打开 .md 文件",
                entry.name
            ));
            return None;
        }
        if self.transfer.is_some() || self.opening.is_some() {
            self.notice = None;
            self.error = Some("正在传输其他文件，请稍候再打开".to_string());
            return None;
        }
        let file_name = local_name_for(&entry.name);
        if let Err(e) = std::fs::create_dir_all(workspace_dir) {
            self.notice = None;
            self.error = Some(format!(
                "打开失败：无法创建工作空间 {}：{e}",
                workspace_dir.display()
            ));
            return None;
        }
        let local = workspace_dir.join(file_name);
        let remote = join_remote(&self.cwd, &entry.name);
        self.error = None;
        self.notice = None;
        self.transfer = Some(TransferView {
            kind: TransferKind::Download,
            name: entry.name.clone(),
            done: 0,
            total: entry.size,
            opening: true,
        });
        self.opening = Some(OpenJob {
            local: local.clone(),
        });
        Some(FtpRequest::Download {
            remote,
            local,
            total: entry.size,
        })
    }

    fn start_connect(&mut self, ctx: &egui::Context) {
        let host = self
            .host
            .trim()
            .trim_start_matches("ftp://")
            .trim_start_matches("FTP://")
            .trim_end_matches('/')
            .to_string();
        if host.is_empty() {
            self.error = Some("请填写服务器地址".to_string());
            return;
        }
        let port_text = self.port.trim();
        let port = match port_text.parse::<u16>() {
            Ok(p) if p > 0 => p,
            _ => {
                self.error = Some("端口号需为 1–65535 之间的数字".to_string());
                return;
            }
        };
        let username = self.username.trim().to_string();
        let initial = self.initial_dir.trim();
        let initial_dir = if initial.is_empty() {
            None
        } else {
            Some(initial.to_string())
        };
        self.error = None;
        self.notice = None;
        self.connecting = true;
        let password = std::mem::take(&mut self.password);
        self.send(
            ctx,
            FtpRequest::Connect {
                host,
                port,
                username,
                password,
                initial_dir,
            },
        );
    }

    /// 每帧消费后台线程事件。不依赖首页是否可见，离开首页后传输仍会继续。
    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        let events: Vec<FtpEvent> = match self.worker.as_ref() {
            Some(w) => w.events.try_iter().collect(),
            None => return,
        };
        for ev in events {
            self.apply_event(ctx, ev);
        }
    }

    fn apply_event(&mut self, ctx: &egui::Context, ev: FtpEvent) {
        match ev {
            FtpEvent::Connected {
                host,
                port,
                username,
                path,
                entries,
            } => {
                self.connected = true;
                self.connecting = false;
                self.loading = false;
                self.conn_host = host.clone();
                self.conn_port = port;
                self.conn_user = if username.trim().is_empty() {
                    "anonymous".to_string()
                } else {
                    username.clone()
                };
                self.cwd = path;
                self.entries = entries;
                self.selected = None;
                self.error = None;
                self.notice = Some("已连接服务器".to_string());
                let profile = FtpProfile {
                    host: host.trim().to_string(),
                    port,
                    username: username.trim().to_string(),
                    initial_dir: self.initial_dir.trim().to_string(),
                };
                if !profile.host.is_empty() {
                    self.profiles.retain(|p| {
                        !p.same_endpoint(&profile.host, profile.port, &profile.username)
                    });
                    self.profiles.insert(0, profile);
                    let _ = save_profiles(&self.profiles);
                }
            }
            FtpEvent::Listed { path, entries } => {
                self.cwd = path;
                self.entries = entries;
                self.loading = false;
                self.selected = None;
                self.error = None;
            }
            FtpEvent::Progress {
                kind,
                name,
                done,
                total,
            } => {
                if kind == TransferKind::Upload
                    && let Some(job) = self.workspace_upload.as_mut()
                {
                    job.done = done;
                    job.total = total;
                }
                let opening = kind == TransferKind::Download && self.opening.is_some();
                self.transfer = Some(TransferView {
                    kind,
                    name,
                    done,
                    total,
                    opening,
                });
            }
            FtpEvent::Transferred {
                kind,
                remote,
                local,
                bytes,
            } => {
                self.transfer = None;
                self.error = None;
                let name = remote.rsplit('/').next().unwrap_or(&remote);
                // 记录下载来源：以后在工作空间右键上传时优先回到这台服务器和这个目录。
                if kind == TransferKind::Download {
                    self.record_origin_from_conn(&local, &remote);
                }
                // 下载任务如果是「打开远程文档」，不走普通下载的完成提示，
                // 而是把落盘路径交给主线程打开成标签页。
                if kind == TransferKind::Download
                    && self
                        .opening
                        .as_ref()
                        .is_some_and(|job| job.local == local)
                {
                    self.opening = None;
                    self.pending_open = Some(local);
                    self.notice = Some(format!(
                        "已打开 {}（{}）",
                        name,
                        format_size(Some(bytes))
                    ));
                    return;
                }
                // 工作空间触发的上传完成：记录结果并更新来源目录。
                if kind == TransferKind::Upload
                    && let Some(job) = self.workspace_upload.clone()
                    && job.local == local
                    && job.remote == remote
                {
                    self.workspace_upload = None;
                    self.workspace_upload_result = Some(WorkspaceUploadResult::Done {
                        local: local.clone(),
                        remote: remote.clone(),
                        server_label: job.server_label.clone(),
                        bytes,
                    });
                    self.record_origin_with(
                        &local,
                        &remote,
                        &job.host,
                        job.port,
                        &job.username,
                    );
                }
                let label = match kind {
                    TransferKind::Download => {
                        format!("已下载 {}（{}）", name, format_size(Some(bytes)))
                    }
                    TransferKind::Upload => {
                        format!("已上传 {}（{}）", name, format_size(Some(bytes)))
                    }
                };
                self.notice = Some(label);
                if kind == TransferKind::Upload {
                    self.refresh(ctx, self.cwd.clone());
                }
            }
            FtpEvent::DirCreated { path } => {
                self.notice = Some(format!("已新建文件夹 {}", path));
                self.refresh(ctx, self.cwd.clone());
            }
            FtpEvent::Deleted { path } => {
                self.notice = Some(format!("已删除 {}", path));
                self.refresh(ctx, self.cwd.clone());
            }
            FtpEvent::Disconnected => {
                self.connected = false;
                self.connecting = false;
                self.loading = false;
                self.entries.clear();
                self.transfer = None;
                self.opening = None;
                self.selected = None;
                self.cwd = "/".to_string();
                self.notice = Some("已断开连接".to_string());
            }
            FtpEvent::Error { context, message } => {
                self.connecting = false;
                self.loading = false;
                let was_opening = self.opening.take().is_some();
                self.transfer = None;
                // 连接成功但目录列举失败不影响紧接着执行的上传，不算打开/上传承接错误。
                if context != "读取目录失败"
                    && self.workspace_upload.take().is_some()
                {
                    self.workspace_upload_result = Some(WorkspaceUploadResult::Failed(
                        format!("{context}：{message}"),
                    ));
                }
                self.error = Some(if was_opening {
                    format!("打开失败：{message}")
                } else {
                    format!("{context}：{message}")
                });
            }
        }
    }
}

/// 远程文件是否允许直接打开：只认 Markdown，后缀大小写不敏感（`.md` / `.MD` 都行）。
fn is_openable_markdown(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

/// 远程文件名落到本地工作空间时只取文件名部分，阻止 `../` 之类的路径穿越。
fn local_name_for(remote_name: &str) -> String {
    std::path::Path::new(remote_name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .unwrap_or("remote.md")
        .to_string()
}

pub(super) fn format_size(bytes: Option<u64>) -> String {
    let Some(bytes) = bytes else {
        return String::new();
    };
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

pub(super) fn progress_fraction(done: u64, total: Option<u64>) -> Option<f32> {
    total
        .filter(|t| *t > 0)
        .map(|t| (done as f32 / t as f32).clamp(0.0, 1.0))
}

/// 统一风格的按钮：主按钮绿底白字，次按钮描边，危险按钮红字。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BtnKind {
    Primary,
    Secondary,
    Danger,
}

pub(super) fn ftp_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    icon: Option<&str>,
    label: &str,
    kind: BtnKind,
    height: f32,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let font = egui::FontId::proportional(14.0);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), egui::Color32::WHITE)
        .size()
        .x;
    let icon_w = if icon.is_some() { 17.0 } else { 0.0 };
    let gap = if icon.is_some() { 6.0 } else { 0.0 };
    let w = (text_w + icon_w + gap + 26.0).max(46.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let (fill, stroke, fg) = match kind {
            BtnKind::Primary => {
                let fill = if hovered {
                    egui::Color32::from_rgb(24, 190, 108)
                } else {
                    FTP_GREEN
                };
                (fill, egui::Stroke::NONE, egui::Color32::WHITE)
            }
            BtnKind::Secondary => {
                let fill = if hovered { theme.code_bg } else { theme.panel };
                (fill, egui::Stroke::new(1.0, theme.border), theme.text)
            }
            BtnKind::Danger => {
                let fill = if hovered {
                    egui::Color32::from_rgba_unmultiplied(209, 73, 73, 26)
                } else {
                    egui::Color32::TRANSPARENT
                };
                (fill, egui::Stroke::new(1.0, theme.border), FTP_RED)
            }
        };
        let (fill, fg) = if enabled {
            (fill, fg)
        } else {
            (fill.gamma_multiply(0.55), fg.gamma_multiply(0.5))
        };
        let painter = ui.painter().clone();
        painter.rect_filled(rect, egui::CornerRadius::same(8), fill);
        if stroke != egui::Stroke::NONE {
            let s = if enabled {
                stroke
            } else {
                egui::Stroke::new(stroke.width, stroke.color.gamma_multiply(0.5))
            };
            painter.rect_stroke(
                rect,
                egui::CornerRadius::same(8),
                s,
                egui::StrokeKind::Inside,
            );
        }
        let start_x = rect.center().x - (text_w + icon_w + gap) * 0.5;
        if let Some(key) = icon {
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(start_x + icon_w * 0.5, rect.center().y),
                egui::vec2(17.0, 17.0),
            );
            icons.paint_ui(ui, icon_rect, key, 17.0, fg);
        }
        let galley = painter.layout_no_wrap(label.to_string(), font, fg);
        painter.galley(
            egui::pos2(
                start_x + icon_w + gap,
                rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            fg,
        );
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub(super) fn form_field(
    ui: &mut egui::Ui,
    theme: &Theme,
    label: &str,
    hint: &str,
    value: &mut String,
    password: bool,
    width: f32,
) -> egui::Response {
    ui.label(RichText::new(label).size(12.5).color(theme.dim));
    ui.add_space(4.0);
    let mut resp_out = None;
    egui::Frame::new()
        .fill(theme.bg)
        .stroke(egui::Stroke::new(1.0, theme.border))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width((width - 22.0).max(60.0));
            let resp = ui.add(
                egui::TextEdit::singleline(value)
                    .frame(egui::Frame::NONE)
                    .password(password)
                    .hint_text(
                        RichText::new(hint)
                            .size(13.5)
                            .color(theme.dim.gamma_multiply(0.75)),
                    )
                    .desired_width(ui.available_width()),
            );
            resp_out = Some(resp);
        });
    resp_out.expect("form_field 每帧都会渲染输入框")
}

fn profile_row(
    ui: &mut egui::Ui,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    profile: &FtpProfile,
    idx: usize,
) -> (bool, bool) {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 38.0), egui::Sense::click());
    let del_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 18.0, rect.center().y),
        egui::vec2(28.0, 28.0),
    );
    let del_resp = ui.interact(
        del_rect,
        ui.make_persistent_id(("ftp-profile-del", idx, &profile.host)),
        egui::Sense::click(),
    );
    if ui.is_rect_visible(rect) {
        let bg = if resp.hovered() {
            theme.dim.gamma_multiply(0.12)
        } else {
            theme.bg
        };
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(8), bg);
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 20.0, rect.center().y),
            egui::vec2(18.0, 18.0),
        );
        icons.paint_ui(ui, icon_rect, "arch:cloud", 16.0, FTP_GREEN);
        ui.painter().text(
            egui::pos2(rect.left() + 36.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            profile.display_name(),
            egui::FontId::proportional(14.0),
            theme.text,
        );
        if del_resp.hovered() {
            ui.painter().rect_filled(
                del_rect,
                egui::CornerRadius::same(6),
                theme.dim.gamma_multiply(0.14),
            );
        }
        icons.paint_ui(
            ui,
            del_rect.shrink(6.0),
            "arch:delete-bin-4-line",
            15.0,
            if del_resp.hovered() {
                FTP_RED
            } else {
                theme.dim
            },
        );
    }
    (
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked(),
        del_resp.clicked(),
    )
}

pub(super) fn status_banner(
    ui: &mut egui::Ui,
    _theme: &Theme,
    text: &str,
    is_error: bool,
    dismiss: &mut bool,
) {
    let color = if is_error { FTP_RED } else { FTP_GREEN };
    let fill = if is_error {
        egui::Color32::from_rgba_unmultiplied(209, 73, 73, 20)
    } else {
        egui::Color32::from_rgba_unmultiplied(16, 174, 96, 18)
    };
    egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.45)))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 2.0).max(0.0));
            ui.horizontal(|ui| {
                ui.label(RichText::new(text).size(13.5).color(color));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Label::new(RichText::new("×").size(16.0).color(color).strong())
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        *dismiss = true;
                    }
                });
            });
        });
}

pub(super) fn breadcrumb_link(ui: &mut egui::Ui, theme: &Theme, text: &str, active: bool) -> egui::Response {
    let font = egui::FontId::proportional(13.5);
    let color = if active { theme.text } else { theme.dim };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), color);
    let (rect, resp) =
        ui.allocate_exact_size(galley.size() + egui::vec2(10.0, 6.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(5),
                theme.dim.gamma_multiply(0.12),
            );
        }
        ui.painter()
            .galley(rect.min + egui::vec2(5.0, 3.0), galley, color);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn fit_name(
    painter: &egui::Painter,
    name: &str,
    font: egui::FontId,
    color: egui::Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let full = painter.layout_no_wrap(name.to_string(), font.clone(), color);
    if full.size().x <= max_w || max_w <= 12.0 {
        return full;
    }
    let mut chars: Vec<char> = name.chars().collect();
    while chars.len() > 2 {
        chars.pop();
        let candidate = format!("{}…", chars.iter().collect::<String>());
        let galley = painter.layout_no_wrap(candidate, font.clone(), color);
        if galley.size().x <= max_w {
            return galley;
        }
    }
    painter.layout_no_wrap("…".to_string(), font, color)
}

/// 「云文件」右侧页面：未连接时显示登录表单，连接后显示远程文件列表。
pub(super) fn ftp_page(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    state: &mut FtpUiState,
    workspace_dir: &Path,
) {
    state.ensure_profiles();
    if !state.connected {
        ftp_connect_page(ui, ctx, theme, icons, state);
    } else {
        ftp_browser_page(ui, ctx, theme, icons, state, workspace_dir);
    }
    ftp_dialogs(ctx, theme, icons, state);
}

fn ftp_connect_page(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    state: &mut FtpUiState,
) {
    let avail_w = ui.available_width();
    let card_w = (avail_w - 48.0).clamp(360.0, 560.0);
    let pad = ((avail_w - card_w) * 0.5).max(0.0);
    ui.add_space(22.0);
    ui.horizontal(|ui| {
        ui.add_space(pad);
        ui.vertical(|ui| {
            ui.set_width(card_w);

            // 页头：图标 + 标题 + 说明
            ui.horizontal(|ui| {
                let (icon_bg, _) =
                    ui.allocate_exact_size(egui::vec2(46.0, 46.0), egui::Sense::hover());
                ui.painter().rect_filled(
                    icon_bg,
                    egui::CornerRadius::same(12),
                    egui::Color32::from_rgba_unmultiplied(16, 174, 96, 22),
                );
                icons.paint_ui(ui, icon_bg.shrink(11.0), "arch:cloud", 24.0, FTP_GREEN);
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("连接远程服务器")
                            .size(23.0)
                            .strong()
                            .color(theme.text),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("通过 FTP 浏览远程目录，随时上传或下载文件")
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
                        ui.label(RichText::new("正在连接服务器…").size(13.5).color(FTP_GREEN));
                    });
                ui.add_space(10.0);
            }

            // 已保存的服务器
            if !state.profiles.is_empty() {
                ui.label(
                    RichText::new("已保存的服务器")
                        .size(13.0)
                        .strong()
                        .color(theme.dim),
                );
                ui.add_space(5.0);
                let mut remove_idx = None;
                for (i, profile) in state.profiles.iter().enumerate().take(4) {
                    let (clicked, deleted) = profile_row(ui, theme, icons, profile, i);
                    if deleted {
                        remove_idx = Some(i);
                    } else if clicked {
                        state.host = profile.host.clone();
                        state.port = profile.port.to_string();
                        state.username = profile.username.clone();
                        state.initial_dir = if profile.initial_dir.trim().is_empty() {
                            "/".to_string()
                        } else {
                            profile.initial_dir.clone()
                        };
                        state.error = None;
                    }
                    ui.add_space(4.0);
                }
                if let Some(i) = remove_idx {
                    state.profiles.remove(i);
                    let _ = save_profiles(&state.profiles);
                }
                ui.add_space(8.0);
            }

            // 登录表单卡片
            egui::Frame::new()
                .fill(theme.panel)
                .stroke(egui::Stroke::new(1.0, theme.border))
                .corner_radius(12.0)
                .inner_margin(egui::Margin::same(20))
                .show(ui, |ui| {
                    let inner_w = (ui.available_width() - 2.0).max(200.0);
                    ui.set_width(inner_w);
                    let port_w = 112.0_f32.min(inner_w * 0.3);
                    let host_w = (inner_w - port_w - 12.0).max(120.0);
                    let mut enter = false;

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(host_w);
                            let r = form_field(
                                ui,
                                theme,
                                "服务器地址",
                                "ftp.example.com 或 IP",
                                &mut state.host,
                                false,
                                host_w,
                            );
                            enter |= r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        });
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            ui.set_width(port_w);
                            let r =
                                form_field(ui, theme, "端口", "21", &mut state.port, false, port_w);
                            enter |= r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        });
                    });
                    ui.add_space(12.0);

                    let half = ((inner_w - 12.0) * 0.5).max(100.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(half);
                            let r = form_field(
                                ui,
                                theme,
                                "用户名",
                                "anonymous",
                                &mut state.username,
                                false,
                                half,
                            );
                            enter |= r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        });
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            ui.set_width(half);
                            let r = form_field(
                                ui,
                                theme,
                                "密码",
                                "仅本次连接使用",
                                &mut state.password,
                                true,
                                half,
                            );
                            enter |= r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        });
                    });
                    ui.add_space(12.0);

                    let r = form_field(
                        ui,
                        theme,
                        "初始目录（可选）",
                        "/",
                        &mut state.initial_dir,
                        false,
                        inner_w,
                    );
                    enter |= r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        let connect_enabled = !state.connecting;
                        let resp = ui
                            .add_enabled_ui(connect_enabled, |ui| {
                                ftp_button(
                                    ui,
                                    theme,
                                    icons,
                                    Some("arch:cloud"),
                                    if state.connecting {
                                        "正在连接…"
                                    } else {
                                        "连接服务器"
                                    },
                                    BtnKind::Primary,
                                    36.0,
                                )
                            })
                            .inner;
                        if (resp.clicked() && connect_enabled) || (enter && connect_enabled) {
                            state.start_connect(ctx);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new("密码不会保存到本地")
                                    .size(12.5)
                                    .color(theme.dim),
                            );
                        });
                    });
                });

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                icons.paint_ui(
                    ui,
                    egui::Rect::from_center_size(
                        ui.cursor().min + egui::vec2(8.0, 8.0),
                        egui::vec2(15.0, 15.0),
                    ),
                    "arch:cloud",
                    15.0,
                    theme.dim,
                );
                ui.add_space(20.0);
                ui.label(
                    RichText::new("连接成功后会在当前目录下列出文件和文件夹")
                        .size(12.5)
                        .color(theme.dim),
                );
            });
        });
    });
}

fn ftp_browser_page(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    state: &mut FtpUiState,
    workspace_dir: &Path,
) {
    // ---------- 顶部：服务器信息 + 断开 ----------
    ui.horizontal(|ui| {
        let (dot, _) = ui.allocate_exact_size(egui::vec2(14.0, 24.0), egui::Sense::hover());
        ui.painter().circle_filled(dot.center(), 5.0, FTP_GREEN);
        ui.label(
            RichText::new(format!(
                "{}@{}:{}",
                state.conn_user, state.conn_host, state.conn_port
            ))
            .size(17.0)
            .strong()
            .color(theme.text),
        );
        ui.add_space(6.0);
        ui.label(RichText::new("FTP").size(12.5).color(theme.dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ftp_button(ui, theme, icons, None, "断开连接", BtnKind::Danger, 32.0).clicked() {
                state.notice = None;
                state.error = None;
                state.send(ctx, FtpRequest::Disconnect);
            }
        });
    });
    ui.add_space(8.0);

    // ---------- 工具栏 ----------
    let can_up = state.cwd != "/";
    ui.horizontal(|ui| {
        let up_enabled = can_up && !state.loading;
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
            let parent = parent_remote(&state.cwd);
            state.refresh(ctx, parent);
        }
        let refresh_resp = ui
            .add_enabled_ui(!state.loading, |ui| {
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
        if refresh_resp.clicked() && !state.loading {
            state.refresh(ctx, "/");
        }
        let refresh_resp2 = ui
            .add_enabled_ui(!state.loading, |ui| {
                ftp_button(ui, theme, icons, None, "刷新", BtnKind::Secondary, 32.0)
            })
            .inner;
        if refresh_resp2.clicked() && !state.loading {
            state.refresh(ctx, state.cwd.clone());
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let upload_enabled = !state.loading && state.transfer.is_none();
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
                    let remote = join_remote(&state.cwd, &name);
                    state.error = None;
                    state.notice = None;
                    state.transfer = Some(TransferView {
                        kind: TransferKind::Upload,
                        name: name.clone(),
                        done: 0,
                        total: local.metadata().ok().map(|m| m.len()),
                        opening: false,
                    });
                    state.opening = None;
                    state.send(ctx, FtpRequest::Upload { local, remote });
                }
            }
            let mkdir_enabled = !state.loading && state.transfer.is_none();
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
                let mut target: Option<String> = None;
                let root_active = state.cwd == "/";
                if breadcrumb_link(ui, theme, "/", root_active).clicked() && !root_active {
                    target = Some("/".to_string());
                }
                let mut acc = String::new();
                let segments: Vec<&str> = state
                    .cwd
                    .trim_matches('/')
                    .split('/')
                    .filter(|s| !s.is_empty())
                    .collect();
                for (i, seg) in segments.iter().enumerate() {
                    acc.push('/');
                    acc.push_str(seg);
                    ui.label(RichText::new("/").size(13.0).color(theme.dim));
                    let is_last = i + 1 == segments.len();
                    if breadcrumb_link(ui, theme, seg, is_last).clicked() && !is_last {
                        target = Some(acc.clone());
                    }
                }
                if let Some(path) = target {
                    state.refresh(ctx, path);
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

    // ---------- 传输进度 ----------
    if let Some(t) = state.transfer.clone() {
        egui::Frame::new()
            .fill(theme.panel)
            .stroke(egui::Stroke::new(1.0, theme.border))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width((ui.available_width() - 2.0).max(0.0));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if t.opening {
                            format!("正在打开 {}", t.name)
                        } else {
                            format!("正在{} {}", t.kind.label(), t.name)
                        })
                        .size(13.0)
                        .color(theme.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let right = match progress_fraction(t.done, t.total) {
                            Some(f) => format!(
                                "{} / {} ({:.0}%)",
                                format_size(Some(t.done)),
                                format_size(t.total),
                                f * 100.0
                            ),
                            None => format!("已传 {}", format_size(Some(t.done))),
                        };
                        ui.label(RichText::new(right).size(12.5).color(theme.dim));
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
                let frac = progress_fraction(t.done, t.total).unwrap_or(0.0);
                if frac > 0.0 {
                    let filled = egui::Rect::from_min_size(
                        bar.min,
                        egui::vec2((bar.width() * frac).max(3.0), bar.height()),
                    );
                    ui.painter()
                        .rect_filled(filled, egui::CornerRadius::same(3), FTP_GREEN);
                }
            });
        ui.add_space(8.0);
    }

    // ---------- 文件列表 ----------
    let mut enter_dir: Option<String> = None;
    let mut open_file: Option<FtpEntry> = None;
    let mut download_file: Option<FtpEntry> = None;
    let mut delete_target: Option<(String, bool, String)> = None;

    egui::Frame::new()
        .fill(theme.panel)
        .stroke(egui::Stroke::new(1.0, theme.border))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            let w = (ui.available_width() - 2.0).max(200.0);
            ui.set_width(w);
            let show_meta = w >= 520.0;
            let show_size = w >= 360.0;
            let modified_w = if show_meta { 138.0 } else { 0.0 };
            let size_w = if show_size { 82.0 } else { 0.0 };
            let actions_w = 78.0;

            // 表头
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
                let x = head_rect.right() - actions_w - modified_w - size_w + 4.0;
                ui.painter().text(
                    egui::pos2(x, head_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "大小",
                    head_font.clone(),
                    dim,
                );
            }
            if show_meta {
                let x = head_rect.right() - actions_w - modified_w + 4.0;
                ui.painter().text(
                    egui::pos2(x, head_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "修改时间",
                    head_font.clone(),
                    dim,
                );
            }
            ui.painter().text(
                egui::pos2(head_rect.right() - actions_w * 0.5, head_rect.center().y),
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

            // 行之间做视口裁剪，目录很大时也不至于每帧全画一遍。
            let row_h = 40.0;
            let viewport = ui.clip_rect().expand2(egui::vec2(0.0, row_h * 2.0));
            for (idx, entry) in state.entries.iter().enumerate() {
                let row_top = ui.cursor().min.y;
                let row_rect_guess = egui::Rect::from_min_size(
                    egui::pos2(ui.cursor().min.x, row_top),
                    egui::vec2(w, row_h),
                );
                if !viewport.intersects(row_rect_guess) {
                    ui.add_space(row_h);
                    continue;
                }
                let selected = state.selected.as_deref() == Some(entry.name.as_str());
                let (rect, row_resp) =
                    ui.allocate_exact_size(egui::vec2(w, row_h), egui::Sense::click());
                let actions_left = rect.right() - actions_w;
                let dl_rect = egui::Rect::from_center_size(
                    egui::pos2(actions_left + 22.0, rect.center().y),
                    egui::vec2(28.0, 28.0),
                );
                let del_rect = egui::Rect::from_center_size(
                    egui::pos2(actions_left + 54.0, rect.center().y),
                    egui::vec2(28.0, 28.0),
                );
                let dl_resp = if entry.kind != EntryKind::Dir {
                    Some(ui.interact(
                        dl_rect,
                        ui.make_persistent_id(("ftp-dl", idx, &entry.name)),
                        egui::Sense::click(),
                    ))
                } else {
                    None
                };
                let del_resp = ui.interact(
                    del_rect,
                    ui.make_persistent_id(("ftp-del", idx, &entry.name)),
                    egui::Sense::click(),
                );

                let painter = ui.painter().clone();
                if selected {
                    painter.rect_filled(
                        rect,
                        egui::CornerRadius::same(6),
                        egui::Color32::from_rgba_unmultiplied(16, 174, 96, 20),
                    );
                } else if row_resp.hovered() {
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
                if entry.kind == EntryKind::Dir {
                    icons.paint_ui(ui, icon_rect, "arch:folder-4-line", 18.0, FTP_FOLDER);
                } else {
                    let tint = if entry.name.to_ascii_lowercase().ends_with(".md")
                        || entry.name.to_ascii_lowercase().ends_with(".markdown")
                    {
                        theme.accent
                    } else {
                        theme.dim
                    };
                    icons.paint_ui(ui, icon_rect, "arch:file-3-line", 18.0, tint);
                }

                let name_right = rect.right() - actions_w - modified_w - size_w - 4.0;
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
                    let size_text = if entry.kind == EntryKind::Dir {
                        "—".to_string()
                    } else {
                        format_size(entry.size)
                    };
                    let x = rect.right() - actions_w - modified_w - size_w + 4.0;
                    painter.text(
                        egui::pos2(x, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        size_text,
                        egui::FontId::proportional(12.5),
                        theme.dim,
                    );
                }
                if show_meta {
                    let x = rect.right() - actions_w - modified_w + 4.0;
                    let modified = match &entry.modified {
                        Some(v) if !v.is_empty() => v.clone(),
                        _ => "—".to_string(),
                    };
                    painter.text(
                        egui::pos2(x, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        modified,
                        egui::FontId::proportional(12.0),
                        theme.dim,
                    );
                }

                if let Some(dl) = &dl_resp {
                    if dl.hovered() {
                        painter.rect_filled(
                            dl_rect,
                            egui::CornerRadius::same(6),
                            theme.dim.gamma_multiply(0.14),
                        );
                    }
                    icons.paint_ui(
                        ui,
                        dl_rect.shrink(6.0),
                        "arch:arrow-down-s-line",
                        16.0,
                        if dl.hovered() { theme.text } else { theme.dim },
                    );
                }
                if del_resp.hovered() {
                    painter.rect_filled(
                        del_rect,
                        egui::CornerRadius::same(6),
                        egui::Color32::from_rgba_unmultiplied(209, 73, 73, 26),
                    );
                }
                icons.paint_ui(
                    ui,
                    del_rect.shrink(6.0),
                    "arch:delete-bin-4-line",
                    16.0,
                    if del_resp.hovered() {
                        FTP_RED
                    } else {
                        theme.dim
                    },
                );

                // 行分隔线
                painter.line_segment(
                    [
                        egui::pos2(rect.left() + 8.0, rect.bottom()),
                        egui::pos2(rect.right() - 8.0, rect.bottom()),
                    ],
                    egui::Stroke::new(1.0, theme.border.gamma_multiply(0.55)),
                );

                let dl_clicked = dl_resp.as_ref().map(|r| r.clicked()).unwrap_or(false);
                if dl_clicked {
                    download_file = Some(entry.clone());
                } else if del_resp.clicked() {
                    delete_target = Some((
                        join_remote(&state.cwd, &entry.name),
                        entry.kind == EntryKind::Dir,
                        entry.name.clone(),
                    ));
                } else if row_resp.clicked() || row_resp.double_clicked() {
                    if entry.kind == EntryKind::Dir {
                        enter_dir = Some(join_remote(&state.cwd, &entry.name));
                    } else {
                        state.selected = Some(entry.name.clone());
                        if row_resp.double_clicked() {
                            // 双击文件 = 打开：.md / .MD 无弹窗下载到默认工作空间后
                            // 自动用标签页打开；其他后缀由 open_entry 提示禁止打开。
                            open_file = Some(entry.clone());
                        }
                    }
                }
            }
        });

    if let Some(path) = enter_dir {
        state.refresh(ctx, path);
    }
    if let Some(entry) = open_file {
        state.open_entry(ctx, &entry, workspace_dir);
    }
    if let Some(entry) = download_file {
        if state.transfer.is_some() || state.opening.is_some() {
            state.notice = None;
            state.error = Some("正在传输其他文件，请稍候再下载".to_string());
        } else {
            let remote = join_remote(&state.cwd, &entry.name);
            if let Some(local) = rfd::FileDialog::new()
                .set_file_name(&entry.name)
                .save_file()
            {
                let name = entry.name.clone();
                state.error = None;
                state.notice = None;
                state.transfer = Some(TransferView {
                    kind: TransferKind::Download,
                    name,
                    done: 0,
                    total: entry.size,
                    opening: false,
                });
                state.opening = None;
                state.send(
                    ctx,
                    FtpRequest::Download {
                        remote,
                        local,
                        total: entry.size,
                    },
                );
            }
        }
    }
    if let Some(target) = delete_target {
        state.delete_target = Some(target);
    }

    if state.entries.len() > 0 {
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
                RichText::new("单击文件夹进入目录；双击 .md 文件直接打开；点击右侧图标下载或删除")
                    .size(12.5)
                    .color(theme.dim),
            );
        });
    }
}

fn ftp_dialogs(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut crate::icons::IconCache,
    state: &mut FtpUiState,
) {
    // 新建文件夹
    if state.mkdir_open {
        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        let mut name = std::mem::take(&mut state.mkdir_name);
        let mut local_err: Option<String> = None;
        egui::Window::new("新建文件夹")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(320.0);
                ui.label(
                    RichText::new(format!("将在 {} 下创建文件夹", state.cwd))
                        .size(12.5)
                        .color(theme.dim),
                );
                ui.add_space(8.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut name)
                        .hint_text("文件夹名称")
                        .desired_width(296.0),
                );
                let trimmed_now = name.trim().to_string();
                let invalid_reason = if trimmed_now.is_empty() {
                    Some("请输入文件夹名称")
                } else if trimmed_now.contains('/') || trimmed_now.contains('\\') {
                    Some("文件夹名称不能包含斜杠")
                } else {
                    None
                };
                let try_confirm = resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if invalid_reason.is_some() && try_confirm {
                    local_err = invalid_reason.map(str::to_string);
                }
                if let Some(err) = &local_err {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(12.0).color(FTP_RED));
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let ok = ui
                        .add_enabled_ui(!trimmed_now.is_empty(), |ui| {
                            ftp_button(ui, theme, icons, None, "创建", BtnKind::Primary, 30.0)
                        })
                        .inner;
                    if ok.clicked() && !trimmed_now.is_empty() {
                        if let Some(reason) = invalid_reason {
                            local_err = Some(reason.to_string());
                        } else {
                            confirm = true;
                        }
                    }
                    if ftp_button(ui, theme, icons, None, "取消", BtnKind::Secondary, 30.0)
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });
        let trimmed = name.trim().to_string();
        if confirm && !trimmed.is_empty() && !trimmed.contains('/') && !trimmed.contains('\\') {
            let path = join_remote(&state.cwd, &trimmed);
            state.error = None;
            state.notice = None;
            state.send(ctx, FtpRequest::CreateDir { path });
            state.mkdir_open = false;
            name.clear();
        }
        if cancel || !open {
            state.mkdir_open = false;
            name.clear();
        }
        state.mkdir_name = name;
    }

    // 删除确认
    if let Some((path, is_dir, name)) = state.delete_target.clone() {
        let mut open = true;
        let mut cancel = false;
        let mut confirm = false;
        egui::Window::new("确认删除")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(320.0);
                ui.label(
                    RichText::new(if is_dir {
                        format!("确定要删除远程文件夹「{name}」吗？")
                    } else {
                        format!("确定要删除远程文件「{name}」吗？")
                    })
                    .size(14.0)
                    .color(theme.text),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new("此操作不可撤销。")
                        .size(12.5)
                        .color(theme.dim),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ftp_button(ui, theme, icons, None, "删除", BtnKind::Danger, 30.0).clicked()
                    {
                        confirm = true;
                    }
                    if ftp_button(ui, theme, icons, None, "取消", BtnKind::Secondary, 30.0)
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });
        if confirm {
            state.error = None;
            state.notice = None;
            state.send(ctx, FtpRequest::Delete { path, is_dir });
            state.delete_target = None;
        } else if cancel || !open {
            state.delete_target = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, kind: EntryKind, size: Option<u64>) -> FtpEntry {
        FtpEntry {
            name: name.to_string(),
            kind,
            size,
            modified: None,
        }
    }

    fn temp_ws(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "markd-ftp-open-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn open_rejects_non_markdown_and_allows_md_case_insensitive() {
        let dir = temp_ws("ext");
        let mut state = FtpUiState::default();
        state.seed_connected_for_test("/home/ftpuser", Vec::new());

        // 非 .md 后缀：禁止打开，不产生传输任务。
        let txt = entry("readme.txt", EntryKind::File, Some(12));
        assert!(state.prepare_open(&txt, &dir).is_none());
        assert!(
            state.error.as_deref().unwrap_or("").contains("禁止打开"),
            "非 md 文件应提示禁止打开，实际提示：{:?}",
            state.error
        );
        assert!(state.transfer.is_none());
        assert!(state.opening.is_none());
        assert!(!dir.join("readme.txt").exists());

        // 大写 .MD 也允许，并且无弹窗直接进入后台下载打开流程。
        let md = entry("提示词.MD", EntryKind::File, Some(120));
        let req = state.prepare_open(&md, &dir);
        assert!(req.is_some(), "大写 .MD 应允许直接打开");
        assert!(state.error.is_none());
        let transfer = state.transfer.as_ref().expect("应显示打开进度");
        assert!(transfer.opening, "进度条应显示「正在打开」");
        assert_eq!(transfer.name, "提示词.MD");
        assert_eq!(transfer.done, 0);
        assert_eq!(transfer.total, Some(120));
        match req.unwrap() {
            FtpRequest::Download {
                remote,
                local,
                total,
            } => {
                assert_eq!(remote, "/home/ftpuser/提示词.MD");
                assert_eq!(local, dir.join("提示词.MD"));
                assert_eq!(total, Some(120));
            }
            _ => panic!("应以 Download 请求在后台下载远程文档"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_progress_then_completion_queues_pending_open() {
        let dir = temp_ws("progress");
        let ctx = egui::Context::default();
        let mut state = FtpUiState::default();
        state.seed_connected_for_test("/docs", Vec::new());
        let md = entry("notes.md", EntryKind::File, Some(200));
        let local = dir.join("notes.md");
        assert!(state.prepare_open(&md, &dir).is_some());

        // 进度事件刷新百分比，并且仍保留「正在打开」状态。
        state.apply_event(
            &ctx,
            FtpEvent::Progress {
                kind: TransferKind::Download,
                name: "notes.md".to_string(),
                done: 80,
                total: Some(200),
            },
        );
        let t = state.transfer.as_ref().expect("进度条应保留");
        assert!(t.opening, "下载进度中应继续标记为打开任务");
        assert_eq!(t.done, 80);
        assert_eq!(progress_fraction(t.done, t.total), Some(0.4));

        // 下载完成：不是普通下载提示，而是排入待打开队列。
        state.apply_event(
            &ctx,
            FtpEvent::Transferred {
                kind: TransferKind::Download,
                remote: "/docs/notes.md".to_string(),
                local: local.clone(),
                bytes: 200,
            },
        );
        assert!(state.transfer.is_none());
        assert!(state.opening.is_none());
        assert_eq!(state.pending_open.as_deref(), Some(local.as_path()));
        assert_eq!(state.take_pending_open(), Some(local));
        assert!(state.take_pending_open().is_none(), "待打开路径只能消费一次");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_failure_clears_progress_and_reports_open_error() {
        let dir = temp_ws("error");
        let ctx = egui::Context::default();
        let mut state = FtpUiState::default();
        state.seed_connected_for_test("/docs", Vec::new());
        let md = entry("book.markdown", EntryKind::File, None);
        assert!(state.prepare_open(&md, &dir).is_some());
        state.apply_event(
            &ctx,
            FtpEvent::Error {
                context: "下载失败".to_string(),
                message: "连接中断".to_string(),
            },
        );
        assert!(state.transfer.is_none(), "失败后应关闭进度条");
        assert!(state.opening.is_none());
        assert!(state.pending_open.is_none(), "失败不应触发打开");
        let err = state.error.as_deref().unwrap_or("");
        assert!(err.contains("打开失败"), "错误应标注为打开失败：{err}");
        assert!(err.contains("连接中断"), "错误应保留底层原因：{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn workspace_upload_success_updates_origin_and_returns_done() {
        let dir = temp_ws("ws-upload-ok");
        std::fs::create_dir_all(&dir).unwrap();
        let local = dir.join("notes.md");
        std::fs::write(&local, "# Note").unwrap();
        let ctx = egui::Context::default();
        let mut state = FtpUiState::default();
        state.seed_connected_endpoint_for_test("192.168.10.100", 21, "root", "/docs");
        state.set_workspace_upload_for_test(
            local.clone(),
            "/home/ftpuser/notes.md".to_string(),
            "192.168.10.100",
            21,
            "root",
            "/home/ftpuser",
        );

        state.apply_event(
            &ctx,
            FtpEvent::Progress {
                kind: TransferKind::Upload,
                name: "notes.md".to_string(),
                done: 50,
                total: Some(100),
            },
        );
        let info = state.workspace_upload_info().expect("上传中应可读到进度");
        assert_eq!(info.done, 50);
        assert_eq!(info.total, Some(100));
        assert!(state.workspace_upload_pending_for_test());

        state.apply_event(
            &ctx,
            FtpEvent::Transferred {
                kind: TransferKind::Upload,
                remote: "/home/ftpuser/notes.md".to_string(),
                local: local.clone(),
                bytes: 100,
            },
        );
        assert!(!state.workspace_upload_pending_for_test(), "完成后应清空任务");
        match state.take_workspace_upload_result() {
            Some(WorkspaceUploadResult::Done { remote, bytes, .. }) => {
                assert_eq!(remote, "/home/ftpuser/notes.md");
                assert_eq!(bytes, 100);
            }
            other => panic!("应返回 Done 结果，实际：{:?}", other.is_some()),
        }
        let origin = state.origin_for(&local).expect("上传成功应更新来源");
        assert_eq!(origin.host, "192.168.10.100");
        assert_eq!(origin.port, 21);
        assert_eq!(origin.username, "root");
        assert_eq!(origin.remote_dir, "/home/ftpuser");
        // 同一任务的结果只消费一次。
        assert!(state.take_workspace_upload_result().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn workspace_upload_failure_clears_job_and_reports_failed() {
        let dir = temp_ws("ws-upload-err");
        std::fs::create_dir_all(&dir).unwrap();
        let local = dir.join("notes.md");
        std::fs::write(&local, "# Note").unwrap();
        let ctx = egui::Context::default();
        let mut state = FtpUiState::default();
        state.seed_connected_endpoint_for_test("192.168.10.100", 21, "root", "/docs");
        state.set_workspace_upload_for_test(
            local.clone(),
            "/docs/notes.md".to_string(),
            "192.168.10.100",
            21,
            "root",
            "/docs",
        );
        state.apply_event(
            &ctx,
            FtpEvent::Error {
                context: "上传失败".to_string(),
                message: "550 Permission denied".to_string(),
            },
        );
        assert!(!state.workspace_upload_pending_for_test());
        match state.take_workspace_upload_result() {
            Some(WorkspaceUploadResult::Failed(msg)) => {
                assert!(msg.contains("上传失败"), "应保留失败上下文：{msg}");
                assert!(msg.contains("Permission denied"), "应保留底层原因：{msg}");
            }
            other => panic!("应返回 Failed 结果，实际：{:?}", other.is_some()),
        }
        assert!(state.error.as_deref().unwrap_or("").contains("Permission denied"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn connect_list_error_does_not_fail_pending_workspace_upload() {
        let dir = temp_ws("ws-upload-list");
        std::fs::create_dir_all(&dir).unwrap();
        let local = dir.join("notes.md");
        std::fs::write(&local, "# Note").unwrap();
        let ctx = egui::Context::default();
        let mut state = FtpUiState::default();
        state.set_workspace_upload_for_test(
            local.clone(),
            "/docs/notes.md".to_string(),
            "192.168.10.100",
            21,
            "root",
            "/docs",
        );
        state.apply_event(
            &ctx,
            FtpEvent::Error {
                context: "读取目录失败".to_string(),
                message: "550 no list".to_string(),
            },
        );
        assert!(
            state.workspace_upload_pending_for_test(),
            "连接成功后的目录列举失败不应中断紧接着执行的上传"
        );
        assert!(state.take_workspace_upload_result().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_local_name_strips_paths() {
        assert_eq!(local_name_for("../evil.md"), "evil.md");
        assert_eq!(local_name_for(".."), "remote.md");
        assert!(is_openable_markdown("a.MD"));
        assert!(is_openable_markdown("a.Markdown"));
        assert!(!is_openable_markdown("a.md.txt"));
        assert!(!is_openable_markdown("a.png"));
    }
}
