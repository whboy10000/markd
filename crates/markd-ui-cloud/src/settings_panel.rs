//! 设置页「云盘」分组（设计文档 7.4）：同步选项 + 自定义云盘提供方管理。

use std::sync::mpsc::Receiver;
use std::time::Duration;

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, pos2, vec2,
};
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum BadgeTone {
    Ok,
    Muted,
    Primary,
    Backup,
    Type,
}

/// 云盘设置页配色：浅色逐项取设计稿 token，深色给同语义的暗色映射。
#[derive(Clone, Copy)]
struct SettingsPal {
    surface: Color32,
    surface2: Color32,
    surface3: Color32,
    ink: Color32,
    ink2: Color32,
    muted: Color32,
    line: Color32,
    line_soft: Color32,
    border_strong: Color32,
    accent: Color32,
    accent_deep: Color32,
    accent_soft: Color32,
    forest: Color32,
    forest_soft: Color32,
    forest_border: Color32,
    amber: Color32,
    amber_soft: Color32,
    danger: Color32,
    danger_soft: Color32,
    danger_border: Color32,
    row_hover: Color32,
}

impl SettingsPal {
    fn from_theme(theme: &Theme) -> Self {
        if theme.kind.is_dark() {
            Self {
                surface: Color32::from_rgb(27, 30, 39),
                surface2: Color32::from_rgb(33, 37, 48),
                surface3: Color32::from_rgb(43, 48, 61),
                ink: Color32::from_rgb(232, 236, 244),
                ink2: Color32::from_rgb(170, 178, 192),
                muted: Color32::from_rgb(127, 136, 152),
                line: Color32::from_rgb(52, 58, 73),
                line_soft: Color32::from_rgb(42, 47, 60),
                border_strong: Color32::from_rgb(70, 78, 96),
                accent: Color32::from_rgb(139, 124, 246),
                accent_deep: Color32::from_rgb(170, 158, 252),
                accent_soft: Color32::from_rgba_unmultiplied(139, 124, 246, 40),
                forest: Color32::from_rgb(76, 201, 160),
                forest_soft: Color32::from_rgba_unmultiplied(37, 92, 75, 70),
                forest_border: Color32::from_rgb(48, 104, 86),
                amber: Color32::from_rgb(224, 177, 90),
                amber_soft: Color32::from_rgba_unmultiplied(168, 112, 30, 52),
                danger: Color32::from_rgb(240, 122, 112),
                danger_soft: Color32::from_rgba_unmultiplied(181, 62, 50, 52),
                danger_border: Color32::from_rgb(104, 56, 52),
                row_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 9),
            }
        } else {
            Self {
                surface: Color32::from_rgb(255, 255, 255),
                surface2: Color32::from_rgb(247, 248, 246),
                surface3: Color32::from_rgb(239, 241, 238),
                ink: Color32::from_rgb(31, 38, 35),
                ink2: Color32::from_rgb(77, 87, 81),
                muted: Color32::from_rgb(122, 132, 125),
                line: Color32::from_rgb(227, 230, 226),
                line_soft: Color32::from_rgb(238, 240, 237),
                border_strong: Color32::from_rgb(207, 213, 206),
                accent: Color32::from_rgb(107, 76, 230),
                accent_deep: Color32::from_rgb(86, 56, 200),
                accent_soft: Color32::from_rgb(240, 236, 254),
                forest: Color32::from_rgb(37, 92, 75),
                forest_soft: Color32::from_rgb(231, 242, 237),
                forest_border: Color32::from_rgb(203, 228, 217),
                amber: Color32::from_rgb(168, 112, 30),
                amber_soft: Color32::from_rgb(251, 241, 225),
                danger: Color32::from_rgb(181, 62, 50),
                danger_soft: Color32::from_rgb(251, 236, 233),
                danger_border: Color32::from_rgb(235, 198, 192),
                row_hover: Color32::from_rgba_unmultiplied(31, 38, 35, 7),
            }
        }
    }
}

fn tint(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

fn fade_color(c: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), ((c.a() as f32) * alpha.clamp(0.0, 1.0)) as u8)
}

fn text_w(ui: &Ui, text: &str, size: f32, mono: bool) -> f32 {
    let font = if mono {
        FontId::monospace(size)
    } else {
        FontId::proportional(size)
    };
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER)
        .size()
        .x
}

fn paint_text(
    ui: &Ui,
    pos: egui::Pos2,
    align: Align2,
    text: &str,
    size: f32,
    color: Color32,
    mono: bool,
) {
    let font = if mono {
        FontId::monospace(size)
    } else {
        FontId::proportional(size)
    };
    ui.painter().text(pos, align, text, font, color);
}

fn badge_colors(pal: &SettingsPal, tone: BadgeTone) -> (Color32, Color32) {
    match tone {
        BadgeTone::Ok | BadgeTone::Primary => (pal.forest_soft, pal.forest),
        BadgeTone::Backup => (pal.amber_soft, pal.amber),
        BadgeTone::Muted | BadgeTone::Type => (pal.surface3, pal.ink2),
    }
}

fn badge(ui: &mut Ui, pal: &SettingsPal, text: &str, tone: BadgeTone) {
    let (bg, fg) = badge_colors(pal, tone);
    let font = if tone == BadgeTone::Type {
        FontId::monospace(9.5)
    } else {
        FontId::proportional(9.5)
    };
    egui::Frame::new()
        .fill(bg)
        .corner_radius(3.0)
        .inner_margin(Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.add(
                egui::Label::new(RichText::new(text).font(font).color(fg))
                    .selectable(false),
            );
        });
}

fn note(ui: &mut Ui, pal: &SettingsPal, text: &str) {
    ui.add(
        egui::Label::new(RichText::new(text).size(10.5).color(pal.muted))
            .wrap()
            .selectable(false),
    );
}

fn soft_sep(ui: &mut Ui, pal: &SettingsPal) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
    ui.painter().line_segment(
        [pos2(rect.left(), rect.center().y), pos2(rect.right(), rect.center().y)],
        Stroke::new(1.0, pal.line_soft),
    );
}

fn hard_sep(ui: &mut Ui, pal: &SettingsPal) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
    ui.painter().line_segment(
        [pos2(rect.left(), rect.center().y), pos2(rect.right(), rect.center().y)],
        Stroke::new(1.0, pal.line),
    );
}

fn section_head(ui: &mut Ui, pal: &SettingsPal, idx: &str, title: &str, hint: Option<&str>) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
    let y = rect.center().y;
    let idx_w = text_w(ui, idx, 9.5, true) + 10.0;
    let idx_rect = Rect::from_min_size(pos2(rect.left(), y - 9.0), vec2(idx_w, 18.0));
    ui.painter().rect_filled(idx_rect, CornerRadius::same(3), pal.accent_soft);
    paint_text(
        ui,
        pos2(idx_rect.center().x, idx_rect.center().y + 0.5),
        Align2::CENTER_CENTER,
        idx,
        9.5,
        pal.accent,
        true,
    );
    paint_text(
        ui,
        pos2(rect.left() + idx_w + 8.0, y),
        Align2::LEFT_CENTER,
        title,
        12.5,
        pal.ink,
        false,
    );
    if let Some(h) = hint {
        paint_text(ui, pos2(rect.right(), y), Align2::RIGHT_CENTER, h, 10.0, pal.muted, false);
    }
    ui.painter().line_segment(
        [pos2(rect.left(), rect.bottom() + 4.0), pos2(rect.right(), rect.bottom() + 4.0)],
        Stroke::new(1.0, pal.line_soft),
    );
    ui.add_space(8.0);
}

fn section<R>(
    ui: &mut Ui,
    pal: &SettingsPal,
    idx: &str,
    title: &str,
    hint: Option<&str>,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let inner = egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.line))
        .corner_radius(8.0)
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            section_head(ui, pal, idx, title, hint);
            add(ui)
        })
        .inner;
    ui.add_space(10.0);
    inner
}

fn draw_switch(painter: &egui::Painter, rect: Rect, t: f32, enabled: bool, pal: &SettingsPal) {
    let track = mix(pal.surface3, pal.forest, t);
    let border = mix(pal.line, pal.forest, t);
    let (track, border) = if enabled {
        (track, border)
    } else {
        (fade_color(track, 0.55), fade_color(border, 0.6))
    };
    painter.rect_filled(rect, CornerRadius::same(8), track);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let cx = rect.left() + 7.0 + t * 12.0;
    let knob = pos2(cx, rect.center().y);
    painter.circle_filled(knob, 5.2, if enabled { Color32::WHITE } else { Color32::from_rgb(220, 223, 220) });
    painter.circle_stroke(knob, 5.0, Stroke::new(1.0, tint(Color32::BLACK, 26)));
}

