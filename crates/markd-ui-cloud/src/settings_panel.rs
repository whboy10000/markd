//! 设置页「云盘」分组（设计文档 7.4）：同步选项 + 自定义云盘提供方管理。

use std::sync::mpsc::Receiver;
use std::time::Duration;

use egui::{Align2, Color32, CornerRadius, FontId, RichText, Stroke, Ui};
use markd_core_cloud::model::{OFFICIAL_PROVIDER_ID, ProviderConfig, ProviderKind};
use markd_core_cloud::paths::CloudPaths;
use markd_core_cloud::worker::CloudRequest;
use markd_core_cloud::{CacheStats, ProbeReport};
use markd_core_media::workspace::Config;
use markd_core_theme::theme::Theme;

use crate::state::{SharedHandle, probe_provider};
use crate::store;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormKind {
    LocalDir,
    WebDav,
    S3,
    Sftp,
}

impl FormKind {
    fn label(self) -> &'static str {
        match self {
            FormKind::LocalDir => "本地挂载目录（NAS / SMB / NFS）",
            FormKind::WebDav => "WebDAV（群晖 / 威联通 / Nextcloud / Alist）",
            FormKind::S3 => "S3 兼容对象存储（OSS / TOS / COS / MinIO / R2）",
            FormKind::Sftp => "SFTP（自有 Linux 服务器 / 开启 SSH 的 NAS）",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AddForm {
    pub kind: FormKind,
    /// 正在编辑的已有提供方 id（空 = 新建）。
    pub editing: String,
    pub name: String,
    pub endpoint: String,
    pub root: String,
    pub port: String,
    pub username: String,
    pub secret: String,
    pub bucket: String,
    pub region: String,
    pub access_key: String,
    pub path_style: bool,
    pub private_key_path: String,
    pub root_prefix: String,
    pub user_dir: String,
}

impl Default for AddForm {
    fn default() -> Self {
        Self {
            kind: FormKind::LocalDir,
            editing: String::new(),
            name: String::new(),
            endpoint: String::new(),
            root: String::new(),
            port: "22".into(),
            username: String::new(),
            secret: String::new(),
            bucket: String::new(),
            region: String::new(),
            access_key: String::new(),
            path_style: true,
            private_key_path: String::new(),
            root_prefix: "Markd".into(),
            user_dir: String::new(),
        }
    }
}

impl AddForm {
    fn from_provider(cfg: &ProviderConfig, secret: &str) -> Self {
        let mut f = AddForm {
            editing: cfg.id.clone(),
            name: cfg.name.clone(),
            secret: secret.to_string(),
            ..Default::default()
        };
        match &cfg.kind {
            ProviderKind::LocalDir {
                root,
                root_prefix,
                user_dir,
            } => {
                f.kind = FormKind::LocalDir;
                f.root = root.clone();
                f.root_prefix = root_prefix.clone();
                f.user_dir = user_dir.clone();
            }
            ProviderKind::WebDav {
                endpoint,
                root,
                root_prefix,
                user_dir,
                username,
            } => {
                f.kind = FormKind::WebDav;
                f.endpoint = endpoint.clone();
                f.root = root.clone();
                f.root_prefix = root_prefix.clone();
                f.user_dir = user_dir.clone();
                f.username = username.clone();
            }
            ProviderKind::S3 {
                endpoint,
                bucket,
                region,
                path_style,
                access_key_id,
                root_prefix,
                user_dir,
            } => {
                f.kind = FormKind::S3;
                f.endpoint = endpoint.clone();
                f.bucket = bucket.clone();
                f.region = region.clone();
                f.path_style = *path_style;
                f.access_key = access_key_id.clone();
                f.root_prefix = root_prefix.clone();
                f.user_dir = user_dir.clone();
            }
            ProviderKind::Sftp {
                endpoint,
                port,
                root,
                root_prefix,
                user_dir,
                username,
                private_key_path,
            } => {
                f.kind = FormKind::Sftp;
                f.endpoint = endpoint.clone();
                f.port = port.to_string();
                f.root = root.clone();
                f.root_prefix = root_prefix.clone();
                f.user_dir = user_dir.clone();
                f.username = username.clone();
                f.private_key_path = private_key_path.clone().unwrap_or_default();
            }
            ProviderKind::Official { .. } => {}
        }
        f
    }

    fn build(&self, id: String, paths: &CloudPaths) -> Result<ProviderConfig, String> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err("请填写云盘名称（例如「家里 NAS」）".into());
        }
        let user_dir = {
            let u = self.user_dir.trim().to_string();
            if u.is_empty() {
                store::suggested_user_dir(paths)
            } else {
                if u.contains('/') || u.contains('\\') || u == "." || u == ".." {
                    return Err("用户目录名不能包含斜杠或 ..".into());
                }
                u
            }
        };
        let prefix = if self.root_prefix.trim().is_empty() {
            "Markd".to_string()
        } else {
            self.root_prefix.trim().trim_matches('/').to_string()
        };
        let kind = match self.kind {
            FormKind::LocalDir => {
                if self.root.trim().is_empty() {
                    return Err("请填写本地目录路径".into());
                }
                ProviderKind::LocalDir {
                    root: self.root.trim().to_string(),
                    root_prefix: prefix,
                    user_dir,
                }
            }
            FormKind::WebDav => {
                if self.endpoint.trim().is_empty() {
                    return Err("请填写 WebDAV 地址（如 https://nas.example.com/dav）".into());
                }
                ProviderKind::WebDav {
                    endpoint: self.endpoint.trim().trim_end_matches('/').to_string(),
                    root: self.root.trim().trim_matches('/').to_string(),
                    root_prefix: prefix,
                    user_dir,
                    username: self.username.trim().to_string(),
                }
            }
            FormKind::S3 => {
                if self.endpoint.trim().is_empty() || self.bucket.trim().is_empty() {
                    return Err("请填写 S3 端点地址与 Bucket".into());
                }
                ProviderKind::S3 {
                    endpoint: self.endpoint.trim().trim_end_matches('/').to_string(),
                    bucket: self.bucket.trim().to_string(),
                    region: self.region.trim().to_string(),
                    path_style: self.path_style,
                    access_key_id: self.access_key.trim().to_string(),
                    root_prefix: prefix,
                    user_dir,
                }
            }
            FormKind::Sftp => {
                if self.endpoint.trim().is_empty() {
                    return Err("请填写 SFTP 主机地址".into());
                }
                let port: u16 = self
                    .port
                    .trim()
                    .parse()
                    .map_err(|_| "端口必须是数字（默认 22）".to_string())?;
                let pk = self.private_key_path.trim();
                ProviderKind::Sftp {
                    endpoint: self.endpoint.trim().to_string(),
                    port,
                    root: self.root.trim().trim_matches('/').to_string(),
                    root_prefix: prefix,
                    user_dir,
                    username: self.username.trim().to_string(),
                    private_key_path: if pk.is_empty() {
                        None
                    } else {
                        Some(pk.to_string())
                    },
                }
            }
        };
        Ok(ProviderConfig {
            id,
            name,
            kind,
            lan_endpoint: None,
        })
    }
}

