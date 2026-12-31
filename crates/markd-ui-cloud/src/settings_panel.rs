//! 设置页「云盘」分组（设计文档 7.4）：同步选项 + 自定义云盘提供方管理。

use std::sync::mpsc::Receiver;
use std::time::Duration;

use egui::{RichText, Ui};
use markd_core_cloud::model::{OFFICIAL_PROVIDER_ID, ProviderConfig, ProviderKind};
use markd_core_cloud::paths::CloudPaths;
use markd_core_cloud::worker::CloudRequest;
use markd_core_cloud::{CacheStats, ProbeReport};
use markd_core_media::workspace::Config;
use markd_core_theme::theme::Theme;

use crate::state::{probe_provider, SharedHandle};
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
    fn tag(self) -> &'static str {
        match self {
            FormKind::LocalDir => "local_dir",
            FormKind::WebDav => "webdav",
            FormKind::S3 => "s3",
            FormKind::Sftp => "sftp",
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
            ProviderKind::LocalDir { root, root_prefix, user_dir } => {
                f.kind = FormKind::LocalDir;
                f.root = root.clone();
                f.root_prefix = root_prefix.clone();
                f.user_dir = user_dir.clone();
            }
            ProviderKind::WebDav { endpoint, root, root_prefix, user_dir, username } => {
                f.kind = FormKind::WebDav;
                f.endpoint = endpoint.clone();
                f.root = root.clone();
                f.root_prefix = root_prefix.clone();
                f.user_dir = user_dir.clone();
                f.username = username.clone();
            }
            ProviderKind::S3 { endpoint, bucket, region, path_style, access_key_id, root_prefix, user_dir } => {
                f.kind = FormKind::S3;
                f.endpoint = endpoint.clone();
                f.bucket = bucket.clone();
                f.region = region.clone();
                f.path_style = *path_style;
                f.access_key = access_key_id.clone();
                f.root_prefix = root_prefix.clone();
                f.user_dir = user_dir.clone();
            }
            ProviderKind::Sftp { endpoint, port, root, root_prefix, user_dir, username, private_key_path } => {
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
                ProviderKind::LocalDir { root: self.root.trim().to_string(), root_prefix: prefix, user_dir }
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
                let port: u16 = self.port.trim().parse().map_err(|_| "端口必须是数字（默认 22）".to_string())?;
                let pk = self.private_key_path.trim();
                ProviderKind::Sftp {
                    endpoint: self.endpoint.trim().to_string(),
                    port,
                    root: self.root.trim().trim_matches('/').to_string(),
                    root_prefix: prefix,
                    user_dir,
                    username: self.username.trim().to_string(),
                    private_key_path: if pk.is_empty() { None } else { Some(pk.to_string()) },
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
    active: String,
    pub form: AddForm,
    probe_rx: Option<Receiver<Result<ProbeReport, String>>>,
    probe_pending: bool,
    probe_for: Option<String>,
    probe_report: Option<ProbeReport>,
    probe_error: Option<String>,
    /// 需要主应用转交给云盘后台线程的请求（初始化用户目录）。
    pending_requests: Vec<CloudRequest>,
    pub notice: Option<String>,
    pub cache_msg: Option<String>,
}

impl Default for CloudSettingsPanel {
    fn default() -> Self {
        Self {
            paths: CloudPaths::default_paths(),
            loaded: false,
            providers: Vec::new(),
            active: String::new(),
            form: AddForm::default(),
            probe_rx: None,
            probe_pending: false,
            probe_for: None,
            probe_report: None,
            probe_error: None,
            pending_requests: Vec::new(),
            notice: None,
            cache_msg: None,
        }
    }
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
        self.active = if !cfg.cloud_active_provider.is_empty() {
            cfg.cloud_active_provider.clone()
        } else {
            pf.active
        };
        self.form.user_dir = store::suggested_user_dir(&self.paths);
    }

    /// 取走待发送给云盘后台线程的请求（主应用每帧 drain 一次）。
    pub fn take_requests(&mut self) -> Vec<CloudRequest> {
        std::mem::take(&mut self.pending_requests)
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.probe_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.probe_rx = None;
                    self.probe_pending = false;
                    match res {
                        Ok(report) => {
                            self.probe_report = Some(report);
                            self.probe_error = None;
                        }
                        Err(e) => {
                            self.probe_error = Some(e);
                            self.probe_report = None;
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(150));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.probe_rx = None;
                    self.probe_pending = false;
                    self.probe_error = Some("连接测试线程异常退出".into());
                }
            }
        }
    }

    fn save_list(&mut self) {
        let list: Vec<(ProviderConfig, String)> = self
            .providers
            .iter()
            .filter(|(c, _)| !c.is_official())
            .cloned()
            .collect();
        if let Err(e) = store::save(&self.paths, &self.active, &list) {
            self.notice = Some(format!("保存云盘配置失败：{e}"));
        }
    }

    fn start_probe(&mut self, config: ProviderConfig, secret: String, ctx: &egui::Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.probe_pending = true;
        self.probe_report = None;
        self.probe_error = None;
        self.probe_for = Some(config.name.clone());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = probe_provider(config, secret);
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
        ui.label(RichText::new("云盘").size(17.0).strong().color(theme.text));
        ui.add_space(4.0);
        ui.label(
            RichText::new("把本地文档同步到 Markd 官方云盘或你自己的云盘（云服务器 / NAS / S3 兼容存储）。云端文档打开走本地优先缓存，命中即秒开。")
                .small()
                .color(theme.dim),
        );
        ui.add_space(10.0);
        let card = if theme.kind.is_dark() {
            egui::Color32::from_rgb(30, 33, 43)
        } else {
            egui::Color32::from_rgb(248, 249, 252)
        };

        // ── 当前云盘 ──
        egui::Frame::new().fill(card).corner_radius(8.0).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("当前云盘").strong().color(theme.text));
            ui.add_space(4.0);
            let mut options: Vec<(String, String)> = vec![(OFFICIAL_PROVIDER_ID.to_string(), "Markd 官方云盘".to_string())];
            for (c, _) in &self.providers {
                options.push((c.id.clone(), c.name.clone()));
            }
            let cur = if cfg.cloud_active_provider.is_empty() {
                OFFICIAL_PROVIDER_ID.to_string()
            } else {
                cfg.cloud_active_provider.clone()
            };
            let cur_name = options.iter().find(|(id, _)| *id == cur).map(|(_, n)| n.clone()).unwrap_or_else(|| cur.clone());
            ui.horizontal(|ui| {
                ui.label("激活：");
                egui::ComboBox::from_id_salt("cloud_settings_active_provider")
                    .selected_text(cur_name)
                    .width(220.0)
                    .show_ui(ui, |ui| {
                        for (id, name) in &options {
                            if ui.selectable_label(*id == cur, name).clicked() && *id != cur {
                                cfg.cloud_active_provider = if id == OFFICIAL_PROVIDER_ID { String::new() } else { id.clone() };
                                self.active = cfg.cloud_active_provider.clone();
                                self.save_list();
                                changed = true;
                            }
                        }
                    });
                ui.label(RichText::new("自定义云盘不占 Markd 配额，只受你自己存储的容量限制").small().color(theme.dim));
            });
        });
        ui.add_space(10.0);

        // ── 同步选项 ──
        egui::Frame::new().fill(card).corner_radius(8.0).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("同步").strong().color(theme.text));
            ui.add_space(4.0);
            let mut c = cfg.cloud_sync_enabled;
            if ui.checkbox(&mut c, "云盘同步总开关（关闭时不做自动上传 / 拉取，仍可手动下载）").changed() {
                cfg.cloud_sync_enabled = c;
                changed = true;
            }
            let mut a = cfg.cloud_auto_sync;
            if ui.checkbox(&mut a, "自动同步（保存后自动上传；关闭后仅手动「同步到云盘」）").changed() {
                cfg.cloud_auto_sync = a;
                changed = true;
            }
            let mut p = cfg.cloud_prefetch;
            if ui.checkbox(&mut p, "空闲时预取最近文件到本地缓存（≤ 2 MB）").changed() {
                cfg.cloud_prefetch = p;
                changed = true;
            }
            ui.horizontal(|ui| {
                ui.label("缓存上限：");
                let cur = cfg.cloud_cache_limit_mb;
                let label = match cur {
                    0..=100 => "100 MB",
                    101..=500 => "500 MB",
                    501..=2048 => "2 GB",
                    _ => "5 GB",
                };
                egui::ComboBox::from_id_salt("cloud_cache_limit")
                    .selected_text(label)
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for (mb, txt) in [(100u64, "100 MB"), (500, "500 MB"), (2048, "2 GB"), (5120, "5 GB")] {
                            if ui.selectable_label(cur == mb, txt).clicked() && cur != mb {
                                cfg.cloud_cache_limit_mb = mb;
                                changed = true;
                            }
                        }
                    });
                ui.add_space(14.0);
                ui.label("流量策略：");
                egui::ComboBox::from_id_salt("cloud_traffic_policy")
                    .selected_text(match cfg.cloud_traffic_policy.as_str() {
                        "wifi" => "仅 Wi-Fi",
                        "never" => "从不",
                        _ => "始终",
                    })
                    .width(100.0)
                    .show_ui(ui, |ui| {
                        for (k, txt) in [("always", "始终"), ("wifi", "仅 Wi-Fi"), ("never", "从不")] {
                            if ui.selectable_label(cfg.cloud_traffic_policy == k, txt).clicked() && cfg.cloud_traffic_policy != k {
                                cfg.cloud_traffic_policy = k.to_string();
                                changed = true;
                            }
                        }
                    });
                ui.add_space(14.0);
                ui.label("冲突处理：");
                egui::ComboBox::from_id_salt("cloud_conflict_policy")
                    .selected_text(match cfg.cloud_conflict_policy.as_str() {
                        "cloud" => "云端优先",
                        "local" => "本地优先",
                        _ => "保留冲突副本（推荐）",
                    })
                    .width(160.0)
                    .show_ui(ui, |ui| {
                        for (k, txt) in [("copy", "保留冲突副本（推荐）"), ("cloud", "云端优先"), ("local", "本地优先")] {
                            if ui.selectable_label(cfg.cloud_conflict_policy == k, txt).clicked() && cfg.cloud_conflict_policy != k {
                                cfg.cloud_conflict_policy = k.to_string();
                                changed = true;
                            }
                        }
                    });
            });
            ui.horizontal(|ui| {
                if ui.button("清空缓存").clicked() {
                    // 清空所有提供方的工作副本（保留索引与 providers.json）
                    let mut freed = (0u64, 0u64);
                    match markd_core_cloud::index::Index::open(&self.paths.index_db()) {
                        Ok(index) => {
                            let mut pids: Vec<String> = vec!["official".to_string()];
                            for (c, _) in &self.providers {
                                pids.push(c.id.clone());
                            }
                            for pid in pids {
                                if let Ok((files, bytes)) =
                                    markd_core_cloud::cache::clear(&self.paths, &index, &pid, true)
                                {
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
                    ui.label(RichText::new(m).small().color(theme.dim));
                }
            });
        });
        ui.add_space(10.0);

        // ── 官方云盘 ──
        egui::Frame::new().fill(card).corner_radius(8.0).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("官方云盘").strong().color(theme.text));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("服务地址：");
                let mut s = cfg.cloud_official_base_url.clone();
                if ui
                    .add(egui::TextEdit::singleline(&mut s).hint_text("留空 = 官方地址（自建 / 测试后端可填 http://127.0.0.1:8080）").desired_width(360.0))
                    .changed()
                {
                    cfg.cloud_official_base_url = s;
                    changed = true;
                }
            });
            ui.label(RichText::new("官方云盘需要登录 Markd 账号；登录后在首页「云文件 → Markd 云盘」使用。").small().color(theme.dim));
        });
        ui.add_space(10.0);

        // ── 云盘提供方管理 ──
        egui::Frame::new().fill(card).corner_radius(8.0).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("云盘提供方（自定义云盘）").strong().color(theme.text));
            ui.label(
                RichText::new(format!("配置文件：{}（凭证用本机密钥加密保存，退出登录不会清除）", store::providers_path_display(&self.paths)))
                    .small()
                    .color(theme.dim),
            );
            ui.add_space(6.0);
            if self.providers.is_empty() {
                ui.label(RichText::new("还没有添加自定义云盘。在下面选择类型并填写连接信息即可。").small().color(theme.dim));
            }
            let mut remove_id: Option<String> = None;
            let mut edit_target: Option<(ProviderConfig, String)> = None;
            let mut init_id: Option<(String, String)> = None;
            let mut probe_target: Option<(ProviderConfig, String)> = None;
            let mut set_active: Option<String> = None;
            for (cfg_item, secret) in &self.providers {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&cfg_item.name).strong().color(theme.text));
                    ui.label(RichText::new(format!("· {}", cfg_item.kind_tag())).small().color(theme.dim));
                    let (prefix, user_dir) = cfg_item.prefix_parts();
                    ui.label(RichText::new(format!("· 云目录 {prefix}/users/{user_dir}")).small().color(theme.dim));
                });
                ui.horizontal(|ui| {
                    if ui.small_button("测试连接").clicked() {
                        probe_target = Some((cfg_item.clone(), secret.clone()));
                    }
                    if ui.small_button("初始化用户目录").clicked() {
                        let (_p, user_dir) = cfg_item.prefix_parts();
                        init_id = Some((cfg_item.id.clone(), user_dir));
                    }
                    if ui.small_button("设为当前").clicked() {
                        set_active = Some(cfg_item.id.clone());
                    }
                    if ui.small_button("编辑").clicked() {
                        edit_target = Some((cfg_item.clone(), secret.clone()));
                    }
                    if ui.small_button("删除配置").clicked() {
                        remove_id = Some(cfg_item.id.clone());
                    }
                });
                ui.add_space(4.0);
                ui.separator();
            }
            if let Some(id) = remove_id {
                self.providers.retain(|(c, _)| c.id != id);
                self.save_list();
                self.notice = Some("已删除本机配置（云端文件不受影响）".into());
                changed = true;
            }
            if let Some(id) = set_active {
                cfg.cloud_active_provider = id.clone();
                self.active = id;
                self.save_list();
                changed = true;
            }
            if let Some((id, user_dir)) = init_id {
                self.pending_requests.push(CloudRequest::InitWorkspace {
                    provider_id: id,
                    account_id: user_dir,
                    device_name: std::env::consts::OS.to_string(),
                });
                self.notice = Some("已发起「初始化用户云目录」请求".into());
            }
            if let Some((c, s)) = edit_target {
                self.form = AddForm::from_provider(&c, &s);
            }
            if let Some((c, s)) = probe_target {
                self.start_probe(c, s, ui.ctx());
            }

            ui.add_space(8.0);
            ui.label(RichText::new(if self.form.editing.is_empty() { "添加云盘" } else { "编辑云盘" }).strong().color(theme.text));
            ui.add_space(4.0);
            egui::ComboBox::from_id_salt("cloud_add_kind")
                .selected_text(self.form.kind.label())
                .width(360.0)
                .show_ui(ui, |ui| {
                    for k in [FormKind::LocalDir, FormKind::WebDav, FormKind::S3, FormKind::Sftp] {
                        if ui.selectable_label(self.form.kind == k, k.label()).clicked() {
                            self.form.kind = k;
                        }
                    }
                });
            ui.add_space(4.0);
            egui::Grid::new("cloud_add_form_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label("名称");
                ui.add(egui::TextEdit::singleline(&mut self.form.name).hint_text("家里 NAS").desired_width(320.0));
                ui.end_row();
                match self.form.kind {
                    FormKind::LocalDir => {
                        ui.label("本地目录");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.form.root).hint_text("/Volumes/NAS 或挂载目录路径").desired_width(260.0));
                            if ui.small_button("选择…").clicked() {
                                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                    self.form.root = dir.display().to_string();
                                }
                            }
                        });
                        ui.end_row();
                    }
                    FormKind::WebDav => {
                        ui.label("服务地址");
                        ui.add(egui::TextEdit::singleline(&mut self.form.endpoint).hint_text("https://nas.example.com/dav").desired_width(320.0));
                        ui.end_row();
                        ui.label("根路径");
                        ui.add(egui::TextEdit::singleline(&mut self.form.root).hint_text("可留空").desired_width(320.0));
                        ui.end_row();
                        ui.label("用户名");
                        ui.add(egui::TextEdit::singleline(&mut self.form.username).desired_width(320.0));
                        ui.end_row();
                        ui.label("密码");
                        ui.add(egui::TextEdit::singleline(&mut self.form.secret).password(true).desired_width(320.0));
                        ui.end_row();
                    }
                    FormKind::S3 => {
                        ui.label("服务地址");
                        ui.add(egui::TextEdit::singleline(&mut self.form.endpoint).hint_text("https://oss-cn-hangzhou.aliyuncs.com 或 http://127.0.0.1:9000").desired_width(320.0));
                        ui.end_row();
                        ui.label("Bucket");
                        ui.add(egui::TextEdit::singleline(&mut self.form.bucket).desired_width(320.0));
                        ui.end_row();
                        ui.label("Region");
                        ui.add(egui::TextEdit::singleline(&mut self.form.region).hint_text("us-east-1（MinIO 可填任意值）").desired_width(320.0));
                        ui.end_row();
                        ui.label("Access Key");
                        ui.add(egui::TextEdit::singleline(&mut self.form.access_key).desired_width(320.0));
                        ui.end_row();
                        ui.label("Secret Key");
                        ui.add(egui::TextEdit::singleline(&mut self.form.secret).password(true).desired_width(320.0));
                        ui.end_row();
                        ui.label("寻址方式");
                        ui.checkbox(&mut self.form.path_style, "Path-Style（MinIO / 自建服务通常勾选）");
                        ui.end_row();
                    }
                    FormKind::Sftp => {
                        ui.label("主机");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.form.endpoint).hint_text("192.168.10.100").desired_width(220.0));
                            ui.label("端口");
                            ui.add(egui::TextEdit::singleline(&mut self.form.port).desired_width(60.0));
                        });
                        ui.end_row();
                        ui.label("根路径");
                        ui.add(egui::TextEdit::singleline(&mut self.form.root).hint_text("可留空；如 /data").desired_width(320.0));
                        ui.end_row();
                        ui.label("用户名");
                        ui.add(egui::TextEdit::singleline(&mut self.form.username).desired_width(320.0));
                        ui.end_row();
                        ui.label("密码");
                        ui.add(egui::TextEdit::singleline(&mut self.form.secret).password(true).hint_text("使用私钥时可留空").desired_width(320.0));
                        ui.end_row();
                        ui.label("私钥路径");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.form.private_key_path).hint_text("可选：~/.ssh/id_ed25519").desired_width(260.0));
                            if ui.small_button("选择…").clicked() {
                                if let Some(f) = rfd::FileDialog::new().pick_file() {
                                    self.form.private_key_path = f.display().to_string();
                                }
                            }
                        });
                        ui.end_row();
                    }
                }
                ui.label("根前缀");
                ui.add(egui::TextEdit::singleline(&mut self.form.root_prefix).hint_text("Markd").desired_width(320.0));
                ui.end_row();
                ui.label("用户目录");
                ui.add(egui::TextEdit::singleline(&mut self.form.user_dir).hint_text("留空自动生成 u_xxxxxx；同一用户多设备请填相同值").desired_width(320.0));
                ui.end_row();
            });
            ui.add_space(6.0);
            let editing = self.form.editing.clone();
            let existing: Vec<ProviderConfig> = self.providers.iter().map(|(c, _)| c.clone()).collect();
            let new_id = if editing.is_empty() {
                store::new_provider_id(&existing)
            } else {
                editing.clone()
            };
            ui.horizontal(|ui| {
                if ui.button("测试连接").clicked() {
                    match self.form.build(new_id.clone(), &self.paths) {
                        Ok(c) => self.start_probe(c, self.form.secret.clone(), ui.ctx()),
                        Err(e) => {
                            self.probe_error = Some(e);
                            self.probe_report = None;
                        }
                    }
                }
                if ui.button("保存并添加").clicked() {
                    match self.form.build(new_id.clone(), &self.paths) {
                        Ok(c) => {
                            let secret = self.form.secret.clone();
                            if let Some(slot) = self.providers.iter_mut().find(|(p, _)| p.id == new_id) {
                                *slot = (c.clone(), secret.clone());
                            } else {
                                self.providers.push((c.clone(), secret.clone()));
                            }
                            self.save_list();
                            self.notice = Some(format!("已保存云盘「{}」；可在上方点「初始化用户目录」", c.name));
                            let keep_ud = self.form.user_dir.clone();
                            self.form = AddForm {
                                user_dir: keep_ud,
                                ..Default::default()
                            };
                            changed = true;
                        }
                        Err(e) => self.probe_error = Some(e),
                    }
                }
                if !editing.is_empty() && ui.button("取消编辑").clicked() {
                    self.form = AddForm {
                        user_dir: store::suggested_user_dir(&self.paths),
                        ..Default::default()
                    };
                }
            });
            if let Some(n) = &self.notice {
                ui.label(RichText::new(n).small().color(theme.accent));
            }
            self.probe_result_ui(ui, theme);
        });
        changed
    }

    fn probe_result_ui(&self, ui: &mut Ui, theme: &Theme) {
        if self.probe_pending {
            ui.label(RichText::new(format!("正在测试连接 {}…", self.probe_for.clone().unwrap_or_default())).small().color(theme.dim));
        }
        if let Some(e) = &self.probe_error {
            ui.label(RichText::new(format!("✗ {e}")).small().color(egui::Color32::from_rgb(209, 73, 73)));
        }
        if let Some(report) = &self.probe_report {
            ui.add_space(4.0);
            let ok_all = report.all_ok();
            ui.label(
                RichText::new(format!(
                    "连接测试（{}）：{}",
                    self.probe_for.clone().unwrap_or_default(),
                    if ok_all { "全部通过" } else { "存在失败项" }
                ))
                .small()
                .strong()
                .color(if ok_all { egui::Color32::from_rgb(16, 174, 96) } else { egui::Color32::from_rgb(209, 73, 73) }),
            );
            for step in &report.steps {
                ui.label(
                    RichText::new(format!("{} {} — {}", if step.ok { "✓" } else { "✗" }, step.name, step.detail))
                        .small()
                        .color(if step.ok { theme.dim } else { egui::Color32::from_rgb(209, 73, 73) }),
                );
            }
            if let Some(ms) = report.rtt_ms {
                ui.label(RichText::new(format!("往返时延约 {ms} ms")).small().color(theme.dim));
            }
            let caps = &report.caps;
            ui.label(
                RichText::new(format!(
                    "能力：Range 读 {} · 条件写 {} · 服务端移动 {} · 列表 ETag {}",
                    yn(caps.range_read),
                    yn(caps.conditional_write),
                    yn(caps.server_move),
                    yn(caps.listing_etag)
                ))
                .small()
                .color(theme.dim),
            );
        }
    }
}

fn yn(b: bool) -> &'static str {
    if b { "✓" } else { "—" }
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