fn switch_row(
    ui: &mut Ui,
    pal: &SettingsPal,
    value: &mut bool,
    title: &str,
    desc: &str,
    inline_badge: Option<&str>,
    enabled: bool,
) -> bool {
    let full = ui.available_width();
    let h = if desc.is_empty() { 30.0 } else { 42.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(full, h), Sense::hover());
    let row_id = ui.scope_id().with(("settings_switch_row", title));
    let resp = ui.interact(rect, row_id, if enabled { Sense::click() } else { Sense::hover() });
    let hovered = enabled && resp.hovered();
    if hovered {
        ui.painter().rect_filled(rect.shrink2(vec2(7.0, 0.5)), CornerRadius::same(5), pal.row_hover);
        let bar = Rect::from_min_size(pos2(rect.left() - 7.0, rect.center().y - 7.0), vec2(2.0, 14.0));
        ui.painter().rect_filled(bar, CornerRadius::same(1), pal.accent);
    }
    let left = rect.left() + 7.0;
    let title_col = if enabled { pal.ink } else { pal.muted };
    let title_y = if desc.is_empty() { rect.center().y } else { rect.top() + 12.5 };
    paint_text(ui, pos2(left, title_y), Align2::LEFT_CENTER, title, 12.0, title_col, false);
    if let Some(b) = inline_badge {
        let tw = text_w(ui, title, 12.0, false);
        let bw = text_w(ui, b, 9.5, false) + 10.0;
        let br = Rect::from_min_size(pos2(left + tw + 6.0, title_y - 9.0), vec2(bw, 18.0));
        let (bg, fg) = badge_colors(pal, if *value { BadgeTone::Ok } else { BadgeTone::Muted });
        ui.painter().rect_filled(br, CornerRadius::same(3), bg);
        paint_text(
            ui,
            pos2(br.center().x, br.center().y + 0.5),
            Align2::CENTER_CENTER,
            b,
            9.5,
            fg,
            false,
        );
    }
    if !desc.is_empty() {
        paint_text(
            ui,
            pos2(left, rect.top() + 29.0),
            Align2::LEFT_CENTER,
            desc,
            10.5,
            if enabled { pal.muted } else { pal.muted.gamma_multiply(0.8) },
            false,
        );
    }
    let sw_rect = Rect::from_min_size(
        pos2(rect.right() - 7.0 - 28.0, rect.center().y - 8.0),
        vec2(28.0, 16.0),
    );
    let target = if *value { 1.0 } else { 0.0 };
    let t = ui.ctx().animate_value_with_time(
        ui.scope_id().with(("settings_switch_anim", title)),
        target,
        0.16,
    );
    draw_switch(ui.painter(), sw_rect, t, enabled, pal);
    if enabled {
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            *value = !*value;
            return true;
        }
    }
    false
}

fn field_row(
    ui: &mut Ui,
    pal: &SettingsPal,
    label: &str,
    sub: Option<&str>,
    label_w: f32,
    enabled: bool,
    add: impl FnOnce(&mut Ui),
) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.add_space(7.0);
            let (lr, _) = ui.allocate_exact_size(vec2(label_w, 28.0), Sense::hover());
            paint_text(
                ui,
                pos2(lr.left(), lr.center().y),
                Align2::LEFT_CENTER,
                label,
                11.5,
                if enabled { pal.ink2 } else { pal.muted },
                false,
            );
            let rw = (ui.available_width() - 7.0).max(60.0);
            ui.vertical(|ui| {
                ui.set_width(rw);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.add_enabled_ui(enabled, |ui| add(ui));
                if let Some(s) = sub {
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(RichText::new(s).size(10.0).color(pal.muted))
                            .wrap()
                            .selectable(false),
                    );
                }
            });
        });
        ui.add_space(5.0);
    });
}

fn cloud_input(
    ui: &mut Ui,
    pal: &SettingsPal,
    value: &mut String,
    hint: &str,
    width: f32,
    height: f32,
    mono: bool,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let width = width.max(40.0);
    let (rect, outer) = ui.allocate_exact_size(vec2(width, height), if enabled { Sense::click() } else { Sense::hover() });
    let inner = Rect::from_min_max(
        pos2(rect.left() + 8.0, rect.top() + 1.0),
        pos2(rect.right() - 8.0, rect.bottom() - 1.0),
    );
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(5),
        if enabled { pal.surface2 } else { pal.surface3 },
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(egui::Align::Center)),
    );
    child.style_mut().visuals.weak_text_color = Some(pal.muted);
    let font = if mono {
        FontId::monospace(11.0)
    } else {
        FontId::proportional(11.5)
    };
    let resp = child.add(
        egui::TextEdit::singleline(value)
            .frame(egui::Frame::NONE)
            .margin(Margin::same(0))
            .font(font)
            .text_color(if enabled { pal.ink } else { pal.muted })
            .min_size(vec2(inner.width(), inner.height()))
            .align(Align2::LEFT_CENTER)
            .desired_width(f32::INFINITY)
            .hint_text(RichText::new(hint).size(11.5).color(pal.muted)),
    );
    let focused = resp.has_focus();
    let border = if focused {
        pal.accent
    } else if outer.hovered() && enabled {
        pal.border_strong
    } else {
        pal.line
    };
    if focused {
        ui.painter().rect_stroke(
            rect.expand(1.5),
            CornerRadius::same(7),
            Stroke::new(1.5, tint(pal.accent, 34)),
            StrokeKind::Outside,
        );
    }
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    if outer.clicked() && enabled {
        resp.request_focus();
    }
    resp
}

fn select_box(
    ui: &mut Ui,
    pal: &SettingsPal,
    id_salt: &str,
    current_id: &str,
    current_label: &str,
    options: &[(String, String)],
    width: f32,
    height: f32,
) -> Option<String> {
    let enabled = ui.is_enabled();
    let width = width.max(80.0);
    let mut chosen: Option<String> = None;
    ui.push_id(id_salt, |ui| {
        let (rect, resp) = ui.allocate_exact_size(
            vec2(width, height),
            if enabled { Sense::click() } else { Sense::hover() },
        );
        let hovered = enabled && resp.hovered();
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(5),
            if enabled { pal.surface2 } else { pal.surface3 },
        );
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(5),
            Stroke::new(1.0, if hovered { pal.border_strong } else { pal.line }),
            StrokeKind::Inside,
        );
        let galley = ui
            .painter()
            .layout_no_wrap(current_label.to_owned(), FontId::proportional(11.5), pal.ink);
        let clip = Rect::from_min_max(
            pos2(rect.left() + 8.0, rect.top()),
            pos2(rect.right() - 24.0, rect.bottom()),
        );
        ui.painter()
            .with_clip_rect(clip)
            .galley(
                pos2(rect.left() + 8.0, rect.center().y - galley.size().y * 0.5),
                galley,
                if enabled { pal.ink } else { pal.muted },
            );
        // chevron
        let cx = rect.right() - 12.0;
        let cy = rect.center().y;
        ui.painter().line_segment(
            [pos2(cx - 4.0, cy - 2.0), pos2(cx, cy + 2.0)],
            Stroke::new(1.4, pal.muted),
        );
        ui.painter().line_segment(
            [pos2(cx, cy + 2.0), pos2(cx + 4.0, cy - 2.0)],
            Stroke::new(1.4, pal.muted),
        );
        if !enabled {
            return;
        }
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        let popup_w = width.max(160.0);
        egui::Popup::menu(&resp)
            .gap(6.0)
            .width(popup_w)
            .frame(
                egui::Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.line))
                    .corner_radius(6)
                    .inner_margin(Margin::same(3))
                    .shadow(egui::Shadow {
                        offset: [0, 12],
                        blur: 30,
                        spread: 0,
                        color: tint(Color32::BLACK, if pal.ink.r() > 150 { 44 } else { 36 }),
                    }),
            )
            .show(|ui| {
                ui.set_width(popup_w - 6.0);
                ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                for (id, label) in options {
                    let (r, rresp) = ui.allocate_exact_size(
                        vec2(ui.available_width(), 28.0),
                        Sense::click(),
                    );
                    let sel = id == current_id;
                    if sel {
                        ui.painter().rect_filled(r, CornerRadius::same(4), pal.accent_soft);
                    } else if rresp.hovered() {
                        ui.painter().rect_filled(r, CornerRadius::same(4), pal.surface2);
                    }
                    let col = if sel { pal.accent_deep } else { pal.ink2 };
                    let g = ui.painter().layout_no_wrap(
                        label.clone(),
                        FontId::proportional(11.5),
                        col,
                    );
                    let clip = Rect::from_min_max(
                        pos2(r.left() + 8.0, r.top()),
                        pos2(r.right() - if sel { 24.0 } else { 8.0 }, r.bottom()),
                    );
                    ui.painter()
                        .with_clip_rect(clip)
                        .galley(pos2(r.left() + 8.0, r.center().y - g.size().y * 0.5), g, col);
                    if sel {
                        let (cx, cy) = (r.right() - 13.0, r.center().y);
                        ui.painter().line_segment(
                            [pos2(cx - 4.0, cy), pos2(cx - 1.0, cy + 3.0)],
                            Stroke::new(1.6, pal.accent_deep),
                        );
                        ui.painter().line_segment(
                            [pos2(cx - 1.0, cy + 3.0), pos2(cx + 4.0, cy - 3.0)],
                            Stroke::new(1.6, pal.accent_deep),
                        );
                    }
                    if rresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        chosen = Some(id.clone());
                        ui.close();
                    }
                }
            });
    });
    chosen
}