pub struct CloudSettingsPanel {
    paths: CloudPaths,
    loaded: bool,
    providers: Vec<(ProviderConfig, String)>,
    /// 主云盘 id（空串 = Markd 官方云盘）。
    primary: String,
    /// 官方云盘是否作为备份目标（主云盘为官方时恒为 false）。
    official_backup: bool,
    /// 每个自定义云盘是否作为备份目标。
    provider_backups: std::collections::HashMap<String, bool>,
    pub form: AddForm,
    probe_rx: Option<Receiver<Result<ProbeReport, String>>>,
    probe_for: Option<String>,
    probe_kind: ProbeKind,
    /// 主应用每帧同步的官方云盘上下文（测试连接与同步用）。
    official_base_url: String,
    official_token: Option<String>,
    official_device_id: String,
    /// 已发出「初始化用户目录」、等待后台回传结果的提供方：(provider_id, 名称)。
    init_pending: Option<(String, String)>,
    /// 操作结果轻弹窗（测试连接 / 初始化目录 / 设为当前等），自动消失。
    popup: Option<ActionPopup>,
    /// 需要主应用转交给云盘后台线程的请求（初始化用户目录）。
    pending_requests: Vec<CloudRequest>,
    pub cache_msg: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PopupKind {
    Loading,
    Success,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProbeKind {
    Provider,
    Official,
}

#[derive(Clone)]
struct ActionPopup {
    kind: PopupKind,
    title: String,
    subtitle: String,
    details: Vec<String>,
    /// 首次绘制时的 egui 时间（秒）；用于自动消失计时。
    born: Option<f64>,
    hold: f32,
}

impl ActionPopup {
    fn loading(title: impl Into<String>, subtitle: impl Into<String>) -> Self {
        Self {
            kind: PopupKind::Loading,
            title: title.into(),
            subtitle: subtitle.into(),
            details: Vec::new(),
            born: None,
            hold: f32::INFINITY,
        }
    }
    fn success(title: impl Into<String>, subtitle: impl Into<String>) -> Self {
        Self {
            kind: PopupKind::Success,
            title: title.into(),
            subtitle: subtitle.into(),
            details: Vec::new(),
            born: None,
            hold: 3.6,
        }
    }
    fn error(title: impl Into<String>, subtitle: impl Into<String>, details: Vec<String>) -> Self {
        Self {
            kind: PopupKind::Error,
            title: title.into(),
            subtitle: subtitle.into(),
            details,
            born: None,
            hold: 8.0,
        }
    }
}

impl Default for CloudSettingsPanel {
    fn default() -> Self {
        Self {
            paths: CloudPaths::default_paths(),
            loaded: false,
            providers: Vec::new(),
            primary: String::new(),
            official_backup: false,
            provider_backups: std::collections::HashMap::new(),
            form: AddForm::default(),
            probe_rx: None,
            probe_for: None,
            probe_kind: ProbeKind::Provider,
            official_base_url: String::new(),
            official_token: None,
            official_device_id: String::new(),
            init_pending: None,
            popup: None,
            pending_requests: Vec::new(),
            cache_msg: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CloudButtonKind {
    Primary,
    Secondary,
    Danger,
}

fn card_fill(theme: &Theme) -> Color32 {
    if theme.kind.is_dark() {
        Color32::from_rgb(30, 33, 43)
    } else {
        Color32::from_rgb(249, 250, 252)
    }
}

fn item_fill(theme: &Theme) -> Color32 {
    if theme.kind.is_dark() {
        Color32::from_rgb(36, 40, 52)
    } else {
        Color32::WHITE
    }
}

fn soft_border(theme: &Theme) -> Color32 {
    if theme.kind.is_dark() {
        Color32::from_rgb(52, 58, 74)
    } else {
        Color32::from_rgb(228, 232, 240)
    }
}

fn tint(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

fn cloud_button(ui: &mut Ui, theme: &Theme, text: &str, kind: CloudButtonKind) -> egui::Response {
    let (fill, stroke, fg) = match kind {
        CloudButtonKind::Primary => (theme.accent, theme.accent, Color32::WHITE),
        CloudButtonKind::Secondary => {
            let fill = if theme.kind.is_dark() {
                Color32::from_rgb(40, 45, 58)
            } else {
                Color32::WHITE
            };
            (fill, soft_border(theme), theme.text)
        }
        CloudButtonKind::Danger => {
            let red = Color32::from_rgb(209, 73, 73);
            (tint(red, if theme.kind.is_dark() { 24 } else { 12 }), tint(red, 110), red)
        }
    };
    let btn = egui::Button::new(RichText::new(text).size(12.0).color(fg))
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(7)
        .min_size(egui::vec2(0.0, 26.0));
    ui.add(btn)
}

fn setting_desc(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.add(
        egui::Label::new(RichText::new(text).size(11.5).color(theme.dim))
            .wrap()
            .selectable(false),
    );
}

fn section_card<R>(
    ui: &mut Ui,
    theme: &Theme,
    title: &str,
    subtitle: Option<&str>,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    egui::Frame::new()
        .fill(card_fill(theme))
        .stroke(Stroke::new(1.0, soft_border(theme)))
        .corner_radius(12.0)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(14.0).strong().color(theme.text));
            if let Some(sub) = subtitle {
                ui.add_space(2.0);
                setting_desc(ui, theme, sub);
            }
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            add(ui)
        })
        .inner
}

fn toggle_row(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut bool,
    title: &str,
    desc: &str,
) -> bool {
    let changed = ui
        .add(egui::Checkbox::new(
            value,
            RichText::new(title).size(13.0).color(theme.text),
        ))
        .changed();
    if !desc.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(22.0);
            setting_desc(ui, theme, desc);
        });
    }
    ui.add_space(2.0);
    changed
}

fn setting_row(
    ui: &mut Ui,
    theme: &Theme,
    title: &str,
    hint: Option<&str>,
    add: impl FnOnce(&mut Ui),
) {
    let avail = ui.available_width();
    if avail < 360.0 {
        ui.label(RichText::new(title).size(12.5).color(theme.text));
        if let Some(h) = hint {
            setting_desc(ui, theme, h);
        }
        ui.add_space(2.0);
        add(ui);
    } else {
        let left_w = (avail * 0.36).clamp(130.0, 205.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, 26.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.label(RichText::new(title).size(12.5).color(theme.text));
                    if let Some(h) = hint {
                        setting_desc(ui, theme, h);
                    }
                },
            );
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                add(ui);
            });
        });
    }
    ui.add_space(4.0);
}