fn paint_sync_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    let mut pts = Vec::with_capacity(20);
    let r = 4.2;
    for i in 0..20 {
        let a = -0.55 + (i as f32 / 19.0) * std::f32::consts::TAU * 0.82;
        pts.push(pos2(center.x + a.cos() * r, center.y + a.sin() * r));
    }
    painter.add(egui::Shape::line(pts, Stroke::new(1.4, color)));
    let end = pos2(center.x + (-0.55f32 + 0.82 * std::f32::consts::TAU).cos() * r, center.y + (-0.55f32 + 0.82 * std::f32::consts::TAU).sin() * r);
    painter.line_segment([pos2(end.x - 2.8, end.y - 0.2), end], Stroke::new(1.4, color));
    painter.line_segment([pos2(end.x, end.y - 3.2), end], Stroke::new(1.4, color));
}

fn cloud_button(
    ui: &mut Ui,
    pal: &SettingsPal,
    text: &str,
    kind: CloudButtonKind,
    height: f32,
    small: bool,
    with_sync_icon: bool,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let font_size = if small { 11.0 } else { 11.5 };
    let pad_x = if small { 8.0 } else { 10.0 };
    let icon_w = if with_sync_icon { 12.0 + 5.0 } else { 0.0 };
    let tw = text_w(ui, text, font_size, false);
    let w = (tw + pad_x * 2.0 + icon_w).max(height);
    let (rect, resp) = ui.allocate_exact_size(
        vec2(w, height),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let hovered = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();
    let (fill, stroke, fg) = match kind {
        CloudButtonKind::Primary => {
            let base = if down {
                mix(pal.accent_deep, Color32::BLACK, 0.12)
            } else if hovered {
                pal.accent_deep
            } else {
                pal.accent
            };
            (base, base, Color32::WHITE)
        }
        CloudButtonKind::Secondary => {
            let fill = if hovered { pal.surface2 } else { pal.surface };
            let stroke = if hovered { pal.border_strong } else { pal.line };
            (fill, stroke, pal.ink)
        }
        CloudButtonKind::Danger => {
            let fill = if hovered { pal.danger_soft } else { pal.surface };
            let stroke = if hovered { pal.danger } else { pal.danger_border };
            (fill, stroke, pal.danger)
        }
    };
    let (fill, stroke, fg) = if enabled {
        (fill, stroke, fg)
    } else {
        (fade_color(fill, 0.5), fade_color(stroke, 0.5), fade_color(fg, 0.45))
    };
    ui.painter().rect_filled(rect, CornerRadius::same(5), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, stroke),
        StrokeKind::Inside,
    );
    let text_x = if with_sync_icon {
        let start = rect.center().x - (icon_w + tw) * 0.5;
        paint_sync_icon(ui.painter(), pos2(start + 6.0, rect.center().y), fg);
        start + icon_w
    } else {
        rect.center().x - tw * 0.5
    };
    paint_text(
        ui,
        pos2(text_x, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font_size,
        fg,
        false,
    );
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

fn draw_check_box(painter: &egui::Painter, rect: Rect, checked: bool, enabled: bool, pal: &SettingsPal) {
    let fill = if checked { pal.forest } else { pal.surface };
    let stroke = if checked { pal.forest } else if enabled { mix(pal.line, pal.ink, 0.12) } else { pal.line };
    let (fill, stroke) = if enabled { (fill, stroke) } else { (fade_color(fill, 0.6), fade_color(stroke, 0.5)) };
    painter.rect_filled(rect, CornerRadius::same(3), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, stroke),
        StrokeKind::Inside,
    );
    if checked {
        let cx = rect.center().x;
        let cy = rect.center().y;
        painter.line_segment(
            [pos2(cx - 3.2, cy + 0.2), pos2(cx - 0.8, cy + 2.5)],
            Stroke::new(1.8, Color32::WHITE),
        );
        painter.line_segment(
            [pos2(cx - 0.8, cy + 2.5), pos2(cx + 3.4, cy - 2.2)],
            Stroke::new(1.8, Color32::WHITE),
        );
    }
}

fn check_row(
    ui: &mut Ui,
    pal: &SettingsPal,
    value: &mut bool,
    label: &str,
    enabled: bool,
) -> bool {
    let tw = text_w(ui, label, 11.5, false);
    let w = (14.0 + 7.0 + tw).min(ui.available_width());
    let (rect, resp) = ui.allocate_exact_size(
        vec2(w, 24.0),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let hovered = enabled && resp.hovered();
    let box_rect = Rect::from_min_size(pos2(rect.left(), rect.center().y - 7.0), vec2(14.0, 14.0));
    draw_check_box(ui.painter(), box_rect, *value, enabled, pal);
    let col = if !enabled {
        pal.muted
    } else if *value || hovered {
        pal.ink
    } else {
        pal.ink2
    };
    paint_text(
        ui,
        pos2(rect.left() + 21.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        11.5,
        col,
        false,
    );
    if enabled && resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        *value = !*value;
        return true;
    }
    false
}

fn check_btn(
    ui: &mut Ui,
    pal: &SettingsPal,
    label: &str,
    checked: bool,
    enabled: bool,
) -> bool {
    let tw = text_w(ui, label, 10.5, false);
    let w = 12.0 + 4.0 + tw + 14.0;
    let (rect, resp) = ui.allocate_exact_size(
        vec2(w, 24.0),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let hovered = enabled && resp.hovered();
    let (fill, stroke) = if enabled {
        (
            if hovered { pal.surface3 } else { pal.surface },
            if hovered { pal.border_strong } else { pal.line },
        )
    } else {
        (fade_color(pal.surface, 0.6), fade_color(pal.line, 0.45))
    };
    ui.painter().rect_filled(rect, CornerRadius::same(5), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, stroke),
        StrokeKind::Inside,
    );
    let box_rect = Rect::from_min_size(pos2(rect.left() + 7.0, rect.center().y - 6.0), vec2(12.0, 12.0));
    draw_check_box(ui.painter(), box_rect, checked, enabled, pal);
    paint_text(
        ui,
        pos2(rect.left() + 23.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        10.5,
        if !enabled {
            pal.muted
        } else if checked || hovered {
            pal.ink
        } else {
            pal.ink2
        },
        false,
    );
    enabled && resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

struct LivePillInfo {
    text: &'static str,
    width: f32,
    height: f32,
}

fn measure_live_pill(ui: &Ui, enabled: bool) -> LivePillInfo {
    let text = if enabled { "同步已开启" } else { "同步已暂停" };
    let width = text_w(ui, text, 10.5, false) + 8.0 + 6.0 + 6.0 + 8.0;
    LivePillInfo { text, width, height: 26.0 }
}

fn live_pill(ui: &mut Ui, pal: &SettingsPal, enabled: bool) -> egui::Response {
    let info = measure_live_pill(ui, enabled);
    let (rect, resp) = ui.allocate_exact_size(vec2(info.width, info.height), Sense::hover());
    let (bg, border, fg) = if enabled {
        (pal.forest_soft, pal.forest_border, pal.forest)
    } else {
        (pal.surface2, pal.line, pal.muted)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(13), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(13),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let dot = pos2(rect.left() + 8.0 + 3.0, rect.center().y);
    if enabled {
        let t = ui.input(|i| i.time) as f32;
        let phase = (t * 0.8).fract();
        let ring_r = 3.0 + phase * 5.0;
        ui.painter().circle_stroke(
            dot,
            ring_r,
            Stroke::new(1.0, tint(fg, ((1.0 - phase) * 170.0) as u8)),
        );
        ui.ctx().request_repaint_after(Duration::from_millis(66));
    }
    ui.painter().circle_filled(dot, 3.0, fg);
    paint_text(
        ui,
        pos2(dot.x + 3.0 + 6.0, rect.center().y),
        Align2::LEFT_CENTER,
        info.text,
        10.5,
        fg,
        false,
    );
    resp
}

fn status_strip(
    ui: &mut Ui,
    pal: &SettingsPal,
    stats: &[(&str, String)],
    latest: &str,
    loading: bool,
) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, if loading { 34.0 } else { 28.0 }), Sense::hover());
    let y = rect.top() + 12.0;
    let mut x = rect.left();
    ui.painter().text(
        pos2(x, y),
        Align2::LEFT_CENTER,
        "●",
        FontId::proportional(6.0),
        pal.forest,
    );
    x += 10.0;
    for (label, val) in stats {
        if x > rect.left() + 10.0 {
            x += 16.0;
        }
        let lw = text_w(ui, label, 10.5, false);
        paint_text(ui, pos2(x, y), Align2::LEFT_CENTER, label, 10.5, pal.muted, false);
        x += lw + 5.0;
        let vw = text_w(ui, val, 10.5, false);
        paint_text(ui, pos2(x, y), Align2::LEFT_CENTER, val, 10.5, pal.ink, false);
        x += vw;
    }
    let latest_col = if loading { pal.accent_deep } else { pal.ink2 };
    let lw = text_w(ui, latest, 10.5, false);
    if rect.right() - x > lw + 18.0 {
        paint_text(
            ui,
            pos2(rect.right(), y),
            Align2::RIGHT_CENTER,
            latest,
            10.5,
            latest_col,
            false,
        );
    }
    ui.painter().line_segment(
        [pos2(rect.left(), rect.bottom() - 0.5), pos2(rect.right(), rect.bottom() - 0.5)],
        Stroke::new(1.0, pal.line_soft),
    );
    if loading {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
        let track = Rect::from_min_size(pos2(rect.left(), rect.bottom() - 9.0), vec2(w, 3.0));
        ui.painter().rect_filled(track, CornerRadius::same(2), pal.surface3);
        let t = (ui.input(|i| i.time) as f32 * 1.35).fract();
        let fw = 120.0f32.min(w * 0.35);
        let fx = rect.left() + t * (w - fw).max(0.0);
        ui.painter().rect_filled(
            Rect::from_min_size(pos2(fx, track.top()), vec2(fw, 3.0)),
            CornerRadius::same(2),
            pal.accent,
        );
    }
}

fn divider(ui: &mut Ui, pal: &SettingsPal, label: &str) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
    let y = rect.center().y;
    let lw = text_w(ui, label, 11.0, false);
    paint_text(ui, pos2(rect.left(), y), Align2::LEFT_CENTER, label, 11.0, pal.ink2, false);
    let x1 = rect.left() + lw + 8.0;
    if x1 < rect.right() {
        ui.painter().line_segment(
            [pos2(x1, y), pos2(rect.right(), y)],
            Stroke::new(1.0, pal.line_soft),
        );
    }
}

fn cache_limit_label(mb: u64) -> String {
    if mb >= 1024 && mb % 1024 == 0 {
        format!("{} GB", mb / 1024)
    } else {
        format!("{mb} MB")
    }
}

fn cache_meter(ui: &mut Ui, pal: &SettingsPal, used_bytes: u64, limit_mb: u64) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 27.0), Sense::hover());
    let left = rect.left() + 7.0;
    let right = rect.right() - 7.0;
    let y = rect.center().y;
    paint_text(ui, pos2(left, y), Align2::LEFT_CENTER, "CACHE", 10.0, pal.ink2, true);
    let cw = text_w(ui, "CACHE", 10.0, true);
    let label = format!("{} / {}", human_bytes(used_bytes), cache_limit_label(limit_mb));
    let lw = text_w(ui, &label, 10.0, true);
    paint_text(ui, pos2(right, y), Align2::RIGHT_CENTER, &label, 10.0, pal.ink2, true);
    let track_l = left + cw + 8.0;
    let track_r = right - lw - 8.0;
    if track_r > track_l + 8.0 {
        let track = Rect::from_min_max(pos2(track_l, y - 2.0), pos2(track_r, y + 2.0));
        ui.painter().rect_filled(track, CornerRadius::same(2), pal.surface3);
        let limit_bytes = (limit_mb.max(1) as f64) * 1024.0 * 1024.0;
        let ratio = (used_bytes as f64 / limit_bytes).clamp(0.0, 1.0) as f32;
        if ratio > 0.0 {
            let fill = Rect::from_min_size(
                track.left_bottom() - vec2(0.0, 4.0),
                vec2((track.width() * ratio).max(2.0), 4.0),
            );
            ui.painter().rect_filled(fill, CornerRadius::same(2), pal.forest);
        }
    }
}

fn provider_type_short(kind: &ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Official { .. } => "official",
        ProviderKind::LocalDir { .. } => "local",
        ProviderKind::WebDav { .. } => "webdav",
        ProviderKind::S3 { .. } => "s3",
        ProviderKind::Sftp { .. } => "sftp",
    }
}

fn paint_provider_glyph(painter: &egui::Painter, rect: Rect, kind: &str, color: Color32) {
    let s = Stroke::new(1.25, color);
    match kind {
        "local" => {
            let top = Rect::from_min_size(pos2(rect.left(), rect.top() + 1.0), vec2(rect.width(), rect.height() * 0.36));
            let bot = Rect::from_min_size(pos2(rect.left(), rect.top() + rect.height() * 0.58), vec2(rect.width(), rect.height() * 0.36));
            painter.rect_stroke(top, CornerRadius::same(1), s, StrokeKind::Inside);
            painter.rect_stroke(bot, CornerRadius::same(1), s, StrokeKind::Inside);
            painter.circle_filled(pos2(top.left() + 2.2, top.center().y), 0.7, color);
            painter.circle_filled(pos2(bot.left() + 2.2, bot.center().y), 0.7, color);
        }
        "sftp" => {
            let r = Rect::from_min_size(rect.min, rect.size());
            painter.rect_stroke(r, CornerRadius::same(1), s, StrokeKind::Inside);
            for i in 0..3 {
                let y = r.top() + r.height() * (0.3 + i as f32 * 0.2);
                painter.line_segment([pos2(r.left() + 2.0, y), pos2(r.right() - if i == 0 { 5.0 } else { 2.0 }, y)], s);
            }
        }
        _ => {
            // cloud
            let r = rect.width() * 0.28;
            let c1 = pos2(rect.left() + r + 0.5, rect.center().y + 0.8);
            let c2 = pos2(rect.center().x + 0.6, rect.center().y - 0.8);
            painter.circle_stroke(c1, r, s);
            painter.circle_stroke(c2, r * 1.15, s);
            painter.line_segment([pos2(c1.x, c1.y + r), pos2(c2.x, c1.y + r)], s);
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

    fn test_current_primary(&mut self, cfg: &Config, ctx: &egui::Context) {
        if self.primary.is_empty() {
            self.test_official_or_popup(cfg, ctx);
            return;
        }
        if let Some((c, s)) = self
            .providers
            .iter()
            .find(|(c, _)| c.id == self.primary)
            .cloned()
        {
            self.start_probe(c, s, ctx);
        } else {
            self.test_official_or_popup(cfg, ctx);
        }
    }

    fn test_official_or_popup(&mut self, cfg: &Config, ctx: &egui::Context) {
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
                self.start_official_probe(base, token, self.official_device_id.clone(), ctx);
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

    /// 设置页「云盘」正文：按设计稿的紧凑嵌入式标签页重排。
    pub fn ui(&mut self, ui: &mut Ui, theme: &Theme, cfg: &mut Config) -> bool {
        self.ensure_loaded(cfg);
        self.poll(ui.ctx());
        let pal = SettingsPal::from_theme(theme);
        let mut changed = false;
        let page_w = ui.available_width().min(660.0);

        ui.scope(|ui| {
            ui.set_max_width(page_w);
            ui.set_width(page_w);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            let header_text = |ui: &mut Ui, w: f32| {
                ui.set_width(w);
                ui.label(RichText::new("云盘").size(18.0).strong().color(pal.ink));
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new("把本地文档同步到 Markd 官方云盘或你自己的云盘（云服务器 / NAS / S3 兼容存储）。")
                            .size(11.0)
                            .color(pal.ink2),
                    )
                    .wrap()
                    .selectable(false),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new("云端文档打开走本地优先缓存，命中即秒开。")
                            .size(11.0)
                            .strong()
                            .color(pal.ink2),
                    )
                    .wrap()
                    .selectable(false),
                );
            };

            // ── 顶部标题 + 同步状态胶囊 + 测试连接 ──
            let pill_info = measure_live_pill(ui, cfg.cloud_sync_enabled);
            let top_btn_text = "测试连接与同步";
            let top_btn_w = text_w(ui, top_btn_text, 11.5, false) + 20.0 + 17.0;
            let actions_w = pill_info.width + 7.0 + top_btn_w;
            let mut top_test = false;
            if page_w >= actions_w + 230.0 {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let left_w = (ui.available_width() - actions_w - 14.0).max(180.0);
                    ui.vertical(|ui| header_text(ui, left_w));
                    ui.with_layout(Layout::right_to_left(egui::Align::TOP), |ui| {
                        if cloud_button(
                            ui,
                            &pal,
                            top_btn_text,
                            CloudButtonKind::Primary,
                            28.0,
                            false,
                            true,
                        )
                        .clicked()
                        {
                            top_test = true;
                        }
                        ui.add_space(7.0);
                        live_pill(ui, &pal, cfg.cloud_sync_enabled);
                    });
                });
            } else {
                header_text(ui, page_w);
                ui.add_space(8.0);
                ui.with_layout(Layout::right_to_left(egui::Align::TOP), |ui| {
                    if cloud_button(
                        ui,
                        &pal,
                        top_btn_text,
                        CloudButtonKind::Primary,
                        28.0,
                        false,
                        true,
                    )
                    .clicked()
                    {
                        top_test = true;
                    }
                    ui.add_space(7.0);
                    live_pill(ui, &pal, cfg.cloud_sync_enabled);
                });
            }
            ui.add_space(11.0);
            hard_sep(ui, &pal);
            ui.add_space(8.0);

            let cache_stats = markd_core_cloud::cache::stats(&self.paths);
            let backup_count = self
                .providers
                .iter()
                .filter(|(c, _)| {
                    c.id != self.primary
                        && self.provider_backups.get(&c.id).copied().unwrap_or(false)
                })
                .count()
                + usize::from(!self.primary.is_empty() && self.official_backup);
            let primary_name = if self.primary.is_empty() {
                "Markd 官方云盘".to_string()
            } else {
                self.providers
                    .iter()
                    .find(|(c, _)| c.id == self.primary)
                    .map(|(c, _)| c.name.clone())
                    .unwrap_or_else(|| self.primary.clone())
            };
            let loading = self.probe_rx.is_some() || self.init_pending.is_some();
            let latest = if loading {
                "正在测试连接…".to_string()
            } else {
                format!("主云盘：{primary_name} · 本地优先缓存")
            };
            let stats_items = [
                ("缓存占用", human_bytes(cache_stats.bytes)),
                ("缓存文件", format!("{} 个", cache_stats.files)),
                ("备份目标", format!("{backup_count} 个在线")),
            ];
            status_strip(ui, &pal, &stats_items, &latest, loading);
            ui.add_space(10.0);

            if top_test {
                let ctx = ui.ctx().clone();
                self.test_current_primary(cfg, &ctx);
            }

            // ── 01 当前云盘 ──
            let mut options: Vec<(String, String)> = vec![(
                OFFICIAL_PROVIDER_ID.to_string(),
                "Markd 官方云盘 · 主云盘".to_string(),
            )];
            for (c, _) in &self.providers {
                options.push((
                    c.id.clone(),
                    format!("{} · {}", c.name, provider_type_short(&c.kind)),
                ));
            }
            let cur = if self.primary.is_empty() {
                OFFICIAL_PROVIDER_ID.to_string()
            } else {
                self.primary.clone()
            };
            let cur_label = options
                .iter()
                .find(|(id, _)| *id == cur)
                .map(|(_, label)| label.clone())
                .unwrap_or_else(|| cur.clone());
            let mut set_primary: Option<String> = None;
            section(ui, &pal, "01", "当前云盘", None, |ui| {
                field_row(ui, &pal, "主云盘", None, 142.0, true, |ui| {
                    let w = ui.available_width().min(360.0);
                    if let Some(id) = select_box(
                        ui,
                        &pal,
                        "cloud_primary_select",
                        &cur,
                        &cur_label,
                        &options,
                        w,
                        28.0,
                    ) {
                        if id != cur {
                            set_primary = Some(id);
                        }
                    }
                });
                note(ui, &pal, "自定义云盘不占 Markd 配额，只受你自己存储的容量限制。");
                ui.add_space(3.0);
                note(
                    ui,
                    &pal,
                    "主云盘负责写入与自动同步；启用的备份云盘在云盘页只读，主云盘的新增 / 修改 / 重命名 / 删除会自动单向镜像到各备份目标。",
                );
                ui.add_space(2.0);
            });
            if let Some(id) = set_primary {
                let norm = if id == OFFICIAL_PROVIDER_ID {
                    String::new()
                } else {
                    id.clone()
                };
                let old_primary = self.primary.clone();
                cfg.cloud_active_provider = norm.clone();
                self.primary = norm.clone();
                if old_primary.is_empty() && !norm.is_empty() {
                    self.official_backup = true;
                } else if !old_primary.is_empty()
                    && old_primary != norm
                    && self.providers.iter().any(|(c, _)| c.id == old_primary)
                {
                    self.provider_backups.insert(old_primary, true);
                }
                if !norm.is_empty() {
                    self.provider_backups.insert(norm, false);
                } else {
                    self.official_backup = false;
                }
                let name = options
                    .iter()
                    .find(|(oid, _)| *oid == id)
                    .map(|(_, label)| label.clone())
                    .unwrap_or_else(|| id.clone());
                if self.save_list() {
                    self.popup = Some(ActionPopup::success("主云盘已切换", name));
                }
                changed = true;
            }

            // ── 02 同步设置 ──
            let cache_msg_now = self.cache_msg.clone();
            let mut clear_cache_clicked = false;
            section(
                ui,
                &pal,
                "02",
                "同步设置",
                Some("本地优先 · 单向镜像"),
                |ui| {
                    let mut sync_on = cfg.cloud_sync_enabled;
                    let sync_badge = if sync_on { "运行中" } else { "已暂停" };
                    if switch_row(
                        ui,
                        &pal,
                        &mut sync_on,
                        "开启云盘同步",
                        "关闭后不做自动上传 / 拉取，仍可手动下载与上传",
                        Some(sync_badge),
                        true,
                    ) {
                        cfg.cloud_sync_enabled = sync_on;
                        changed = true;
                    }
                    soft_sep(ui, &pal);
                    let sync_enabled = cfg.cloud_sync_enabled;

                    let mut auto_on = cfg.cloud_auto_sync;
                    if switch_row(
                        ui,
                        &pal,
                        &mut auto_on,
                        "开启自动同步",
                        "云端保存即传，本地文档按设定间隔自动上云",
                        None,
                        sync_enabled,
                    ) {
                        cfg.cloud_auto_sync = auto_on;
                        changed = true;
                    }
                    if sync_enabled && cfg.cloud_auto_sync {
                        soft_sep(ui, &pal);
                        field_row(ui, &pal, "本地文档自动同步间隔", None, 142.0, true, |ui| {
                            let cur_secs = markd_core_media::workspace::clamp_cloud_doc_sync_interval_secs(
                                cfg.cloud_doc_sync_interval_secs,
                            );
                            let opts: Vec<(String, String)> = [(30u64, "30 秒"), (60, "1 分钟"), (300, "5 分钟"), (900, "15 分钟")]
                                .into_iter()
                                .map(|(s, t)| (s.to_string(), t.to_string()))
                                .collect();
                            let cur_id = cur_secs.to_string();
                            let cur_label = opts
                                .iter()
                                .find(|(id, _)| *id == cur_id)
                                .map(|(_, t)| t.clone())
                                .unwrap_or_else(|| "1 分钟".to_string());
                            if let Some(id) = select_box(
                                ui,
                                &pal,
                                "cloud_doc_sync_interval",
                                &cur_id,
                                &cur_label,
                                &opts,
                                128.0,
                                28.0,
                            ) {
                                if let Ok(secs) = id.parse::<u64>() {
                                    if secs != cur_secs {
                                        cfg.cloud_doc_sync_interval_secs = secs;
                                        changed = true;
                                    }
                                }
                            }
                        });
                    }
                    soft_sep(ui, &pal);

                    field_row(
                        ui,
                        &pal,
                        "本地文档默认同步目录",
                        Some("留空 = 根目录"),
                        142.0,
                        sync_enabled,
                        |ui| {
                            let w = ui.available_width();
                            let resp = cloud_input(
                                ui,
                                &pal,
                                &mut cfg.cloud_doc_sync_folder,
                                "本地文档",
                                w,
                                28.0,
                                false,
                            );
                            if resp.changed() {
                                cfg.cloud_doc_sync_folder = cfg
                                    .cloud_doc_sync_folder
                                    .trim()
                                    .trim_matches('/')
                                    .to_string();
                                changed = true;
                            }
                        },
                    );
                    soft_sep(ui, &pal);

                    let mut prefetch = cfg.cloud_prefetch;
                    if switch_row(
                        ui,
                        &pal,
                        &mut prefetch,
                        "空闲时预取最近文件到本地缓存",
                        "最多缓存 2 MB，加快再次打开速度",
                        None,
                        sync_enabled,
                    ) {
                        cfg.cloud_prefetch = prefetch;
                        changed = true;
                    }
                    if sync_enabled && cfg.cloud_prefetch {
                        cache_meter(
                            ui,
                            &pal,
                            cache_stats.bytes,
                            cfg.cloud_cache_limit_mb,
                        );
                        soft_sep(ui, &pal);
                        field_row(ui, &pal, "缓存上限", None, 142.0, true, |ui| {
                            let cur_mb = cfg.cloud_cache_limit_mb;
                            let opts: Vec<(String, String)> = [
                                (100u64, "100 MB"),
                                (500, "500 MB"),
                                (1024, "1 GB"),
                                (2048, "2 GB"),
                                (5120, "5 GB"),
                            ]
                            .into_iter()
                            .map(|(mb, t)| (mb.to_string(), t.to_string()))
                            .collect();
                            let cur_id = cur_mb.to_string();
                            let cur_label = opts
                                .iter()
                                .find(|(id, _)| *id == cur_id)
                                .map(|(_, t)| t.clone())
                                .unwrap_or_else(|| cache_limit_label(cur_mb));
                            if let Some(id) = select_box(
                                ui,
                                &pal,
                                "cloud_cache_limit",
                                &cur_id,
                                &cur_label,
                                &opts,
                                128.0,
                                28.0,
                            ) {
                                if let Ok(mb) = id.parse::<u64>() {
                                    if mb != cur_mb {
                                        cfg.cloud_cache_limit_mb = mb;
                                        changed = true;
                                    }
                                }
                            }
                        });
                        soft_sep(ui, &pal);
                        field_row(ui, &pal, "流量策略", None, 142.0, true, |ui| {
                            let opts: Vec<(String, String)> = [
                                ("always", "始终"),
                                ("wifi", "仅 Wi-Fi"),
                                ("never", "从不"),
                            ]
                            .into_iter()
                            .map(|(k, t)| (k.to_string(), t.to_string()))
                            .collect();
                            let cur_id = match cfg.cloud_traffic_policy.as_str() {
                                "wifi" => "wifi",
                                "never" => "never",
                                _ => "always",
                            }
                            .to_string();
                            let cur_label = opts
                                .iter()
                                .find(|(id, _)| *id == cur_id)
                                .map(|(_, t)| t.clone())
                                .unwrap_or_else(|| "始终".to_string());
                            if let Some(id) = select_box(
                                ui,
                                &pal,
                                "cloud_traffic_policy",
                                &cur_id,
                                &cur_label,
                                &opts,
                                128.0,
                                28.0,
                            ) {
                                if cfg.cloud_traffic_policy != id {
                                    cfg.cloud_traffic_policy = id;
                                    changed = true;
                                }
                            }
                        });
                    }
                    soft_sep(ui, &pal);

                    field_row(ui, &pal, "冲突处理", None, 142.0, sync_enabled, |ui| {
                        let opts: Vec<(String, String)> = [
                            ("copy", "保留冲突副本（推荐）"),
                            ("cloud", "云端优先"),
                            ("local", "本地优先"),
                        ]
                        .into_iter()
                        .map(|(k, t)| (k.to_string(), t.to_string()))
                        .collect();
                        let cur_id = match cfg.cloud_conflict_policy.as_str() {
                            "cloud" => "cloud",
                            "local" => "local",
                            _ => "copy",
                        }
                        .to_string();
                        let cur_label = opts
                            .iter()
                            .find(|(id, _)| *id == cur_id)
                            .map(|(_, t)| t.clone())
                            .unwrap_or_else(|| "保留冲突副本（推荐）".to_string());
                        if let Some(id) = select_box(
                            ui,
                            &pal,
                            "cloud_conflict_policy",
                            &cur_id,
                            &cur_label,
                            &opts,
                            190.0,
                            28.0,
                        ) {
                            if cfg.cloud_conflict_policy != id {
                                cfg.cloud_conflict_policy = id;
                                changed = true;
                            }
                        }
                    });
                    ui.add_space(3.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(9.0, 4.0);
                        ui.add_space(7.0);
                        if cloud_button(
                            ui,
                            &pal,
                            "清空缓存",
                            CloudButtonKind::Secondary,
                            24.0,
                            true,
                            false,
                        )
                        .clicked()
                        {
                            clear_cache_clicked = true;
                        }
                        let hint = cache_msg_now.clone().unwrap_or_else(|| {
                            format!(
                                "当前占用 {} · 清空后下次打开会重新生成",
                                human_bytes(cache_stats.bytes)
                            )
                        });
                        ui.add(
                            egui::Label::new(RichText::new(hint).size(10.0).color(pal.muted))
                                .wrap()
                                .selectable(false),
                        );
                    });
                    ui.add_space(4.0);
                },
            );
            if clear_cache_clicked {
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

            // ── 03 Markd 官方云盘 ──
            let off_is_primary = self.primary.is_empty();
            let mut ob = self.official_backup && !off_is_primary;
            let ob_before = ob;
            section(
                ui,
                &pal,
                "03",
                "Markd 官方云盘",
                Some("账号体系"),
                |ui| {
                    note(
                        ui,
                        &pal,
                        "官方云盘需要登录 Markd 账号；登录后在首页「云文件 → Markd 云盘」使用。",
                    );
                    ui.add_space(6.0);
                    field_row(
                        ui,
                        &pal,
                        "服务地址",
                        Some("留空 = 官方地址；自建 / 测试后端可填 http://127.0.0.1:8080"),
                        142.0,
                        true,
                        |ui| {
                            let w = ui.available_width();
                            let mut base = cfg.cloud_official_base_url.clone();
                            if cloud_input(ui, &pal, &mut base, "https://…", w, 28.0, true)
                                .changed()
                            {
                                cfg.cloud_official_base_url = base;
                                changed = true;
                            }
                        },
                    );
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        ui.add_space(7.0);
                        check_row(
                            ui,
                            &pal,
                            &mut ob,
                            "作为备份目标（仅同步 Markdown 文件）",
                            !off_is_primary,
                        );
                    });
                    ui.add_space(4.0);
                    if off_is_primary {
                        note(ui, &pal, "当前主云盘就是官方云盘，无需再作为备份目标。");
                    } else if ob {
                        note(ui, &pal, "官方云盘当前仅作为备份目标，同步 Markdown 文件。");
                    } else {
                        note(ui, &pal, "开启后主云盘的新增 / 修改 / 重命名 / 删除会自动单向镜像到官方云盘。");
                    }
                    ui.add_space(2.0);
                },
            );
            if ob != ob_before {
                self.official_backup = ob;
                self.save_list();
                changed = true;
            }

            // ── 04 自定义云盘 ──
            let provider_hint = format!("{} 个配置", self.providers.len());
            let path_display = store::providers_path_display(&self.paths);
            let mut remove_id: Option<String> = None;
            let mut edit_target: Option<(ProviderConfig, String)> = None;
            let mut init_id: Option<(String, String)> = None;
            let mut probe_target: Option<(ProviderConfig, String)> = None;
            let mut set_active: Option<String> = None;
            let mut backup_toggle: Option<(String, bool)> = None;
            let mut save_clicked = false;
            let mut test_clicked = false;
            let mut cancel_clicked = false;
            section(
                ui,
                &pal,
                "04",
                "自定义云盘",
                Some(provider_hint.as_str()),
                |ui| {
                    egui::Frame::new()
                        .fill(pal.surface2)
                        .stroke(Stroke::new(1.0, pal.line_soft))
                        .corner_radius(5.0)
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                                ui.label(RichText::new("配置文件：").size(10.0).color(pal.ink2));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&path_display)
                                            .font(FontId::monospace(10.0))
                                            .color(pal.ink2),
                                    )
                                    .selectable(false),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new("（凭证用本机密钥加密保存，退出登录不会清除）")
                                            .size(10.0)
                                            .color(pal.muted),
                                    )
                                    .selectable(false),
                                );
                            });
                        });
                    ui.add_space(6.0);
                    divider(ui, &pal, "已配置");
                    ui.add_space(3.0);

                    if self.providers.is_empty() {
                        egui::Frame::new()
                            .fill(pal.surface2)
                            .stroke(Stroke::new(1.0, pal.line_soft))
                            .corner_radius(6.0)
                            .inner_margin(Margin::symmetric(12, 14))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.vertical_centered(|ui| {
                                    note(ui, &pal, "还没有添加自定义云盘。在下方选择类型并填写连接信息即可。");
                                });
                            });
                        ui.add_space(8.0);
                    }

                    for (cfg_item, secret) in &self.providers {
                        let is_primary = cfg_item.id == self.primary;
                        let backup_on = !is_primary
                            && self.provider_backups.get(&cfg_item.id).copied().unwrap_or(false);
                        let kind_short = provider_type_short(&cfg_item.kind);
                        let card = egui::Frame::new()
                            .fill(pal.surface2)
                            .stroke(Stroke::new(1.0, pal.line_soft))
                            .corner_radius(6.0)
                            .inner_margin(Margin::symmetric(11, 9))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                                    let (gr, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                                    ui.painter().rect_filled(gr, CornerRadius::same(5), pal.surface);
                                    ui.painter().rect_stroke(
                                        gr,
                                        CornerRadius::same(5),
                                        Stroke::new(1.0, pal.line),
                                        StrokeKind::Inside,
                                    );
                                    paint_provider_glyph(ui.painter(), gr.shrink(5.5), kind_short, pal.ink2);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(5.0, 2.0);
                                            ui.label(
                                                RichText::new(&cfg_item.name)
                                                    .size(12.0)
                                                    .strong()
                                                    .color(pal.ink),
                                            );
                                            if is_primary {
                                                badge(ui, &pal, "主云盘", BadgeTone::Primary);
                                            } else if backup_on {
                                                badge(ui, &pal, "备份", BadgeTone::Backup);
                                            }
                                            badge(ui, &pal, kind_short, BadgeTone::Type);
                                        });
                                        let (prefix, user_dir) = cfg_item.prefix_parts();
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
                                            ui.label(RichText::new("云目录").size(10.5).color(pal.muted));
                                            egui::Frame::new()
                                                .fill(pal.surface)
                                                .stroke(Stroke::new(1.0, pal.line_soft))
                                                .corner_radius(3.0)
                                                .inner_margin(Margin::symmetric(4, 1))
                                                .show(ui, |ui| {
                                                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                                    ui.label(
                                                        RichText::new(format!("{prefix}/users/{user_dir}"))
                                                            .font(FontId::monospace(10.0))
                                                            .color(pal.ink2),
                                                    );
                                                });
                                        });
                                    });
                                });
                                ui.add_space(7.0);
                                soft_sep(ui, &pal);
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(5.0, 4.0);
                                    if check_btn(
                                        ui,
                                        &pal,
                                        "参与多服务器备份",
                                        backup_on,
                                        !is_primary,
                                    ) {
                                        backup_toggle = Some((cfg_item.id.clone(), !backup_on));
                                    }
                                    if cloud_button(
                                        ui,
                                        &pal,
                                        "测试连接",
                                        CloudButtonKind::Secondary,
                                        24.0,
                                        true,
                                        false,
                                    )
                                    .clicked()
                                    {
                                        probe_target = Some((cfg_item.clone(), secret.clone()));
                                    }
                                    if cloud_button(
                                        ui,
                                        &pal,
                                        "初始化用户目录",
                                        CloudButtonKind::Secondary,
                                        24.0,
                                        true,
                                        false,
                                    )
                                    .clicked()
                                    {
                                        let (_p, user_dir) = cfg_item.prefix_parts();
                                        init_id = Some((cfg_item.id.clone(), user_dir));
                                    }
                                    if !is_primary
                                        && cloud_button(
                                            ui,
                                            &pal,
                                            "设为主云盘",
                                            CloudButtonKind::Secondary,
                                            24.0,
                                            true,
                                            false,
                                        )
                                        .clicked()
                                    {
                                        set_active = Some(cfg_item.id.clone());
                                    }
                                    if cloud_button(
                                        ui,
                                        &pal,
                                        "编辑",
                                        CloudButtonKind::Secondary,
                                        24.0,
                                        true,
                                        false,
                                    )
                                    .clicked()
                                    {
                                        edit_target = Some((cfg_item.clone(), secret.clone()));
                                    }
                                    if cloud_button(
                                        ui,
                                        &pal,
                                        "删除配置",
                                        CloudButtonKind::Danger,
                                        24.0,
                                        true,
                                        false,
                                    )
                                    .clicked()
                                    {
                                        remove_id = Some(cfg_item.id.clone());
                                    }
                                });
                                ui.add_space(2.0);
                            });
                        let rect = card.response.rect;
                        let stripe = if is_primary {
                            pal.forest
                        } else if backup_on {
                            pal.amber
                        } else {
                            pal.muted
                        };
                        ui.painter().rect_filled(
                            Rect::from_min_size(
                                pos2(rect.left() + 0.5, rect.top() + 1.0),
                                vec2(3.0, rect.height() - 2.0),
                            ),
                            CornerRadius::same(2),
                            stripe,
                        );
                        ui.add_space(8.0);
                    }

                    ui.add_space(2.0);
                    divider(ui, &pal, if self.form.editing.is_empty() { "添加云盘" } else { "编辑云盘配置" });
                    ui.add_space(3.0);

                    let kind_list = [
                        FormKind::LocalDir,
                        FormKind::WebDav,
                        FormKind::S3,
                        FormKind::Sftp,
                    ];
                    field_row(ui, &pal, "类型", None, 66.0, true, |ui| {
                        let opts: Vec<(String, String)> = kind_list
                            .iter()
                            .map(|k| (k.label().to_string(), k.label().to_string()))
                            .collect();
                        let cur_label = self.form.kind.label().to_string();
                        let w = ui.available_width();
                        if let Some(v) = select_box(
                            ui,
                            &pal,
                            "cloud_add_kind",
                            &cur_label,
                            &cur_label,
                            &opts,
                            w,
                            28.0,
                        ) {
                            if let Some(k) = kind_list.iter().find(|k| k.label() == v) {
                                self.form.kind = *k;
                            }
                        }
                    });
                    soft_sep(ui, &pal);
                    field_row(ui, &pal, "名称", None, 66.0, true, |ui| {
                        let w = ui.available_width();
                        cloud_input(ui, &pal, &mut self.form.name, "家里 NAS", w, 28.0, false);
                    });
                    soft_sep(ui, &pal);

                    match self.form.kind {
                        FormKind::LocalDir => {
                            field_row(ui, &pal, "本地目录", None, 66.0, true, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                    let btn_w = text_w(ui, "选择…", 11.5, false) + 20.0;
                                    let input_w = (ui.available_width() - btn_w - 6.0).max(80.0);
                                    cloud_input(
                                        ui,
                                        &pal,
                                        &mut self.form.root,
                                        "/Volumes/NAS 或挂载目录路径",
                                        input_w,
                                        28.0,
                                        false,
                                    );
                                    if cloud_button(
                                        ui,
                                        &pal,
                                        "选择…",
                                        CloudButtonKind::Secondary,
                                        28.0,
                                        false,
                                        false,
                                    )
                                    .clicked()
                                    {
                                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                            self.form.root = dir.display().to_string();
                                        }
                                    }
                                });
                            });
                            soft_sep(ui, &pal);
                        }
                        FormKind::WebDav => {
                            field_row(ui, &pal, "服务地址", None, 66.0, true, |ui| {
                                let w = ui.available_width();
                                cloud_input(
                                    ui,
                                    &pal,
                                    &mut self.form.endpoint,
                                    "https://nas.example.com/dav",
                                    w,
                                    28.0,
                                    true,
                                );
                            });
                            soft_sep(ui, &pal);
                            field_row(ui, &pal, "根路径", None, 66.0, true, |ui| {
                                let w = ui.available_width();
                                cloud_input(ui, &pal, &mut self.form.root, "可留空", w, 28.0, false);
                            });
                            soft_sep(ui, &pal);
                            field_row(ui, &pal, "用户名", None, 66.0, true, |ui| {
                                let w = ui.available_width();
                                cloud_input(ui, &pal, &mut self.form.username, "", w, 28.0, false);
                            });
                            soft_sep(ui, &pal);
                            field_row(ui, &pal, "密码", None, 66.0, true, |ui| {
                                let w = ui.available_width();
                                cloud_input(ui, &pal, &mut self.form.secret, "", w, 28.0, false);
                            });
                            soft_sep(ui, &pal);
                        }
                        FormKind::S3 => {
                            field_row(ui, &pal, "服务地址", None, 66.0, true, |ui| {
                                let w = ui.available_width();
                                cloud_input(
                                    ui,
                                    &pal,
                                    &mut self.form.endpoint,
                                    "https://oss-cn-hangzhou.aliyuncs.com 或 http://127.0.0.1:9000",
                                    w,
                                    28.0,
                                    true,
                                );
                            });
                            soft_sep(ui, &pal);
                            field_row(ui, &pal, "Bucket", None, 66.0, true, |ui| {
                                let w = ui.available_width();
                                cloud_input(ui, &pal, &mut self.form.bucket, "", w, 28.0, false);
                            });
                            soft_sep(ui, &pal);
                            field_row(ui, &pal, "Region", None, 66.0, true, |ui| {
                                let w = ui.available_width();
                                cloud_input(
                                    ui,
                                    &pal,
                                    &mut self.form.region,
                                    "us-east-1（MinIO 可填任意值）",
                                    w,
                                    28.0,
                                    false,
                                );
                            });
                            soft_sep(ui, &pal);
                            field_row(ui, &pal, "Access Key", None, 66.0, true, |ui| {
                                let w = ui.available_width();
                                cloud_input(ui, &pal, &mut self.form.access_key, "", w, 28.0, true);
                            });
                            soft_sep(ui, &pal);
                            field_row(ui, &pal, "Secret Key", None, 66.0, true, |ui| {
                                let w = ui.available_width();
                                cloud_input(ui, &pal, &mut self.form.secret, "", w, 28.0, false);
                            });
                            soft_sep(ui, &pal);
                            field_row(ui, &pal, "寻址方式", None, 66.0, true, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                    // 复用自绘复选框样式。
                                    let mut ps = self.form.path_style;
                                    if check_row(
                                        ui,
                                        &pal,
                                        &mut ps,
                                        "Path-Style（MinIO / 自建服务通常勾选）",
                                        true,
                                    ) {
                                        self.form.path_style = ps;
                                    }
                                });
                            });
                            soft_sep(ui, &pal);
                        }
                        FormKind::Sftp => {
                            field_row(ui, &pal, "主机", None, 66.0, true, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                    let port_label_w = text_w(ui, "端口", 11.0, false);
                                    let port_w = 54.0;
                                    let host_w = (ui.available_width()
                                        - port_label_w
                                        - port_w
                                        - 18.0)
                                        .max(80.0);
                                    cloud_input(
                                        ui,
                                        &pal,
                                        &mut self.form.endpoint,
                                        "192.168.10.100",
                                        host_w,
                                        28.0,
                                        true,
                                    );
                                    ui.label(RichText::new("端口").size(11.0).color(pal.ink2));
                                    cloud_input(
                                        ui,
                                        &pal,
                                        &mut self.form.port,
                                        "",
                                        port_w,
                                        28.0,
                                        true,
                                    );
                                });
                            });
                            soft_sep(ui, &pal);
                            field_row(ui, &pal, "根路径", None, 66.0, true, |ui| {
                                let w = ui.available_width();
                                cloud_input(
                                    ui,
                                    &pal,
                                    &mut self.form.root,
                                    "可留空；如 /data",
                                    w,
                                    28.0,
                                    true,
                                );
                            });
                            soft_sep(ui, &pal);
                            field_row(ui, &pal, "用户名", None, 66.0, true, |ui| {
                                let w = ui.available_width();
                                cloud_input(ui, &pal, &mut self.form.username, "", w, 28.0, true);
                            });
                            soft_sep(ui, &pal);
                            field_row(ui, &pal, "密码", None, 66.0, true, |ui| {
                                let w = ui.available_width();
                                cloud_input(
                                    ui,
                                    &pal,
                                    &mut self.form.secret,
                                    "使用私钥时可留空",
                                    w,
                                    28.0,
                                    false,
                                );
                            });
                            soft_sep(ui, &pal);
                            field_row(ui, &pal, "私钥路径", None, 66.0, true, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                    let btn_w = text_w(ui, "选择…", 11.5, false) + 20.0;
                                    let input_w = (ui.available_width() - btn_w - 6.0).max(80.0);
                                    cloud_input(
                                        ui,
                                        &pal,
                                        &mut self.form.private_key_path,
                                        "可选：~/.ssh/id_ed25519",
                                        input_w,
                                        28.0,
                                        true,
                                    );
                                    if cloud_button(
                                        ui,
                                        &pal,
                                        "选择…",
                                        CloudButtonKind::Secondary,
                                        28.0,
                                        false,
                                        false,
                                    )
                                    .clicked()
                                    {
                                        if let Some(f) = rfd::FileDialog::new().pick_file() {
                                            self.form.private_key_path = f.display().to_string();
                                        }
                                    }
                                });
                            });
                            soft_sep(ui, &pal);
                        }
                    }

                    field_row(ui, &pal, "根前缀", None, 66.0, true, |ui| {
                        let w = ui.available_width();
                        cloud_input(ui, &pal, &mut self.form.root_prefix, "Markd", w, 28.0, false);
                    });
                    soft_sep(ui, &pal);
                    field_row(ui, &pal, "用户目录", None, 66.0, true, |ui| {
                        let w = ui.available_width();
                        cloud_input(
                            ui,
                            &pal,
                            &mut self.form.user_dir,
                            "留空自动生成 u_xxxxxx；多设备请填相同值",
                            w,
                            28.0,
                            true,
                        );
                    });
                    ui.add_space(9.0);
                    soft_sep(ui, &pal);
                    ui.add_space(9.0);
                    let editing = !self.form.editing.is_empty();
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(7.0, 6.0);
                        if cloud_button(
                            ui,
                            &pal,
                            if editing { "保存修改" } else { "保存并添加" },
                            CloudButtonKind::Primary,
                            28.0,
                            false,
                            false,
                        )
                        .clicked()
                        {
                            save_clicked = true;
                        }
                        if cloud_button(
                            ui,
                            &pal,
                            "测试连接",
                            CloudButtonKind::Secondary,
                            28.0,
                            false,
                            false,
                        )
                        .clicked()
                        {
                            test_clicked = true;
                        }
                        if editing
                            && cloud_button(
                                ui,
                                &pal,
                                "取消编辑",
                                CloudButtonKind::Secondary,
                                28.0,
                                false,
                                false,
                            )
                            .clicked()
                        {
                            cancel_clicked = true;
                        }
                    });
                },
            );

            // 处理自定义云盘卡片操作。
            if let Some((id, on)) = backup_toggle {
                self.provider_backups.insert(id, on);
                if self.save_list() {
                    self.popup = Some(ActionPopup::success(
                        if on { "已开启多服务器备份" } else { "已关闭多服务器备份" },
                        if on {
                            "后续主云盘写入会自动镜像到这台云盘"
                        } else {
                            "这台云盘不再接收自动镜像"
                        },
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
                self.popup = Some(ActionPopup::loading(
                    "正在初始化用户目录",
                    name.clone(),
                ));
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
                let ctx = ui.ctx().clone();
                self.start_probe(c, s, &ctx);
            }

            let editing = self.form.editing.clone();
            let existing: Vec<ProviderConfig> = self.providers.iter().map(|(c, _)| c.clone()).collect();
            let new_id = if editing.is_empty() {
                store::new_provider_id(&existing)
            } else {
                editing.clone()
            };
            if save_clicked {
                match self.form.build(new_id.clone(), &self.paths) {
                    Ok(c) => {
                        let secret = self.form.secret.clone();
                        if let Some(slot) = self
                            .providers
                            .iter_mut()
                            .find(|(p, _)| p.id == new_id)
                        {
                            *slot = (c.clone(), secret);
                        } else {
                            self.providers.push((c.clone(), secret));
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
            if test_clicked {
                let secret = self.form.secret.clone();
                match self.form.build(new_id, &self.paths) {
                    Ok(c) => {
                        let ctx = ui.ctx().clone();
                        self.start_probe(c, secret, &ctx);
                    }
                    Err(e) => {
                        self.popup = Some(ActionPopup::error(
                            "连接测试无法开始",
                            "请检查填写内容",
                            vec![e],
                        ));
                    }
                }
            }
            if cancel_clicked {
                self.form = AddForm {
                    user_dir: store::suggested_user_dir(&self.paths),
                    ..Default::default()
                };
            }
        });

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


#[cfg(test)]
mod ui_tests {
    use super::*;
    use markd_core_theme::theme::ThemeKind;

    #[test]
    fn cloud_settings_ui_renders_without_panic() {
        let dir = std::env::temp_dir().join(format!(
            "markd-cloud-settings-ui-test-{}",
            std::process::id()
        ));
        let mut panel = CloudSettingsPanel::default();
        panel.loaded = true;
        panel.paths = CloudPaths::new(&dir);
        panel.primary = "p1".into();
        panel.providers.push((
            ProviderConfig {
                id: "p1".into(),
                name: "测试node100".into(),
                kind: ProviderKind::Sftp {
                    endpoint: "192.168.10.100".into(),
                    port: 22,
                    root: "/srv/markd".into(),
                    root_prefix: "Markd".into(),
                    user_dir: "u_test".into(),
                    username: "root".into(),
                    private_key_path: None,
                },
                lan_endpoint: None,
            },
            "secret".into(),
        ));
        panel.providers.push((
            ProviderConfig {
                id: "p2".into(),
                name: "备份盘".into(),
                kind: ProviderKind::LocalDir {
                    root: "/tmp".into(),
                    root_prefix: "Markd".into(),
                    user_dir: "u_test".into(),
                },
                lan_endpoint: None,
            },
            String::new(),
        ));
        panel.provider_backups.insert("p2".into(), true);
        let mut cfg = Config::default();
        let ctx = egui::Context::default();
        for kind in [ThemeKind::Light, ThemeKind::Dark] {
            let theme = Theme::get(kind);
            for _ in 0..2 {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        pos2(0.0, 0.0),
                        vec2(760.0, 900.0),
                    )),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |root| {
                    let mut ui = egui::Ui::new(
                        root.clone(),
                        egui::Id::unique("cloud_settings_ui_test"),
                        UiBuilder::new(),
                    );
                    let mut child = ui.new_child(UiBuilder::new().max_rect(ui.max_rect()));
                    egui::ScrollArea::vertical().show(&mut child, |ui| {
                        panel.ui(ui, &theme, &mut cfg);
                    });
                });
                out.textures_delta.clear();
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// 让主应用把 `SharedHandle` 的发送端交给设置面板以外的模块（保留导出避免未使用告警）。
pub fn _assert_shared(_: Option<SharedHandle>) {}