fn form_field(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    add: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(72.0, 26.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(RichText::new(label).size(12.5).color(theme.dim));
            },
        );
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    });
    ui.add_space(4.0);
}

fn badge(ui: &mut Ui, theme: &Theme, text: &str, accent: bool) {
    let bg = if accent {
        tint(theme.accent, if theme.kind.is_dark() { 42 } else { 26 })
    } else {
        tint(theme.dim, if theme.kind.is_dark() { 34 } else { 26 })
    };
    egui::Frame::new()
        .fill(bg)
        .corner_radius(5.0)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .size(10.5)
                    .strong()
                    .color(if accent { theme.accent } else { theme.dim }),
            );
        });
}

impl CloudSettingsPanel {
    pub fn paths(&self) -> &CloudPaths {
        &self.paths
    }

    pub fn ensure_loaded(&mut self, cfg: &Config) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let (pf, list) = store::load(&self.paths);
        self.providers = list;
        // 主云盘以配置 `cloud_active_provider` 为准（空串 / official 都归一为官方云盘）。
        self.primary =
            if cfg.cloud_active_provider.is_empty() || cfg.cloud_active_provider == "official" {
                String::new()
            } else {
                cfg.cloud_active_provider.clone()
            };
        let _ = pf.active;
        self.official_backup = pf.official_backup && !self.primary.is_empty();
        self.provider_backups = pf
            .providers
            .iter()
            .map(|sp| (sp.config.id.clone(), sp.backup))
            .collect();
        self.form.user_dir = store::suggested_user_dir(&self.paths);
    }

    /// 取走待发送给云盘后台线程的请求（主应用每帧 drain 一次）。
    pub fn take_requests(&mut self) -> Vec<CloudRequest> {
        std::mem::take(&mut self.pending_requests)
    }

    /// 主应用每帧同步官方云盘登录态，供「测试连接与同步」按钮发起探测。
    pub fn set_official_context(
        &mut self,
        base_url: String,
        token: Option<String>,
        device_id: String,
    ) {
        self.official_base_url = base_url;
        self.official_token = token;
        self.official_device_id = device_id;
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.probe_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.probe_rx = None;
                    let name = self.probe_for.clone().unwrap_or_default();
                    let official = self.probe_kind == ProbeKind::Official;
                    match res {
                        Ok(report) => {
                            let failed: Vec<String> = report
                                .steps
                                .iter()
                                .filter(|st| !st.ok)
                                .map(|st| format!("{}：{}", st.name, st.detail))
                                .collect();
                            if report.all_ok() {
                                let rtt = report
                                    .rtt_ms
                                    .map(|ms| format!(" · 往返约 {ms} ms"))
                                    .unwrap_or_default();
                                self.popup = Some(if official {
                                    ActionPopup::success(
                                        "官方云盘测试通过",
                                        format!(
                                            "{name} · 连通与数据同步 {} 项检测全部通过{rtt}",
                                            report.steps.len()
                                        ),
                                    )
                                } else {
                                    ActionPopup::success(
                                        "连接测试通过",
                                        format!(
                                            "{name} · {} 项检测全部通过{rtt}",
                                            report.steps.len()
                                        ),
                                    )
                                });
                            } else {
                                self.popup = Some(ActionPopup::error(
                                    if official {
                                        "官方云盘测试存在失败项"
                                    } else {
                                        "连接测试存在失败项"
                                    },
                                    name,
                                    failed,
                                ));
                            }
                        }
                        Err(e) => {
                            self.popup = Some(ActionPopup::error(
                                if official {
                                    "官方云盘测试失败"
                                } else {
                                    "连接测试失败"
                                },
                                name,
                                vec![e],
                            ));
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(150));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.probe_rx = None;
                    let name = self.probe_for.clone().unwrap_or_default();
                    let official = self.probe_kind == ProbeKind::Official;
                    self.popup = Some(ActionPopup::error(
                        if official {
                            "官方云盘测试失败"
                        } else {
                            "连接测试失败"
                        },
                        name,
                        vec!["连接测试线程异常退出".into()],
                    ));
                }
            }
        }
    }

    fn save_list(&mut self) -> bool {
        let list: Vec<(ProviderConfig, String, bool)> = self
            .providers
            .iter()
            .filter(|(c, _)| !c.is_official())
            .map(|(c, sec)| {
                let backup = c.id != self.primary
                    && self.provider_backups.get(&c.id).copied().unwrap_or(false);
                (c.clone(), sec.clone(), backup)
            })
            .collect();
        let official_backup = !self.primary.is_empty() && self.official_backup;
        match store::save(&self.paths, &self.primary, official_backup, &list) {
            Ok(()) => true,
            Err(e) => {
                self.popup = Some(ActionPopup::error(
                    "保存云盘配置失败",
                    "",
                    vec![e.to_string()],
                ));
                false
            }
        }
    }

    /// 后台线程完成（或失败）「初始化用户目录」后由主应用回调：等着的弹窗换成结果弹窗。
    pub fn on_workspace_init(&mut self, provider_id: &str, ok: bool, message: Option<&str>) {
        let Some((_, name)) = self.init_pending.clone() else {
            return;
        };
        match self.init_pending.as_ref() {
            Some((id, _)) if id == provider_id => {}
            _ => return,
        }
        self.init_pending = None;
        if ok {
            self.popup = Some(ActionPopup::success(
                "用户云目录已初始化",
                format!("{name} · 现在可以上传、下载和同步文档了"),
            ));
        } else {
            self.popup = Some(ActionPopup::error(
                "初始化用户目录失败",
                name,
                vec![message.unwrap_or("未知错误").to_string()],
            ));
        }
    }

    fn start_probe(&mut self, config: ProviderConfig, secret: String, ctx: &egui::Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        let name = config.name.clone();
        self.probe_for = Some(name.clone());
        self.probe_kind = ProbeKind::Provider;
        self.popup = Some(ActionPopup::loading("正在测试连接", name));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = probe_provider(config, secret);
            let _ = tx.send(res);
            ctx.request_repaint();
        });
        self.probe_rx = Some(rx);
    }

    fn start_official_probe(
        &mut self,
        base_url: String,
        token: String,
        device_id: String,
        ctx: &egui::Context,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        let name = "Markd 官方云盘".to_string();
        self.probe_for = Some(name.clone());
        self.probe_kind = ProbeKind::Official;
        self.popup = Some(ActionPopup::loading(
            "正在测试官方云盘",
            format!("{name} · 验证连通性与数据同步"),
        ));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let client = markd_core_cloud::CloudClient::new(
                &base_url,
                std::sync::Arc::new(markd_core_cloud::StaticToken(token)),
                &device_id,
            );
            let res = Ok(markd_core_cloud::probe_official(&client, &device_id));
            let _ = tx.send(res);
            ctx.request_repaint();
        });
        self.probe_rx = Some(rx);
    }

    /// 设置页「云盘」正文。
    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, cfg: &mut Config) -> bool {
        self.ensure_loaded(cfg);
        self.poll(ui.ctx());
        let mut changed = false;
        ui.label(RichText::new("云盘").size(18.0).strong().color(theme.text));
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                RichText::new("把本地文档同步到 Markd 官方云盘或你自己的云盘（云服务器 / NAS / S3 兼容存储）。云端文档打开走本地优先缓存，命中即秒开。")
                    .size(12.0)
                    .color(theme.dim),
            )
            .wrap(),
        );
        ui.add_space(12.0);

        // ── 当前云盘 ──
        let mut official_test_clicked = false;
        section_card(ui, theme, "当前云盘", None, |ui| {
            let mut options: Vec<(String, String)> = vec![(
                OFFICIAL_PROVIDER_ID.to_string(),
                "Markd 官方云盘".to_string(),
            )];
            for (c, _) in &self.providers {
                options.push((c.id.clone(), c.name.clone()));
            }
            let cur = if self.primary.is_empty() {
                OFFICIAL_PROVIDER_ID.to_string()
            } else {
                self.primary.clone()
            };
            let cur_name = options
                .iter()
                .find(|(id, _)| *id == cur)
                .map(|(_, n)| format!("{n} · 主云盘"))
                .unwrap_or_else(|| cur.clone());
            setting_row(ui, theme, "主云盘", None, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let combo_w = ui.available_width().clamp(170.0, 240.0);
                    egui::ComboBox::from_id_salt("cloud_settings_active_provider")
                        .selected_text(cur_name.clone())
                        .width(combo_w)
                        .show_ui(ui, |ui| {
                            for (id, name) in &options {
                                if ui.selectable_label(*id == cur, name).clicked() && *id != cur {
                                    let norm = if id == OFFICIAL_PROVIDER_ID {
                                        String::new()
                                    } else {
                                        id.clone()
                                    };
                                    let old_primary = self.primary.clone();
                                    cfg.cloud_active_provider = norm.clone();
                                    self.primary = norm.clone();
                                    if old_primary.is_empty() && !norm.is_empty() {
                                        // 原主云盘是官方云盘：改为备份目标（仅同步 Markdown，可随时关闭）。
                                        self.official_backup = true;
                                    } else if !old_primary.is_empty()
                                        && old_primary != norm
                                        && self.providers.iter().any(|(c, _)| c.id == old_primary)
                                    {
                                        self.provider_backups.insert(old_primary, true);
                                    }
                                    if !norm.is_empty() {
                                        self.provider_backups.insert(norm.clone(), false);
                                    } else {
                                        self.official_backup = false;
                                    }
                                    self.save_list();
                                    changed = true;
                                }
                            }
                        });
                    if cur == OFFICIAL_PROVIDER_ID
                        && cloud_button(
                            ui,
                            theme,
                            "测试连接与同步",
                            CloudButtonKind::Secondary,
                        )
                        .on_hover_text("测试官方云盘是否能够连通，并验证云端文档能否正常上传、读回与删除（测试完成后自动清理）")
                        .clicked()
                    {
                        official_test_clicked = true;
                    }
                });
            });
            setting_desc(
                ui,
                theme,
                "自定义云盘不占 Markd 配额，只受你自己存储的容量限制。",
            );
            setting_desc(
                ui,
                theme,
                "主云盘负责写入与自动同步；启用的备份云盘在云盘页只读，主云盘的新增 / 修改 / 重命名 / 删除会自动单向镜像到各备份目标。",
            );
        });
        if official_test_clicked {
            let base = if cfg.cloud_official_base_url.trim().is_empty() {
                self.official_base_url
                    .trim()
                    .trim_end_matches('/')
                    .to_string()
            } else {
                cfg.cloud_official_base_url
                    .trim()
                    .trim_end_matches('/')
                    .to_string()
            };
            match self.official_token.clone() {
                Some(token) if !token.is_empty() && !base.is_empty() => {
                    self.start_official_probe(
                        base,
                        token,
                        self.official_device_id.clone(),
                        ui.ctx(),
                    );
                }
                Some(_) if base.is_empty() => {
                    self.popup = Some(ActionPopup::error(
                        "无法测试官方云盘",
                        "未配置服务地址",
                        vec!["请填写官方云盘服务地址，或先登录 Markd 账号".into()],
                    ));
                }
                _ => {
                    self.popup = Some(ActionPopup::error(
                        "无法测试官方云盘",
                        "尚未登录 Markd 账号",
                        vec!["请先登录 Markd 账号，再回来测试官方云盘".into()],
                    ));
                }
            }
        }
        ui.add_space(10.0);

        // ── 同步选项 ──
        section_card(ui, theme, "同步设置", None, |ui| {
            let mut c = cfg.cloud_sync_enabled;
            if toggle_row(
                ui,
                theme,
                &mut c,
                "开启云盘同步",
                "关闭后不做自动上传 / 拉取，仍可手动下载与上传",
            ) {
                cfg.cloud_sync_enabled = c;
                changed = true;
            }
            let mut a = cfg.cloud_auto_sync;
            if toggle_row(
                ui,
                theme,
                &mut a,
                "开启自动同步",
                "云端保存即传，本地文档按设定间隔自动上云",
            ) {
                cfg.cloud_auto_sync = a;
                changed = true;
            }
            setting_row(ui, theme, "本地文档自动同步间隔", None, |ui| {
                let cur = markd_core_media::workspace::clamp_cloud_doc_sync_interval_secs(
                    cfg.cloud_doc_sync_interval_secs,
                );
                let label = match cur {
                    0..=45 => "30 秒",
                    46..=90 => "1 分钟",
                    91..=450 => "5 分钟",
                    _ => "15 分钟",
                };
                egui::ComboBox::from_id_salt("cloud_doc_sync_interval")
                    .selected_text(label)
                    .width(130.0)
                    .show_ui(ui, |ui| {
                        for (secs, txt) in [
                            (30u64, "30 秒"),
                            (60, "1 分钟"),
                            (300, "5 分钟"),
                            (900, "15 分钟"),
                        ] {
                            if ui.selectable_label(cur == secs, txt).clicked() && cur != secs {
                                cfg.cloud_doc_sync_interval_secs = secs;
                                changed = true;
                            }
                        }
                    });
            });
            setting_row(ui, theme, "本地文档默认同步目录", Some("留空 = 根目录"), |ui| {
                let w = ui.available_width().clamp(150.0, 260.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut cfg.cloud_doc_sync_folder)
                        .hint_text("本地文档")
                        .desired_width(w),
                );
                if resp.changed() {
                    cfg.cloud_doc_sync_folder =
                        cfg.cloud_doc_sync_folder.trim().trim_matches('/').to_string();
                    changed = true;
                }
            });
            let mut p = cfg.cloud_prefetch;
            if toggle_row(
                ui,
                theme,
                &mut p,
                "空闲时预取最近文件到本地缓存",
                "最多缓存 2 MB，加快再次打开速度",
            ) {
                cfg.cloud_prefetch = p;
                changed = true;
            }
            setting_row(ui, theme, "缓存上限", None, |ui| {
                let cur = cfg.cloud_cache_limit_mb;
                let label = match cur {
                    0..=100 => "100 MB",
                    101..=500 => "500 MB",
                    501..=2048 => "2 GB",
                    _ => "5 GB",
                };
                egui::ComboBox::from_id_salt("cloud_cache_limit")
                    .selected_text(label)
                    .width(130.0)
                    .show_ui(ui, |ui| {
                        for (mb, txt) in [
                            (100u64, "100 MB"),
                            (500, "500 MB"),
                            (2048, "2 GB"),
                            (5120, "5 GB"),
                        ] {
                            if ui.selectable_label(cur == mb, txt).clicked() && cur != mb {
                                cfg.cloud_cache_limit_mb = mb;
                                changed = true;
                            }
                        }
                    });
            });
            setting_row(ui, theme, "流量策略", None, |ui| {
                egui::ComboBox::from_id_salt("cloud_traffic_policy")
                    .selected_text(match cfg.cloud_traffic_policy.as_str() {
                        "wifi" => "仅 Wi-Fi",
                        "never" => "从不",
                        _ => "始终",
                    })
                    .width(130.0)
                    .show_ui(ui, |ui| {
                        for (k, txt) in [
                            ("always", "始终"),
                            ("wifi", "仅 Wi-Fi"),
                            ("never", "从不"),
                        ] {
                            if ui
                                .selectable_label(cfg.cloud_traffic_policy == k, txt)
                                .clicked()
                                && cfg.cloud_traffic_policy != k
                            {
                                cfg.cloud_traffic_policy = k.to_string();
                                changed = true;
                            }
                        }
                    });
            });
            setting_row(ui, theme, "冲突处理", None, |ui| {
                egui::ComboBox::from_id_salt("cloud_conflict_policy")
                    .selected_text(match cfg.cloud_conflict_policy.as_str() {
                        "cloud" => "云端优先",
                        "local" => "本地优先",
                        _ => "保留冲突副本（推荐）",
                    })
                    .width(180.0)
                    .show_ui(ui, |ui| {
                        for (k, txt) in [
                            ("copy", "保留冲突副本（推荐）"),
                            ("cloud", "云端优先"),
                            ("local", "本地优先"),
                        ] {
                            if ui
                                .selectable_label(cfg.cloud_conflict_policy == k, txt)
                                .clicked()
                                && cfg.cloud_conflict_policy != k
                            {
                                cfg.cloud_conflict_policy = k.to_string();
                                changed = true;
                            }
                        }
                    });
            });
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if cloud_button(ui, theme, "清空缓存", CloudButtonKind::Secondary).clicked() {
                    // 清空所有提供方的工作副本（保留索引与 providers.json）
                    let mut freed = (0u64, 0u64);
                    match markd_core_cloud::index::Index::open(&self.paths.index_db()) {
                        Ok(index) => {
                            let mut pids: Vec<String> = vec!["official".to_string()];
                            for (c, _) in &self.providers {
                                pids.push(c.id.clone());
                            }
                            for pid in pids {
                                if let Ok((files, bytes)) = markd_core_cloud::cache::clear(
                                    &self.paths,
                                    &index,
                                    &pid,
                                    true,
                                ) {
                                    freed.0 += files;
                                    freed.1 += bytes;
                                }
                            }
                            let stats: CacheStats = markd_core_cloud::cache::stats(&self.paths);
                            if let Ok(js) = serde_json::to_string(&stats) {
                                let _ = index.meta_set("cache_stats", &js);
                            }
                            self.cache_msg = Some(format!(
                                "已清空缓存：删除 {} 个工作副本，释放 {}",
                                freed.0,
                                human_bytes(freed.1)
                            ));
                        }
                        Err(e) => self.cache_msg = Some(format!("清空缓存失败：{e}")),
                    }
                }
                if let Some(m) = &self.cache_msg {
                    ui.label(RichText::new(m).size(11.5).color(theme.dim));
                }
            });
        });
        ui.add_space(10.0);

        // ── 官方云盘 ──
        section_card(
            ui,
            theme,
            "Markd 官方云盘",
            Some("官方云盘需要登录 Markd 账号；登录后在首页「云文件 → Markd 云盘」使用。"),
            |ui| {
                setting_row(ui, theme, "服务地址", Some("留空 = 官方地址；自建 / 测试后端可填 http://127.0.0.1:8080"), |ui| {
                    let mut s = cfg.cloud_official_base_url.clone();
                    let w = ui.available_width().clamp(160.0, 360.0);
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut s)
                                .hint_text("https://…")
                                .desired_width(w),
                        )
                        .changed()
                    {
                        cfg.cloud_official_base_url = s;
                        changed = true;
                    }
                });
                let off_is_primary = self.primary.is_empty();
                let mut ob = self.official_backup && !off_is_primary;
                let resp = ui.add_enabled(
                    !off_is_primary,
                    egui::Checkbox::new(
                        &mut ob,
                        RichText::new("作为备份目标（仅同步 Markdown 文件）")
                            .size(12.5)
                            .color(if off_is_primary { theme.dim } else { theme.text }),
                    ),
                );
                if resp
                    .on_hover_text("官方云盘仅保存 .md / .markdown；非 Markdown 文件不会备份到官方云盘。主云盘为官方云盘时不可同时作为备份。")
                    .changed()
                {
                    self.official_backup = ob;
                    self.save_list();
                    changed = true;
                }
                if off_is_primary {
                    setting_desc(ui, theme, "当前主云盘就是官方云盘，无需再作为备份目标。");
                }
            },
        );
        ui.add_space(10.0);

        // ── 云盘提供方管理 ──
        section_card(
            ui,
            theme,
            "自定义云盘",
            Some(&format!("配置文件：{}（凭证用本机密钥加密保存，退出登录不会清除）", store::providers_path_display(&self.paths))),
            |ui| {
                if self.providers.is_empty() {
                    egui::Frame::new()
                        .fill(item_fill(theme))
                        .stroke(Stroke::new(1.0, soft_border(theme)))
                        .corner_radius(9.0)
                        .inner_margin(egui::Margin::symmetric(12, 14))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                setting_desc(ui, theme, "还没有添加自定义云盘。在下方选择类型并填写连接信息即可。");
                            });
                        });
                    ui.add_space(6.0);
                }
                let mut remove_id: Option<String> = None;
                let mut edit_target: Option<(ProviderConfig, String)> = None;
                let mut init_id: Option<(String, String)> = None;
                let mut probe_target: Option<(ProviderConfig, String)> = None;
                let mut set_active: Option<String> = None;
                let mut backup_toggle: Option<(String, bool)> = None;
                for (cfg_item, secret) in &self.providers {
                    let is_primary = cfg_item.id == self.primary;
                    let backup_on = !is_primary
                        && self.provider_backups.get(&cfg_item.id).copied().unwrap_or(false);
                    egui::Frame::new()
                        .fill(item_fill(theme))
                        .stroke(Stroke::new(1.0, soft_border(theme)))
                        .corner_radius(10.0)
                        .inner_margin(egui::Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.label(RichText::new(&cfg_item.name).size(13.5).strong().color(theme.text));
                                if is_primary {
                                    badge(ui, theme, "主云盘", true);
                                } else if backup_on {
                                    badge(ui, theme, "备份", true);
                                }
                                badge(ui, theme, cfg_item.kind_tag(), false);
                            });
                            ui.add_space(3.0);
                            let (prefix, user_dir) = cfg_item.prefix_parts();
                            setting_desc(
                                ui,
                                theme,
                                &format!("云目录：{prefix}/users/{user_dir}"),
                            );
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.spacing_mut().item_spacing.y = 4.0;
                                if cloud_button(ui, theme, "测试连接", CloudButtonKind::Secondary).clicked() {
                                    probe_target = Some((cfg_item.clone(), secret.clone()));
                                }
                                if cloud_button(ui, theme, "初始化用户目录", CloudButtonKind::Secondary).clicked() {
                                    let (_p, user_dir) = cfg_item.prefix_parts();
                                    init_id = Some((cfg_item.id.clone(), user_dir));
                                }
                                if is_primary {
                                    badge(ui, theme, "当前主云盘", false);
                                } else if cloud_button(ui, theme, "设为主云盘", CloudButtonKind::Secondary).clicked() {
                                    set_active = Some(cfg_item.id.clone());
                                }
                                let mut b = backup_on;
                                if ui
                                    .add_enabled(
                                        !is_primary,
                                        egui::Checkbox::new(
                                            &mut b,
                                            RichText::new("参与多服务器备份")
                                                .size(12.0)
                                                .color(if is_primary { theme.dim } else { theme.text }),
                                        ),
                                    )
                                    .on_hover_text("开启后，主云盘的新增 / 修改 / 重命名 / 删除会自动镜像到这台云盘；备份云盘在云盘页只读")
                                    .changed()
                                {
                                    backup_toggle = Some((cfg_item.id.clone(), b));
                                }
                                if cloud_button(ui, theme, "编辑", CloudButtonKind::Secondary).clicked() {
                                    edit_target = Some((cfg_item.clone(), secret.clone()));
                                }
                                if cloud_button(ui, theme, "删除配置", CloudButtonKind::Danger).clicked() {
                                    remove_id = Some(cfg_item.id.clone());
                                }
                            });
                        });
                    ui.add_space(6.0);
                }
                if let Some((id, on)) = backup_toggle {
                    self.provider_backups.insert(id, on);
                    if self.save_list() {
                        self.popup = Some(ActionPopup::success(
                            if on { "已开启多服务器备份" } else { "已关闭多服务器备份" },
                            if on { "后续主云盘写入会自动镜像到这台云盘" } else { "这台云盘不再接收自动镜像" },
                        ));
                    }
                    changed = true;
                }
                if let Some(id) = remove_id {
                    let removed_name = self
                        .providers
                        .iter()
                        .find(|(c, _)| c.id == id)
                        .map(|(c, _)| c.name.clone())
                        .unwrap_or_default();
                    self.providers.retain(|(c, _)| c.id != id);
                    self.provider_backups.remove(&id);
                    if self.primary == id {
                        self.primary.clear();
                        cfg.cloud_active_provider.clear();
                    }
                    if self.save_list() {
                        self.popup = Some(ActionPopup::success(
                            "已删除本机云盘配置",
                            format!("{removed_name} · 云端文件不受影响"),
                        ));
                    }
                    changed = true;
                }
                if let Some(id) = set_active {
                    let name = self
                        .providers
                        .iter()
                        .find(|(c, _)| c.id == id)
                        .map(|(c, _)| c.name.clone())
                        .unwrap_or_default();
                    let old_primary = self.primary.clone();
                    cfg.cloud_active_provider = id.clone();
                    self.primary = id.clone();
                    if old_primary.is_empty() {
                        self.official_backup = true;
                    } else if old_primary != id
                        && self.providers.iter().any(|(c, _)| c.id == old_primary)
                    {
                        self.provider_backups.insert(old_primary, true);
                    }
                    self.provider_backups.insert(id.clone(), false);
                    if self.save_list() {
                        self.popup = Some(ActionPopup::success("已设为主云盘", name));
                    }
                    changed = true;
                }
                if let Some((id, user_dir)) = init_id {
                    let name = self
                        .providers
                        .iter()
                        .find(|(c, _)| c.id == id)
                        .map(|(c, _)| c.name.clone())
                        .unwrap_or_default();
                    self.popup = Some(ActionPopup::loading("正在初始化用户目录", name.clone()));
                    self.init_pending = Some((id.clone(), name));
                    self.pending_requests.push(CloudRequest::InitWorkspace {
                        provider_id: id,
                        account_id: user_dir,
                        device_name: std::env::consts::OS.to_string(),
                    });
                }
                if let Some((c, s)) = edit_target {
                    self.form = AddForm::from_provider(&c, &s);
                }
                if let Some((c, s)) = probe_target {
                    self.start_probe(c, s, ui.ctx());
                }

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(
                    RichText::new(if self.form.editing.is_empty() { "添加云盘" } else { "编辑云盘" })
                        .size(13.5)
                        .strong()
                        .color(theme.text),
                );
                ui.add_space(6.0);
                form_field(ui, theme, "类型", |ui| {
                    let w = ui.available_width().clamp(180.0, 360.0);
                    egui::ComboBox::from_id_salt("cloud_add_kind")
                        .selected_text(self.form.kind.label())
                        .width(w)
                        .show_ui(ui, |ui| {
                            for k in [
                                FormKind::LocalDir,
                                FormKind::WebDav,
                                FormKind::S3,
                                FormKind::Sftp,
                            ] {
                                if ui.selectable_label(self.form.kind == k, k.label()).clicked() {
                                    self.form.kind = k;
                                }
                            }
                        });
                });
                form_field(ui, theme, "名称", |ui| {
                    let w = ui.available_width().clamp(180.0, 360.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.form.name)
                            .hint_text("家里 NAS")
                            .desired_width(w),
                    );
                });
                match self.form.kind {
                    FormKind::LocalDir => {
                        form_field(ui, theme, "本地目录", |ui| {
                            let avail = ui.available_width().clamp(200.0, 360.0);
                            ui.horizontal(|ui| {
                                let w = (avail - 68.0).max(120.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.form.root)
                                        .hint_text("/Volumes/NAS 或挂载目录路径")
                                        .desired_width(w),
                                );
                                if cloud_button(ui, theme, "选择…", CloudButtonKind::Secondary)
                                    .clicked()
                                {
                                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                        self.form.root = dir.display().to_string();
                                    }
                                }
                            });
                        });
                    }
                    FormKind::WebDav => {
                        form_field(ui, theme, "服务地址", |ui| {
                            let w = ui.available_width().clamp(180.0, 360.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.form.endpoint)
                                    .hint_text("https://nas.example.com/dav")
                                    .desired_width(w),
                            );
                        });
                        form_field(ui, theme, "根路径", |ui| {
                            let w = ui.available_width().clamp(180.0, 360.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.form.root)
                                    .hint_text("可留空")
                                    .desired_width(w),
                            );
                        });
                        form_field(ui, theme, "用户名", |ui| {
                            let w = ui.available_width().clamp(180.0, 360.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.form.username)
                                    .desired_width(w),
                            );
                        });
                        form_field(ui, theme, "密码", |ui| {
                            let w = ui.available_width().clamp(180.0, 360.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.form.secret)
                                    .password(true)
                                    .desired_width(w),
                            );
                        });
                    }
                    FormKind::S3 => {
                        form_field(ui, theme, "服务地址", |ui| {
                            let w = ui.available_width().clamp(180.0, 360.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.form.endpoint)
                                    .hint_text("https://oss-cn-hangzhou.aliyuncs.com 或 http://127.0.0.1:9000")
                                    .desired_width(w),
                            );
                        });
                        form_field(ui, theme, "Bucket", |ui| {
                            let w = ui.available_width().clamp(180.0, 360.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.form.bucket)
                                    .desired_width(w),
                            );
                        });
                        form_field(ui, theme, "Region", |ui| {
                            let w = ui.available_width().clamp(180.0, 360.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.form.region)
                                    .hint_text("us-east-1（MinIO 可填任意值）")
                                    .desired_width(w),
                            );
                        });
                        form_field(ui, theme, "Access Key", |ui| {
                            let w = ui.available_width().clamp(180.0, 360.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.form.access_key)
                                    .desired_width(w),
                            );
                        });
                        form_field(ui, theme, "Secret Key", |ui| {
                            let w = ui.available_width().clamp(180.0, 360.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.form.secret)
                                    .password(true)
                                    .desired_width(w),
                            );
                        });
                        form_field(ui, theme, "寻址方式", |ui| {
                            ui.add(
                                egui::Checkbox::new(
                                    &mut self.form.path_style,
                                    RichText::new("Path-Style（MinIO / 自建服务通常勾选）")
                                        .size(12.0)
                                        .color(theme.text),
                                ),
                            );
                        });
                    }
                    FormKind::Sftp => {
                        form_field(ui, theme, "主机", |ui| {
                            let avail = ui.available_width().clamp(200.0, 360.0);
                            ui.horizontal(|ui| {
                                let host_w = (avail - 108.0).max(110.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.form.endpoint)
                                        .hint_text("192.168.10.100")
                                        .desired_width(host_w),
                                );
                                ui.label(RichText::new("端口").size(12.0).color(theme.dim));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.form.port)
                                        .desired_width(52.0),
                                );
                            });
                        });
                        form_field(ui, theme, "根路径", |ui| {
                            let w = ui.available_width().clamp(180.0, 360.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.form.root)
                                    .hint_text("可留空；如 /data")
                                    .desired_width(w),
                            );
                        });
                        form_field(ui, theme, "用户名", |ui| {
                            let w = ui.available_width().clamp(180.0, 360.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.form.username)
                                    .desired_width(w),
                            );
                        });
                        form_field(ui, theme, "密码", |ui| {
                            let w = ui.available_width().clamp(180.0, 360.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.form.secret)
                                    .password(true)
                                    .hint_text("使用私钥时可留空")
                                    .desired_width(w),
                            );
                        });
                        form_field(ui, theme, "私钥路径", |ui| {
                            let avail = ui.available_width().clamp(200.0, 360.0);
                            ui.horizontal(|ui| {
                                let w = (avail - 68.0).max(120.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.form.private_key_path)
                                        .hint_text("可选：~/.ssh/id_ed25519")
                                        .desired_width(w),
                                );
                                if cloud_button(ui, theme, "选择…", CloudButtonKind::Secondary)
                                    .clicked()
                                {
                                    if let Some(f) = rfd::FileDialog::new().pick_file() {
                                        self.form.private_key_path = f.display().to_string();
                                    }
                                }
                            });
                        });
                    }
                }
                form_field(ui, theme, "根前缀", |ui| {
                    let w = ui.available_width().clamp(180.0, 360.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.form.root_prefix)
                            .hint_text("Markd")
                            .desired_width(w),
                    );
                });
                form_field(ui, theme, "用户目录", |ui| {
                    let w = ui.available_width().clamp(180.0, 360.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.form.user_dir)
                            .hint_text("留空自动生成 u_xxxxxx；多设备请填相同值")
                            .desired_width(w),
                    );
                });
                ui.add_space(8.0);
                let editing = self.form.editing.clone();
                let existing: Vec<ProviderConfig> = self.providers.iter().map(|(c, _)| c.clone()).collect();
                let new_id = if editing.is_empty() {
                    store::new_provider_id(&existing)
                } else {
                    editing.clone()
                };
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.spacing_mut().item_spacing.y = 6.0;
                    if cloud_button(
                        ui,
                        theme,
                        if editing.is_empty() { "保存并添加" } else { "保存修改" },
                        CloudButtonKind::Primary,
                    )
                    .clicked()
                    {
                        match self.form.build(new_id.clone(), &self.paths) {
                            Ok(c) => {
                                let secret = self.form.secret.clone();
                                if let Some(slot) = self
                                    .providers
                                    .iter_mut()
                                    .find(|(p, _)| p.id == new_id)
                                {
                                    *slot = (c.clone(), secret.clone());
                                } else {
                                    self.providers.push((c.clone(), secret.clone()));
                                }
                                if self.save_list() {
                                    self.popup = Some(ActionPopup::success(
                                        format!("已保存云盘「{}」", c.name),
                                        "可在上方点「初始化用户目录」",
                                    ));
                                }
                                let keep_ud = self.form.user_dir.clone();
                                self.form = AddForm {
                                    user_dir: keep_ud,
                                    ..Default::default()
                                };
                                changed = true;
                            }
                            Err(e) => {
                                self.popup = Some(ActionPopup::error(
                                    "保存云盘配置失败",
                                    "请检查填写内容",
                                    vec![e],
                                ));
                            }
                        }
                    }
                    if cloud_button(ui, theme, "测试连接", CloudButtonKind::Secondary).clicked() {
                        match self.form.build(new_id.clone(), &self.paths) {
                            Ok(c) => self.start_probe(c, self.form.secret.clone(), ui.ctx()),
                            Err(e) => {
                                self.popup = Some(ActionPopup::error(
                                    "连接测试无法开始",
                                    "请检查填写内容",
                                    vec![e],
                                ));
                            }
                        }
                    }
                    if !editing.is_empty()
                        && cloud_button(ui, theme, "取消编辑", CloudButtonKind::Secondary).clicked()
                    {
                        self.form = AddForm {
                            user_dir: store::suggested_user_dir(&self.paths),
                            ..Default::default()
                        };
                    }
                });
            },
        );
        // 操作结果轻弹窗：浮在设置窗口最上层，成功 / 失败一目了然，无需往下找文字
        self.popup_ui(ui.ctx(), theme);
        changed
    }

    /// 轻弹窗绘制：视口顶部居中的卡片，绿勾 / 红色叉 / 加载圈，停留数秒后淡出，
    /// 也可点右上角 × 立即关闭。
    fn popup_ui(&mut self, ctx: &egui::Context, theme: &Theme) {
        let Some(mut p) = self.popup.clone() else {
            return;
        };
        let now = ctx.input(|i| i.time);
        let born = *p.born.get_or_insert(now);
        let elapsed = (now - born).max(0.0) as f32;
        const FADE: f32 = 0.35;
        let loaded = p.kind != PopupKind::Loading;
        if loaded && elapsed > p.hold + FADE {
            self.popup = None;
            return;
        }
        // 加载圈与淡出动画都需要逐帧推进
        ctx.request_repaint_after(Duration::from_millis(16));
        let alpha = if loaded {
            ((p.hold + FADE - elapsed) / FADE).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let fade = |c: Color32| {
            Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), ((c.a() as f32) * alpha) as u8)
        };
        let dark = theme.kind.is_dark();
        let card_bg = if dark {
            Color32::from_rgb(32, 36, 46)
        } else {
            Color32::WHITE
        };
        let border = if dark {
            Color32::from_rgb(62, 68, 84)
        } else {
            Color32::from_rgb(226, 230, 238)
        };
        let title_col = if dark {
            Color32::from_rgb(236, 239, 246)
        } else {
            Color32::from_rgb(28, 32, 42)
        };
        let sub_col = if dark {
            Color32::from_rgb(160, 168, 186)
        } else {
            Color32::from_rgb(110, 118, 134)
        };
        let (icon_bg, icon_fg, icon) = match p.kind {
            PopupKind::Success => (Color32::from_rgb(0x52, 0xC4, 0x1A), Color32::WHITE, "✓"),
            PopupKind::Error => (Color32::from_rgb(0xE0, 0x4B, 0x4B), Color32::WHITE, "!"),
            PopupKind::Loading => (theme.accent, Color32::WHITE, ""),
        };
        let screen = ctx.viewport_rect();
        let pos = egui::pos2(screen.center().x, screen.top() + 54.0);
        let mut close = false;
        #[allow(deprecated)]
        egui::Area::new(egui::Id::new("cloud_settings_action_popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .pivot(Align2::CENTER_TOP)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(fade(card_bg))
                    .stroke(Stroke::new(1.0, fade(border)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(16, 12))
                    .shadow(egui::Shadow {
                        offset: [0, 4],
                        blur: 16,
                        spread: 0,
                        color: fade(Color32::from_rgba_unmultiplied(
                            0,
                            0,
                            0,
                            if dark { 110 } else { 46 },
                        )),
                    })
                    .show(ui, |ui| {
                        ui.set_min_width(280.0);
                        ui.set_max_width(430.0);
                        let row = ui.horizontal(|ui| {
                            // 左侧状态图标：成功绿底白勾 / 失败红底白叹号 / 加载态转圈
                            let (ir, _) = ui
                                .allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
                            let center = ir.center();
                            match p.kind {
                                PopupKind::Loading => {
                                    let r = 9.0;
                                    let t = (now as f32 * 4.0) % std::f32::consts::TAU;
                                    let pts: Vec<egui::Pos2> = (0..24)
                                        .map(|i| {
                                            let a =
                                                t + i as f32 / 24.0 * std::f32::consts::TAU * 0.78;
                                            egui::pos2(
                                                center.x + a.cos() * r,
                                                center.y + a.sin() * r,
                                            )
                                        })
                                        .collect();
                                    ui.painter().add(egui::Shape::line(
                                        pts,
                                        Stroke::new(2.2, fade(theme.accent)),
                                    ));
                                }
                                _ => {
                                    ui.painter().circle_filled(center, 10.0, fade(icon_bg));
                                    ui.painter().text(
                                        center,
                                        Align2::CENTER_CENTER,
                                        icon,
                                        FontId::proportional(13.0),
                                        fade(icon_fg),
                                    );
                                }
                            }
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                // 右侧留出关闭按钮的宽度，避免长文案顶到 ×
                                ui.set_max_width((ui.available_width() - 22.0).max(120.0));
                                ui.label(
                                    RichText::new(&p.title)
                                        .size(14.0)
                                        .strong()
                                        .color(fade(title_col)),
                                );
                                if !p.subtitle.is_empty() {
                                    ui.label(
                                        RichText::new(&p.subtitle).size(12.0).color(fade(sub_col)),
                                    );
                                }
                                for d in &p.details {
                                    ui.label(
                                        RichText::new(format!("· {d}"))
                                            .size(12.0)
                                            .color(fade(Color32::from_rgb(0xC4, 0x45, 0x45))),
                                    );
                                }
                            });
                        });
                        let row = row.response.rect;
                        // 关闭按钮固定在卡片右上角，不随文案宽度漂移
                        if loaded {
                            let hit = egui::Rect::from_min_size(
                                egui::pos2(row.right() - 20.0, row.top()),
                                egui::vec2(20.0, 20.0),
                            );
                            let resp = ui.interact(
                                hit,
                                egui::Id::new("cloud_settings_popup_close"),
                                egui::Sense::click(),
                            );
                            let col = if resp.hovered() {
                                fade(title_col)
                            } else {
                                fade(sub_col)
                            };
                            ui.painter().text(
                                hit.center(),
                                Align2::CENTER_CENTER,
                                "×",
                                FontId::proportional(16.0),
                                col,
                            );
                            if resp.clicked() {
                                close = true;
                            }
                        }
                    });
            });
        if close {
            self.popup = None;
        } else {
            p.born = Some(born);
            self.popup = Some(p);
        }
    }
}

fn human_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.1} KB", b / KB)
    } else if b < KB * KB * KB {
        format!("{:.1} MB", b / KB / KB)
    } else {
        format!("{:.2} GB", b / KB / KB / KB)
    }
}

/// 让主应用把 `SharedHandle` 的发送端交给设置面板以外的模块（保留导出避免未使用告警）。
pub fn _assert_shared(_: Option<SharedHandle>) {}
