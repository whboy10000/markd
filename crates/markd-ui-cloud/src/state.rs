//! 云盘界面状态：持有 `CloudHandle`（后台线程）、提供方列表、当前目录、同步状态等。
//!
//! 与 egui 弱耦合：只依赖 `egui::Context::request_repaint`；所有网络/磁盘操作都在
//! `markd-core-cloud` 的后台线程里执行，这里负责发请求、消化事件。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use markd_core_cloud::model::{
    is_markdown_name, CloudFileMeta, ProviderConfig, Quota, VersionEntry, WorkspaceState,
    MARKDOWN_ONLY_OPEN_NOTICE, OFFICIAL_MARKDOWN_UPLOAD_NOTICE, OFFICIAL_PROVIDER_ID,
};
use markd_core_cloud::paths::CloudPaths;
use markd_core_cloud::worker::{CloudEvent, CloudHandle, CloudRequest, FolderLinkStatus};
use markd_core_cloud::{ConflictCopy, ConflictPolicy, SyncState};
use markd_core_media::workspace::{Config, clamp_cloud_doc_sync_interval_secs};

use serde::{Deserialize, Serialize};

use crate::local_sync::{AutoUploadJob, LocalDocRegistry, PendingLocalUpload};
use crate::store;

/// 官方云盘登录态（由主应用的账号模块注入）。
#[derive(Clone, Debug)]
pub struct OfficialAuth {
    pub base_url: String,
    pub token: String,
    pub account_id: String,
    pub device_name: String,
}

/// 标签页小云按钮的上传状态（驱动云朵变绿动画与提示）。
#[derive(Clone, Debug)]
pub enum TabUploadState {
    /// 上传中（云朵呼吸闪烁）；记录发起上传时文档的修订号。
    Uploading { rev: u64 },
    /// 上传成功且本地与云端对齐：`rev` 为上传时的文档修订号，编辑后修订号变化即不再对齐；
    /// `animate` 区分刚上传成功的动效与打开时恢复的静态绿色状态。
    Done {
        at: std::time::Instant,
        rev: u64,
        animate: bool,
    },
    /// 上传失败：保留错误信息供悬停查看。
    Failed { at: std::time::Instant, message: String },
}

/// 主应用需要响应的事件（`poll` 的返回值）。
#[derive(Clone, Debug)]
pub enum CloudUiEvent {
    /// 秒开完成：把该本地工作副本路径交给主应用打开成标签页。
    OpenRequested { path: PathBuf, file_id: String, from_cache: bool },
    /// 同步完成（用于 toast / 状态栏刷新）。
    Synced {
        provider_id: String,
        uploaded: usize,
        applied: usize,
        conflicts: Vec<ConflictCopy>,
        errors: Vec<String>,
    },
    /// 后台出错（页面顶部红条 + toast）。
    Error { op: String, message: String },
    /// 官方云盘鉴权失败（access token 过期）：主应用据此静默续期并重试，不弹红色错误条。
    AuthExpired { op: String, message: String },
    /// 某个下载任务完成（「下载到…」复制到了目标路径）。
    Downloaded { file_id: String, path: PathBuf },
    /// 标签页小云上传完成（主应用据此弹提示）。
    DocUploaded { tab_uid: u64, name: String, ok: bool, message: Option<String> },
    /// 本地文档的静默自动同步完成（主应用据此把对应标签页云朵标为已对齐）。
    AutoSynced { local_path: String, hash: String },
    /// 设置页「初始化用户目录」完成（成功 / 失败，主应用转交给设置面板弹轻弹窗）。
    WorkspaceInit { provider_id: String, ok: bool, message: Option<String> },
}

/// 云盘内部剪贴板：右键「复制」后暂存，空白处右键「粘贴」复制到当前目录。
#[derive(Clone, Debug)]
pub struct ClipboardEntry {
    pub provider_id: String,
    pub file_id: String,
    pub name: String,
    pub is_dir: bool,
}

/// 移动到 / 复制到 对话框模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferMode {
    Move,
    Copy,
}

/// 「移动到 / 复制到」选择目标文件夹对话框。
#[derive(Clone, Debug)]
pub struct TransferDialog {
    pub mode: TransferMode,
    pub file_id: String,
    pub name: String,
    pub is_dir: bool,
    /// 源条目相对云盘根的逻辑路径（用于过滤文件夹自身与子孙）。
    pub source_rel: String,
    /// 当前选中的目标目录（"" 表示根目录）。
    pub target: String,
}

/// 删除确认对话框。
#[derive(Clone, Debug)]
pub struct DeleteDialog {
    pub file_id: String,
    pub name: String,
    pub is_dir: bool,
}

/// 标签编辑对话框。
#[derive(Clone, Debug)]
pub struct TagDialog {
    pub file_id: String,
    pub name: String,
    pub draft: String,
}

/// 条目右键菜单状态（记录点击的条目与弹出位置）。
#[derive(Clone, Debug)]
pub struct ItemMenuState {
    pub file_id: String,
    pub name: String,
    pub is_dir: bool,
    pub rel: String,
    /// 当前云端版本号（供预览 / 导出 / 历史版本读取）。
    pub rev: i64,
    pub pos: egui::Pos2,
}

/// 「输出转换」的导出格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Html,
    Txt,
}

impl ExportFormat {
    pub fn ext(self) -> &'static str {
        match self {
            ExportFormat::Html => "html",
            ExportFormat::Txt => "txt",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Html => "HTML",
            ExportFormat::Txt => "纯文本",
        }
    }
}

/// 正在等待内容返回的导出任务。
#[derive(Clone, Debug)]
struct PendingExport {
    file_id: String,
    rev: i64,
    name: String,
    format: ExportFormat,
    dst: PathBuf,
}

/// 历史版本列表对话框。
#[derive(Clone, Debug)]
pub struct HistoryDialog {
    pub file_id: String,
    pub name: String,
    pub versions: Vec<VersionEntry>,
    pub loading: bool,
    pub error: Option<String>,
}

/// 云盘首页「快捷访问」条目（仅为本地记录，不写入云端）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShortcutEntry {
    pub provider_id: String,
    pub file_id: String,
    pub name: String,
    pub is_dir: bool,
    pub rel: String,
}

/// 当前页内的小编辑态。
#[derive(Clone, Debug, Default)]
pub struct InlineEdit {
    /// 新建文件夹输入框是否展开及其内容。
    pub new_folder: Option<String>,
    /// 新建文件夹行刚打开：下一帧自动聚焦并全选默认名称。
    pub new_folder_fresh: bool,
    /// 新建文件输入框是否展开及其内容。
    pub new_file: Option<String>,
    /// 新建文件行刚打开：下一帧自动聚焦并全选默认名称。
    pub new_file_fresh: bool,
    /// 正在重命名的条目：(file_id, 输入内容)。
    pub rename: Option<(String, String)>,
    /// 正在确认删除的条目。
    pub delete_confirm: Option<String>,
    /// 页面内搜索关键字。
    pub search: String,
}

pub struct CloudUiState {
    paths: CloudPaths,
    device_id: String,
    pub handle: Option<CloudHandle>,
    /// 已注册给后台线程（engine 就绪）的提供方 id。
    registered: Vec<String>,
    /// 自定义云盘配置与明文凭证（从 providers.json 加载）。
    pub providers: Vec<(ProviderConfig, String)>,
    /// 当前激活的云盘 id（空串等价于 official）。
    pub active: String,
    /// 官方云盘登录态；`None` 表示未登录（官方云盘不可用，自定义云盘不受影响）。
    pub official: Option<OfficialAuth>,
    official_registered: Option<String>,

    /// 当前目录（逻辑路径，根为 ""）。
    pub cwd: String,
    /// 列表空白处右键菜单的屏幕坐标（`None` 表示未打开）。
    pub blank_menu: Option<egui::Pos2>,
    /// 条目右键菜单。
    pub item_menu: Option<ItemMenuState>,
    /// 云盘内部剪贴板（复制 / 粘贴）。
    pub cloud_clipboard: Option<ClipboardEntry>,
    /// 移动到 / 复制到的目标文件夹列表。
    pub folder_choices: Vec<String>,
    pub folder_choices_loading: bool,
    /// 移动到 / 复制到 对话框。
    pub transfer_dialog: Option<TransferDialog>,
    /// 删除确认对话框。
    pub delete_dialog: Option<DeleteDialog>,
    /// 标签编辑对话框与本地标签存储（file_id → 标签）。
    pub tag_dialog: Option<TagDialog>,
    pub file_tags: HashMap<String, Vec<String>>,
    /// 新建文件后待自动打开：(parent, name)。
    pending_open_new: Option<(String, String)>,
    /// 云端列表（当前 cwd 下，含目录与文件）。
    pub files: Vec<CloudFileMeta>,
    /// 每个提供方是否已初始化用户云目录。
    pub workspace: HashMap<String, WorkspaceState>,
    /// 初始化请求正在路上。
    pub initializing: bool,
    /// 列表刷新中。
    pub listing: bool,
    /// 顶部刷新按钮的旋转动画起始时刻（点击刷新时写入，约 0.8s 播完）。
    refresh_spin_start: Option<std::time::Instant>,
    /// 点击刷新后等待新列表返回；`Listed` 到达时开始列表淡入。
    refresh_reveal_pending: bool,
    /// 刷新完成后的列表淡入起始时刻（只对刷新按钮触发的那次刷新播放）。
    list_reveal_start: Option<std::time::Instant>,
    /// 同步中（已发 SyncNow 尚未收到 Synced）。
    pub syncing: bool,
    /// 同步状态（待上传/待下载）。
    pub sync_state: SyncState,
    /// 官方云盘配额。
    pub quota: Option<Quota>,
    /// 下载进度（file_id → (已下载, 总量)）。
    pub progress: HashMap<String, (u64, Option<u64>)>,
    /// 秒开占位（file_id → 元数据），正在拉首段的文件。
    pub pending_open: HashMap<String, CloudFileMeta>,
    /// 最近一次错误（页面顶部展示，可关闭）。
    pub last_error: Option<String>,
    /// 最近一次成功提示（「已同步：上传 1，应用 2」）。
    pub last_notice: Option<String>,
    /// 本地已有工作副本的条目（离线可用）：file_id 集合。
    pub cached_ids: std::collections::HashSet<String>,
    /// 页内编辑态。
    pub inline: InlineEdit,
    /// 主应用排队的「下载到…」目标目录（file_id → 目录）；该文件 Opened 后复制。
    download_targets: HashMap<String, PathBuf>,
    /// 待上传的本机文件路径（后台读取并保存到云端，避免 UI 线程读大文件）。
    pub uploading: usize,
    /// 版本历史查看（file_id → 已下载的内容）。
    pub version_preview: Option<(String, i64, String)>,
    /// 版本预览窗口标题（`None` 时显示「历史版本 rN」）。
    pub preview_title: Option<String>,
    /// 历史版本列表对话框。
    pub history_dialog: Option<HistoryDialog>,
    /// 等待内容返回的导出任务。
    pending_export: Option<PendingExport>,
    /// 云盘快捷访问（本地持久化 shortcuts.json）。
    pub shortcuts: Vec<ShortcutEntry>,
    /// 页面上刚选了新的当前云盘（等主应用取走后调用 `set_active` 写回配置）。
    pub active_pending: Option<String>,
    /// 上一次与 store 同步时的 providers.json 修改时间。
    store_stamp: Option<std::time::SystemTime>,

    // ── 云功能设置（文档云同步 / 同步文件夹）──
    /// 首页「云功能设置」弹窗是否打开。
    pub folder_panel_open: bool,
    /// 全部「同步文件夹」关联及运行状态（由后台线程推送）。
    pub folder_links: Vec<FolderLinkStatus>,
    /// 「同步文件夹」区块是否展开。
    pub folder_section_open: bool,
    /// 新增关联表单：选择的云盘 / 云端目录 / 本地文件夹。
    pub folder_draft_provider: String,
    pub folder_draft_cloud: String,
    pub folder_draft_local: String,
    /// 正在确认「解除关联」的链接 id。
    pub folder_confirm_remove: Option<String>,
    /// 界面上的「文档云同步」开关与自动同步（与 Config 对齐；改开关后由主应用写回配置）。
    pub doc_sync_enabled: bool,
    pub doc_auto_sync: bool,
    /// 本地文档自动云同步间隔（秒）。
    pub doc_sync_interval_secs: u64,
    /// 冲突策略字符串（"copy" / "cloud" / "local"）。
    pub conflict_policy: String,
    /// 文档云同步开关 / 间隔待主应用写回配置：(enabled, auto_sync, interval_secs)。
    prefs_pending: Option<(bool, bool, u64)>,
    /// 已发给后台线程的同步偏好。
    prefs_sent: Option<(bool, bool, ConflictPolicy)>,
    /// 本地文档自动云同步登记表（`~/.markd/cloud/local_docs.json`）。
    local_docs: LocalDocRegistry,
    /// 已发出、等待 `DocUploaded` 回传的本地文档上传：`(本地路径, tag)` → 内容哈希 / 目标。
    pending_local_uploads: HashMap<(String, u64), PendingLocalUpload>,
    /// 上一次扫描本地文档的时间（毫秒时间戳；0 表示下一帧立即扫描）。
    local_sync_last_scan_ms: i64,
    /// 上一次看到的各链接同步时间，用来判断是否完成了新一轮同步。
    folder_seen_sync: HashMap<String, i64>,
    /// 标签页小云按钮的上传状态（按标签页 uid 索引）。
    pub tab_upload: HashMap<u64, TabUploadState>,
}

/// 静默自动上传使用的保留 tag（标签页 uid 从 1 开始，不会冲突）。
const AUTO_UPLOAD_TAG: u64 = 0;

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn parse_conflict_policy(s: &str) -> ConflictPolicy {
    match s {
        "cloud" => ConflictPolicy::CloudWins,
        "local" => ConflictPolicy::LocalWins,
        _ => ConflictPolicy::ConflictCopy,
    }
}

impl CloudUiState {
    pub fn new(cfg: &Config) -> Self {
        Self::new_with_paths(cfg, CloudPaths::default_paths())
    }

    fn new_with_paths(cfg: &Config, paths: CloudPaths) -> Self {
        let device_id = store::device_id(&paths);
        let (pf, providers) = store::load(&paths);
        let active = if !cfg.cloud_active_provider.is_empty() {
            cfg.cloud_active_provider.clone()
        } else {
            pf.active.clone()
        };
        let store_stamp = std::fs::metadata(paths.providers_file()).and_then(|m| m.modified()).ok();
        let file_tags: HashMap<String, Vec<String>> = std::fs::read_to_string(paths.root().join("tags.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let shortcuts: Vec<ShortcutEntry> = std::fs::read_to_string(paths.root().join("shortcuts.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let local_docs = LocalDocRegistry::load(paths.root().join("local_docs.json"));
        let mut me = Self {
            paths,
            device_id,
            handle: None,
            registered: Vec::new(),
            providers,
            active,
            official: None,
            official_registered: None,
            cwd: String::new(),
            blank_menu: None,
            item_menu: None,
            cloud_clipboard: None,
            folder_choices: Vec::new(),
            folder_choices_loading: false,
            transfer_dialog: None,
            delete_dialog: None,
            tag_dialog: None,
            file_tags,
            pending_open_new: None,
            files: Vec::new(),
            workspace: HashMap::new(),
            initializing: false,
            listing: false,
            refresh_spin_start: None,
            refresh_reveal_pending: false,
            list_reveal_start: None,
            syncing: false,
            sync_state: SyncState::default(),
            quota: None,
            progress: HashMap::new(),
            pending_open: HashMap::new(),
            last_error: None,
            last_notice: None,
            cached_ids: Default::default(),
            inline: InlineEdit::default(),
            download_targets: HashMap::new(),
            uploading: 0,
            version_preview: None,
            preview_title: None,
            history_dialog: None,
            pending_export: None,
            shortcuts,
            active_pending: None,
            store_stamp,
            folder_panel_open: false,
            folder_links: Vec::new(),
            folder_section_open: true,
            folder_draft_provider: String::new(),
            folder_draft_cloud: String::new(),
            folder_draft_local: String::new(),
            folder_confirm_remove: None,
            doc_sync_enabled: cfg.cloud_sync_enabled,
            doc_auto_sync: cfg.cloud_auto_sync,
            doc_sync_interval_secs: clamp_cloud_doc_sync_interval_secs(cfg.cloud_doc_sync_interval_secs),
            conflict_policy: cfg.cloud_conflict_policy.clone(),
            prefs_pending: None,
            prefs_sent: None,
            local_docs,
            pending_local_uploads: HashMap::new(),
            local_sync_last_scan_ms: 0,
            folder_seen_sync: HashMap::new(),
            tab_upload: HashMap::new(),
        };
        // 后台线程惰性启动：第一次 `send` 时才 spawn（测试 / 仅浏览首页不产生线程与磁盘写入）
        let _ = &mut me;
        me
    }

    /// 页面选择了新的当前云盘：主应用取走并调用 `set_active`。
    pub fn take_active_pending(&mut self) -> Option<String> {
        self.active_pending.take()
    }

    pub fn paths(&self) -> &CloudPaths {
        &self.paths
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    /// 当前生效的提供方 id（空串归一为 `official`）。
    pub fn active_id(&self) -> &str {
        if self.active.is_empty() {
            markd_core_cloud::model::OFFICIAL_PROVIDER_ID
        } else {
            &self.active
        }
    }

    pub fn is_official_active(&self) -> bool {
        self.active_id() == markd_core_cloud::model::OFFICIAL_PROVIDER_ID
    }

    /// 当前云盘的显示名。
    pub fn active_name(&self) -> String {
        if self.is_official_active() {
            return "Markd 官方云盘".to_string();
        }
        self.providers
            .iter()
            .find(|(c, _)| c.id == self.active_id())
            .map(|(c, _)| c.name.clone())
            .unwrap_or_else(|| "未知云盘".to_string())
    }

    /// 惰性启动后台线程；之后每帧 `poll` 驱动。
    pub fn ensure_handle(&mut self) {
        if self.handle.is_some() {
            return;
        }
        store::persist_device_id(&self.paths, &self.device_id);
        match CloudHandle::spawn(self.paths.clone()) {
            Ok(h) => {
                self.handle = Some(h);
                self.push_prefs_to_worker();
                self.send(CloudRequest::FolderList);
            }
            Err(e) => self.last_error = Some(format!("启动云盘后台线程失败：{e}")),
        }
    }

    /// 把界面上的同步偏好发给后台线程（未变化不重发）。
    fn push_prefs_to_worker(&mut self) {
        let Some(h) = &self.handle else { return };
        let want = (
            self.doc_sync_enabled,
            self.doc_auto_sync,
            parse_conflict_policy(&self.conflict_policy),
        );
        if self.prefs_sent == Some(want) {
            return;
        }
        if h.send(CloudRequest::SetSyncPrefs {
            sync_enabled: want.0,
            auto_sync: want.1,
            conflict_policy: want.2,
        })
        .is_ok()
        {
            self.prefs_sent = Some(want);
        }
    }

    /// 「文档云同步」开关（界面切换后调用）。
    pub fn set_doc_sync(&mut self, enabled: bool) {
        if self.doc_sync_enabled == enabled {
            return;
        }
        self.doc_sync_enabled = enabled;
        // 重新开启时下一帧立即检查一遍本地文档（文档未改动则不会重复上传）。
        if enabled {
            self.local_sync_last_scan_ms = 0;
        }
        self.prefs_pending = Some((enabled, self.doc_auto_sync, self.doc_sync_interval_secs));
        self.push_prefs_to_worker();
    }

    /// 本地文档自动云同步间隔（界面选择后调用）。
    pub fn set_doc_sync_interval(&mut self, secs: u64) {
        let secs = clamp_cloud_doc_sync_interval_secs(secs);
        if self.doc_sync_interval_secs == secs {
            return;
        }
        self.doc_sync_interval_secs = secs;
        self.local_sync_last_scan_ms = 0;
        self.prefs_pending = Some((self.doc_sync_enabled, self.doc_auto_sync, secs));
        self.push_prefs_to_worker();
    }

    /// 主应用取走待写回配置的文档同步设置：(sync_enabled, auto_sync, interval_secs)。
    pub fn take_doc_sync_prefs(&mut self) -> Option<(bool, bool, u64)> {
        self.prefs_pending.take()
    }

    // ── 本地文档自动云同步 ────────────────────────────────────────────

    /// 登记一个本地文档（Markd 打开或保存它时调用），供周期自动上传。
    ///
    /// 云盘工作副本（`~/.markd/cloud/files/...`）由同步引擎按 file_id 自动同步，
    /// 已纳入「同步文件夹」的本地路径由文件夹同步负责，这里都跳过，避免重复上传。
    pub fn observe_local_doc(&mut self, path: &Path) {
        if self.file_id_for_path(path).is_some() {
            return;
        }
        let in_link = |link: &markd_core_cloud::folder_sync::FolderLink| {
            link.enabled && !link.local_root.is_empty() && path.starts_with(Path::new(&link.local_root))
        };
        if self.folder_links.iter().any(|l| in_link(&l.link))
            || markd_core_cloud::folder_sync::load_links(&self.paths).iter().any(in_link)
        {
            return;
        }
        if self.local_docs.observe(path) {
            self.local_docs.save();
            // 新登记的文档下一帧就检查一次（首次打开后即静默上云，无需等满一个周期）。
            self.local_sync_last_scan_ms = 0;
        }
    }

    /// 手动上传前检查当前云盘是否就绪；返回可展示给用户的阻止原因。
    pub fn upload_block_reason(&self) -> Option<&'static str> {
        if self.is_official_active() && self.official.is_none() {
            return Some("请先登录 Markd 账号后再上传");
        }
        if !matches!(
            self.workspace.get(self.active_id()),
            Some(WorkspaceState::Ready(_))
        ) {
            return Some("云盘尚未就绪，请先完成初始化");
        }
        None
    }

    /// 当前云盘是否已经可以上传本地文档（官方云盘需要已注入登录态；自定义云盘需要已注册）。
    fn local_upload_provider_ready(&self) -> bool {
        if self.is_official_active() {
            self.official.is_some()
        } else {
            self.providers.iter().any(|(c, _)| c.id == self.active_id())
        }
    }

    /// 周期调度本地文档自动上传；返回距离下一次检查的建议重绘等待时间。
    ///
    /// 由主应用每帧在 `poll` 之后调用（`now_ms` 使用墙上时钟毫秒时间戳）。
    /// 自动上传用保留 `tag == 0`，后台回包后只更新映射、不弹提示、不播放标签页动画。
    pub fn tick_local_doc_auto_sync(&mut self, now_ms: i64) -> Option<std::time::Duration> {
        if !self.doc_sync_enabled || !self.doc_auto_sync {
            return None;
        }
        let interval = clamp_cloud_doc_sync_interval_secs(self.doc_sync_interval_secs);
        let interval_ms = interval as i64 * 1000;
        // 还没有登记本地文档时只按周期空转即可；有文档要同步但云盘尚未就绪时放慢重试，
        // 等登录 / 云盘初始化完成后自动接上，不抢在未就绪时反复报错。
        if self.local_docs.has_entries() && !self.local_upload_provider_ready() {
            return Some(std::time::Duration::from_secs(15));
        }
        let due = self.local_sync_last_scan_ms <= 0 || now_ms.saturating_sub(self.local_sync_last_scan_ms) >= interval_ms;
        if due {
            self.local_sync_last_scan_ms = now_ms;
            let jobs: Vec<AutoUploadJob> =
                self.local_docs.collect_due(self.active_id(), &self.pending_local_uploads);
            for job in jobs {
                self.pending_local_uploads.insert(
                    (job.local_path.clone(), AUTO_UPLOAD_TAG),
                    PendingLocalUpload {
                        hash: job.hash.clone(),
                        parent: job.parent.clone(),
                        name: job.name.clone(),
                        stale_disk_hash: None,
                    },
                );
                self.send(CloudRequest::UploadDoc {
                    provider_id: job.provider_id,
                    parent: job.parent,
                    name: job.name,
                    data: job.data,
                    tag: AUTO_UPLOAD_TAG,
                    file_id: job.file_id,
                    local_path: Some(job.local_path),
                });
            }
        }
        let elapsed = now_ms.saturating_sub(self.local_sync_last_scan_ms).max(0);
        let remain = (interval_ms - elapsed).max(0) as u64;
        Some(std::time::Duration::from_millis(remain))
    }

    // ── 同步文件夹请求 ────────────────────────────────────────────────

    pub fn folder_add(&mut self, provider_id: String, cloud_root: String, local_root: String) {
        self.last_error = None;
        self.send(CloudRequest::FolderAdd {
            provider_id,
            cloud_root,
            local_root,
        });
    }

    /// 刷新同步文件夹列表（同时确保后台线程已启动）。
    pub fn folder_refresh(&mut self) {
        self.ensure_handle();
        self.send(CloudRequest::FolderList);
    }

    pub fn folder_remove(&mut self, link_id: &str) {
        self.folder_confirm_remove = None;
        self.send(CloudRequest::FolderRemove {
            link_id: link_id.to_string(),
        });
    }

    pub fn folder_set_enabled(&mut self, link_id: &str, enabled: bool) {
        self.send(CloudRequest::FolderSetEnabled {
            link_id: link_id.to_string(),
            enabled,
        });
    }

    pub fn folder_sync_now(&mut self, link_id: &str) {
        self.send(CloudRequest::FolderSyncNow {
            link_id: link_id.to_string(),
        });
    }

    /// 标签页小云按钮：把文档内容上传到云盘，结果以 `DocUploaded` 事件回传。
    ///
    /// `source` 为 `Some((provider_id, file_id))` 表示文档来自云盘工作副本（从云端打开的）：
    /// 此时上传是「更新原文件」（云端 `rev+1`），而不是在当前目录按同名新建；否则上传为当前
    /// 云盘下的文件（同名则覆盖更新）。
    ///
    /// `local_path` 为 `Some` 表示上传的是本地文档：若此前自动同步 / 手动上传过，会优先更新
    /// 已映射的云端文件（保留 `file_id` 与中文名，不因当前云盘目录不同而新建一份）；上传成功后
    /// 回填映射，后续周期自动同步继续更新同一份文件。手动上传不受周期限制，立即发出请求。
    pub fn upload_document(
        &mut self,
        tab_uid: u64,
        name: String,
        data: Vec<u8>,
        source: Option<(String, String)>,
        local_path: Option<String>,
        doc_rev: u64,
    ) {
        self.ensure_handle();
        self.tab_upload.insert(tab_uid, TabUploadState::Uploading { rev: doc_rev });
        let provider_id = self.active_id().to_string();
        let mut parent = self.cwd.clone();
        let mut file_id = None;
        let mut target_provider = provider_id.clone();
        let local_target = local_path.is_some() && source.is_none();
        match source {
            Some((pid, fid)) => {
                target_provider = pid.clone();
                parent = if pid == self.active_id() { self.cwd.clone() } else { String::new() };
                file_id = Some(fid);
            }
            None => {
                if let Some(lp) = local_path.as_deref() {
                    if let Some(entry) = self.local_docs.mapping(Path::new(lp)) {
                        if entry.provider_id.is_empty() {
                            // 尚未上云：沿用旧行为，上传到当前云盘目录
                        } else if entry.provider_id == provider_id {
                            // 沿用上次成功上传的云端目录 / file_id（可能是手动上传时选的子目录）
                            parent = entry.cloud_parent.clone();
                            file_id = entry.file_id.clone();
                        } else {
                            // 当前云盘已切换：旧云盘的 file_id 不能复用，上传到新云盘根目录
                            parent = String::new();
                        }
                    }
                }
            }
        }
        if let (Some(lp), true) = (local_path.as_deref(), local_target) {
            let uploaded_hash = markd_core_cloud::paths::sha256_hex(&data);
            // 手动上传的是编辑器内存内容：若和磁盘旧内容不同，记下旧哈希，防止周期同步把旧版本覆盖回云端。
            let stale_disk_hash = std::fs::read(lp)
                .ok()
                .map(|d| markd_core_cloud::paths::sha256_hex(&d))
                .filter(|h| h != &uploaded_hash);
            self.pending_local_uploads.insert(
                (lp.to_string(), tab_uid),
                PendingLocalUpload {
                    hash: uploaded_hash,
                    parent: parent.clone(),
                    name: name.clone(),
                    stale_disk_hash,
                },
            );
        }
        self.send(CloudRequest::UploadDoc {
            provider_id: target_provider,
            parent,
            name,
            data,
            tag: tab_uid,
            file_id,
            local_path: if local_target { local_path } else { None },
        });
    }

    /// 某个标签页小云按钮的当前状态（结合当前文档修订号）：上传成功后文档被编辑过，
    /// 本地内容已经和云端不一致，不再返回对齐状态，云朵恢复默认色。
    pub fn tab_upload_state_for(&self, tab_uid: u64, doc_rev: u64) -> Option<TabUploadState> {
        match self.tab_upload.get(&tab_uid) {
            Some(TabUploadState::Done { rev, .. }) if *rev != doc_rev => None,
            Some(st) => Some(st.clone()),
            None => None,
        }
    }

    /// 把标签页标记为「本地与云端已对齐」（手动上传 / 自动同步 / 保存后同步成功时调用）。
    pub fn mark_tab_aligned(&mut self, tab_uid: u64, doc_rev: u64, animate: bool) {
        if matches!(self.tab_upload.get(&tab_uid), Some(TabUploadState::Done { rev, .. }) if *rev == doc_rev) {
            return;
        }
        self.tab_upload.insert(
            tab_uid,
            TabUploadState::Done {
                at: std::time::Instant::now(),
                rev: doc_rev,
                animate,
            },
        );
    }

    /// 内容哈希与刚完成的自动上传一致时，把标签页标为已对齐（开启细微变绿动效）。
    pub fn mark_tab_aligned_if_hash(
        &mut self,
        tab_uid: u64,
        doc_rev: u64,
        content: &[u8],
        expected_hash: &str,
        animate: bool,
    ) -> bool {
        if markd_core_cloud::paths::sha256_hex(content) != expected_hash {
            return false;
        }
        self.mark_tab_aligned(tab_uid, doc_rev, animate);
        true
    }

    /// 按磁盘文件内容判断对齐：标签页未修改时，磁盘内容就是本地文件版本，
    /// 可兼容解析器对换行符等做的归一化差异。
    pub fn mark_tab_aligned_if_file_hash(
        &mut self,
        tab_uid: u64,
        doc_rev: u64,
        local_path: &Path,
        expected_hash: &str,
        animate: bool,
    ) -> bool {
        let Ok(data) = std::fs::read(local_path) else {
            return false;
        };
        self.mark_tab_aligned_if_hash(tab_uid, doc_rev, &data, expected_hash, animate)
    }

    /// 打开本地文档时，如果磁盘内容正好等于上次成功上传到当前云盘的内容，直接恢复绿色对齐态。
    pub fn align_tab_with_saved_local_doc(
        &mut self,
        tab_uid: u64,
        local_path: &Path,
        doc_rev: u64,
        content: &[u8],
    ) -> bool {
        let Some(entry) = self.local_docs.mapping(local_path) else {
            return false;
        };
        if entry.provider_id != self.active_id() || entry.last_hash.is_empty() {
            return false;
        }
        let content_matches = markd_core_cloud::paths::sha256_hex(content) == entry.last_hash;
        let disk_matches = !content_matches
            && std::fs::read(local_path)
                .map(|d| markd_core_cloud::paths::sha256_hex(&d) == entry.last_hash)
                .unwrap_or(false);
        if !content_matches && !disk_matches {
            return false;
        }
        self.mark_tab_aligned(tab_uid, doc_rev, false);
        true
    }

    /// 清理失败状态（约 5 秒）；成功对齐状态一直保留，直到文档修订号变化或重新上传覆盖。
    pub fn prune_tab_uploads(&mut self) {
        let now = std::time::Instant::now();
        self.tab_upload.retain(|_, st| match st {
            TabUploadState::Uploading { .. } => true,
            TabUploadState::Done { .. } => true,
            TabUploadState::Failed { at, .. } => now.duration_since(*at).as_secs_f32() < 5.0,
        });
    }

    /// 是否有标签页云朵需要播放动画（上传中 / 刚成功 / 刚失败）——决定是否请求持续重绘。
    pub fn tab_upload_animating(&self) -> bool {
        let now = std::time::Instant::now();
        self.tab_upload.values().any(|st| match st {
            TabUploadState::Uploading { .. } => true,
            TabUploadState::Done { at, animate, .. } => {
                *animate && now.duration_since(*at).as_secs_f32() < 0.65
            }
            TabUploadState::Failed { at, .. } => now.duration_since(*at).as_secs_f32() < 5.0,
        })
    }

    /// 某个云盘提供方的显示名（供同步文件夹列表展示）。
    pub fn provider_label(&self, provider_id: &str) -> String {
        if provider_id == markd_core_cloud::model::OFFICIAL_PROVIDER_ID {
            "Markd 官方云盘".to_string()
        } else {
            self.providers
                .iter()
                .find(|(c, _)| c.id == provider_id)
                .map(|(c, _)| c.name.clone())
                .unwrap_or_else(|| "已移除的云盘".to_string())
        }
    }

    /// 供主应用转发其它模块（设置页）产生的请求。
    pub fn send_request(&mut self, req: CloudRequest) {
        self.send(req);
    }

    /// 把配置里当前云盘与界面状态对齐（设置页改了「当前云盘」后调用）。
    pub fn sync_from_config(&mut self, cfg: &mut Config) {
        // 同步偏好（文档云同步 / 自动同步 / 冲突策略）在设置页可能被改动：以配置为准；
        // 首页开关已由主应用在调用本函数之前写回配置，所以这里不会把刚切换的状态冲掉。
        if self.prefs_pending.is_none() {
            self.doc_sync_enabled = cfg.cloud_sync_enabled;
            self.doc_auto_sync = cfg.cloud_auto_sync;
            self.doc_sync_interval_secs = clamp_cloud_doc_sync_interval_secs(cfg.cloud_doc_sync_interval_secs);
            self.conflict_policy = cfg.cloud_conflict_policy.clone();
            self.push_prefs_to_worker();
        }
        let want = if cfg.cloud_active_provider.is_empty() {
            "official".to_string()
        } else {
            cfg.cloud_active_provider.clone()
        };
        if want != self.active_id() {
            self.active = if want == "official" { String::new() } else { want };
            self.cwd.clear();
            self.files.clear();
            self.refresh();
        }
    }

    fn send(&mut self, req: CloudRequest) {
        self.ensure_handle();
        if let Some(h) = &self.handle {
            if let Err(e) = h.send(req) {
                self.last_error = Some(format!("云盘后台线程不可用：{e}"));
            }
        }
    }

    /// 注入官方云盘登录态（账号登录 / 刷新 token 后调用；重复调用无副作用）。
    pub fn set_official_auth(&mut self, auth: Option<OfficialAuth>) {
        match auth {
            None => {
                self.official = None;
                self.official_registered = None;
            }
            Some(a) => {
                let key = format!("{}|{}|{}", a.base_url, a.token, a.device_name);
                if self.official_registered.as_deref() != Some(key.as_str()) {
                    self.send(CloudRequest::RegisterOfficial {
                        base_url: a.base_url.clone(),
                        token: a.token.clone(),
                        device_id: self.device_id.clone(),
                        device_name: a.device_name.clone(),
                    });
                    self.official_registered = Some(key);
                    // 注册后立刻探测一次（未初始化则页面给出「初始化」引导）
                    self.workspace.remove("official");
                }
                self.official = Some(a);
            }
        }
    }

    /// 重新加载 providers.json 并把新出现的自定义云盘注册进后台线程。
    pub fn sync_providers_from_store(&mut self) {
        let stamp = std::fs::metadata(self.paths.providers_file()).and_then(|m| m.modified()).ok();
        if stamp == self.store_stamp && !self.providers.is_empty() {
            // 仍然确保每个提供方都注册过
        } else {
            let (_pf, list) = store::load(&self.paths);
            self.providers = list;
            self.store_stamp = stamp;
        }
        let providers = self.providers.clone();
        for (cfg, secret) in providers {
            if self.registered.iter().any(|id| id == &cfg.id) {
                continue;
            }
            self.send(CloudRequest::RegisterProvider {
                config: cfg.clone(),
                secret: secret.clone(),
            });
            self.registered.push(cfg.id.clone());
        }
    }

    /// 保存提供方列表到 providers.json（并让后台线程注册）。
    pub fn save_providers(&mut self) {
        let list: Vec<(ProviderConfig, String)> = self
            .providers
            .iter()
            .filter(|(c, _)| !c.is_official())
            .cloned()
            .collect();
        if let Err(e) = store::save(&self.paths, &self.active, &list) {
            self.last_error = Some(format!("保存云盘配置失败：{e}"));
        }
        self.store_stamp = std::fs::metadata(self.paths.providers_file()).and_then(|m| m.modified()).ok();
        let providers = self.providers.clone();
        for (cfg, secret) in providers {
            if self.registered.iter().any(|id| id == &cfg.id) {
                continue;
            }
            self.send(CloudRequest::RegisterProvider {
                config: cfg.clone(),
                secret,
            });
            self.registered.push(cfg.id.clone());
        }
    }

    /// 添加/更新一个自定义云盘；`secret` 为密码/密钥明文。
    pub fn upsert_provider(&mut self, config: ProviderConfig, secret: String) {
        let id = config.id.clone();
        if let Some(slot) = self.providers.iter_mut().find(|(c, _)| c.id == id) {
            *slot = (config, secret);
            // 配置变了：旧 engine 作废，等后台事件/下一次注册
            self.registered.retain(|x| x != &id);
        } else {
            self.providers.push((config, secret));
        }
        self.save_providers();
    }

    /// 删除本机配置（不删除云端文件）。
    pub fn remove_provider(&mut self, id: &str) {
        self.providers.retain(|(c, _)| c.id != id);
        self.registered.retain(|x| x != id);
        if self.active == id {
            self.active.clear();
        }
        self.save_providers();
    }

    /// 切换当前云盘。
    pub fn set_active(&mut self, id: &str, cfg: &mut Config) {
        let norm = if id == markd_core_cloud::model::OFFICIAL_PROVIDER_ID {
            String::new()
        } else {
            id.to_string()
        };
        if self.active == norm {
            return;
        }
        self.active = norm.clone();
        cfg.cloud_active_provider = norm;
        self.cwd.clear();
        self.files.clear();
        self.inline = InlineEdit::default();
        self.item_menu = None;
        self.blank_menu = None;
        self.transfer_dialog = None;
        self.delete_dialog = None;
        self.tag_dialog = None;
        self.history_dialog = None;
        self.workspace.clear();
        self.sync_state = SyncState::default();
        let list: Vec<(ProviderConfig, String)> = self
            .providers
            .iter()
            .filter(|(c, _)| !c.is_official())
            .cloned()
            .collect();
        let _ = store::save(&self.paths, &self.active, &list);
        self.refresh();
    }

    // ── 请求 ──────────────────────────────────────────────────────────

    /// 清除顶部鉴权失败红条（续期成功后调用）。
    pub fn clear_auth_error(&mut self) {
        if self.last_error.as_deref().is_some_and(is_auth_failure) {
            self.last_error = None;
        }
    }

    pub fn refresh(&mut self) {
        let pid = self.active_id().to_string();
        if pid.is_empty() {
            return;
        }
        self.listing = true;
        let prefix = self.cwd.clone();
        self.send(CloudRequest::ListRemote {
            provider_id: pid.clone(),
            prefix,
            recursive: false,
        });
        self.send(CloudRequest::ListLocal { provider_id: pid.clone() });
        self.send(CloudRequest::Status { provider_id: pid });
    }

    /// 顶部刷新按钮：重新拉取当前目录并播放刷新动效（旋转图标 + 列表淡入）。
    pub fn refresh_with_animation(&mut self) {
        if self.active_id().is_empty() {
            return;
        }
        self.refresh_spin_start = Some(std::time::Instant::now());
        self.refresh_reveal_pending = true;
        self.list_reveal_start = None;
        self.refresh();
    }

    /// 刷新图标当前旋转进度（0..1，线性时间）；不在动画期返回 `None`。
    pub fn refresh_spin_progress(&self) -> Option<f32> {
        const SPIN_SECS: f32 = 0.8;
        let elapsed = self.refresh_spin_start?.elapsed().as_secs_f32();
        if elapsed >= SPIN_SECS {
            return None;
        }
        Some((elapsed / SPIN_SECS).clamp(0.0, 1.0))
    }

    /// 刷新完成后列表的淡入透明度（0.35 → 1）；不在淡入期返回 1。
    pub fn list_reveal_opacity(&self) -> f32 {
        const REVEAL_SECS: f32 = 0.34;
        let Some(start) = self.list_reveal_start else {
            return 1.0;
        };
        let t = (start.elapsed().as_secs_f32() / REVEAL_SECS).clamp(0.0, 1.0);
        if t >= 1.0 {
            return 1.0;
        }
        // ease-out cubic：快速显出、尾部收缓，避免生硬闪烁。
        let e = 1.0 - (1.0 - t).powi(3);
        0.35 + 0.65 * e
    }

    /// 刷新图标旋转 / 列表淡入是否仍在播放（需要逐帧重绘）。
    pub fn refresh_animating(&self) -> bool {
        self.refresh_spin_progress().is_some() || self.list_reveal_opacity() < 1.0
    }

    pub fn enter_dir(&mut self, rel: String) {
        self.cwd = rel;
        self.inline = InlineEdit::default();
        self.item_menu = None;
        self.blank_menu = None;
        self.refresh();
    }

    pub fn go_up(&mut self) {
        let parent = match self.cwd.rsplit_once('/') {
            Some((p, _)) => p.to_string(),
            None => String::new(),
        };
        self.enter_dir(parent);
    }

    pub fn sync_now(&mut self) {
        let pid = self.active_id().to_string();
        self.syncing = true;
        self.last_notice = None;
        self.send(CloudRequest::SyncNow { provider_id: pid });
    }

    pub fn init_workspace(&mut self) {
        let pid = self.active_id().to_string();
        let account = if pid == "official" {
            self.official
                .as_ref()
                .map(|a| a.account_id.clone())
                .unwrap_or_else(|| "markd-user".to_string())
        } else {
            store::suggested_user_dir(&self.paths)
        };
        let device_name = hostname();
        self.initializing = true;
        self.send(CloudRequest::InitWorkspace {
            provider_id: pid,
            account_id: account,
            device_name,
        });
    }

    /// 秒开某个云端文件：命中本地缓存立即返回，否则首段优先下载。
    pub fn open_file(&mut self, file_id: &str) {
        // 编辑器只打开 Markdown：当前列表 / 快捷访问里能查到文件名时先在界面拦截并提示，
        // 避免发起无谓的下载；后台打开链路里还有同一道校验兜底。
        let name = self
            .files
            .iter()
            .find(|f| f.file_id == file_id)
            .map(|f| f.name.clone())
            .or_else(|| {
                self.shortcuts
                    .iter()
                    .find(|s| s.file_id == file_id && !s.is_dir)
                    .map(|s| s.name.clone())
            });
        if let Some(name) = name {
            if !is_markdown_name(&name) {
                self.last_error = None;
                self.last_notice = Some(MARKDOWN_ONLY_OPEN_NOTICE.to_string());
                return;
            }
        }
        let pid = self.active_id().to_string();
        self.last_error = None;
        self.send(CloudRequest::Open {
            provider_id: pid,
            file_id: file_id.to_string(),
        });
    }

    /// 「下载到…」：先把云端文件拉到本地缓存，完成后复制到 `dst_dir`。
    /// 下载不限制格式（自定义云盘可保存任意数据备份文件），也不会交给编辑器打开。
    pub fn download_to(&mut self, file_id: &str, dst_dir: PathBuf) {
        if let Some(meta) = self.files.iter().find(|f| f.file_id == file_id).cloned() {
            let target = dst_dir.join(&meta.name);
            self.download_targets.insert(file_id.to_string(), target);
            let pid = self.active_id().to_string();
            self.last_error = None;
            self.send(CloudRequest::Download {
                provider_id: pid,
                file_id: file_id.to_string(),
            });
        }
    }

    /// 把本机文件上传到当前目录（后台读文件，避免卡 UI）。
    pub fn upload_file(&mut self, path: PathBuf) {
        let pid = self.active_id().to_string();
        let parent = self.cwd.clone();
        let Some(name) = path.file_name().map(|s| s.to_string_lossy().to_string()) else {
            return;
        };
        // 官方云盘只接收 Markdown 文件；自定义云盘允许上传任意格式（含数据备份文件）。
        if pid == OFFICIAL_PROVIDER_ID && !is_markdown_name(&name) {
            self.last_error = None;
            self.last_notice = Some(OFFICIAL_MARKDOWN_UPLOAD_NOTICE.to_string());
            return;
        }
        let display = path.display().to_string();
        let Some(h) = self.handle.as_ref() else {
            self.last_error = Some("云盘后台线程不可用".into());
            return;
        };
        // 后台读取 + 发送请求
        let tx = h.sender();
        self.uploading += 1;
        std::thread::spawn(move || {
            match std::fs::read(&path) {
                Ok(data) => {
                    let _ = tx.send(CloudRequest::SaveNew {
                        provider_id: pid,
                        parent,
                        name,
                        data,
                    });
                }
                Err(e) => {
                    let _ = tx.send(CloudRequest::Status {
                        provider_id: String::new(),
                    });
                    eprintln!("[cloud] 读取待上传文件失败 {display}: {e}");
                }
            }
        });
    }

    /// 批量上传：目录递归（保留相对目录结构，逐级建目录再上传文件）。
    pub fn upload_dir(&mut self, dir: PathBuf) {
        let pid = self.active_id().to_string();
        let base = self.cwd.clone();
        let markdown_only = pid == OFFICIAL_PROVIDER_ID;
        if markdown_only {
            self.last_error = None;
            self.last_notice = Some("官方云盘仅支持上传 Markdown 文件，文件夹中的其他格式会自动跳过".into());
        }
        let Some(h) = self.handle.as_ref() else {
            return;
        };
        let tx = h.sender();
        self.uploading += 1;
        std::thread::spawn(move || {
            fn walk(
                tx: &std::sync::mpsc::Sender<CloudRequest>,
                pid: &str,
                base: &str,
                dir: &Path,
                rel_dir: &str,
                markdown_only: bool,
            ) {
                let Ok(rd) = std::fs::read_dir(dir) else { return };
                let mut entries: Vec<_> = rd.flatten().collect();
                entries.sort_by_key(|e| e.file_name());
                for e in entries {
                    let p = e.path();
                    let name = e.file_name().to_string_lossy().to_string();
                    if name.starts_with('.') {
                        continue;
                    }
                    let rel = if rel_dir.is_empty() {
                        name.clone()
                    } else {
                        format!("{rel_dir}/{name}")
                    };
                    if p.is_dir() {
                        let _ = tx.send(CloudRequest::Mkdir {
                            provider_id: pid.to_string(),
                            parent: join_rel(base, rel_dir),
                            name: name.clone(),
                        });
                        walk(tx, pid, base, &p, &rel, markdown_only);
                    } else if markdown_only && !is_markdown_name(&name) {
                        continue;
                    } else if let Ok(data) = std::fs::read(&p) {
                        let _ = tx.send(CloudRequest::SaveNew {
                            provider_id: pid.to_string(),
                            parent: join_rel(base, rel_dir),
                            name,
                            data,
                        });
                    }
                }
            }
            walk(&tx, &pid, &base, &dir, "", markdown_only);
            let _ = tx.send(CloudRequest::Status { provider_id: pid });
        });
    }

    /// 在当前目录新建一个空的 Markdown 文件；成功后自动打开成编辑器标签页。
    pub fn create_file(&mut self, name: String) {
        let pid = self.active_id().to_string();
        let parent = self.cwd.clone();
        self.inline.new_file = None;
        self.inline.new_file_fresh = false;
        self.pending_open_new = Some((parent.clone(), name.clone()));
        self.uploading += 1;
        self.send(CloudRequest::CreateFile {
            provider_id: pid,
            parent,
            name,
        });
    }

    /// 当前目录下某个名字对应的云盘逻辑路径。
    pub fn rel_in_cwd(&self, name: &str) -> String {
        if self.cwd.is_empty() {
            name.to_string()
        } else {
            format!("{}/{}", self.cwd, name)
        }
    }

    /// 右键「复制」：暂存到云盘内部剪贴板。
    pub fn copy_to_clipboard(&mut self, file_id: &str, name: &str, is_dir: bool) {
        self.cloud_clipboard = Some(ClipboardEntry {
            provider_id: self.active_id().to_string(),
            file_id: file_id.to_string(),
            name: name.to_string(),
            is_dir,
        });
        self.last_notice = Some(format!("已复制「{name}」，到目标文件夹空白处右键选择「粘贴」"));
    }

    /// 空白处右键「粘贴」：把剪贴板里的条目复制到当前目录。
    pub fn paste_clipboard(&mut self) {
        let Some(c) = self.cloud_clipboard.clone() else { return };
        if c.provider_id != self.active_id() {
            self.last_error = Some("暂不支持跨云盘粘贴".into());
            return;
        }
        let dest = self.cwd.clone();
        self.last_notice = Some(format!("正在复制「{}」到当前目录…", c.name));
        self.send(CloudRequest::CopyEntry {
            provider_id: c.provider_id,
            file_id: c.file_id,
            dest_parent: dest,
        });
    }

    /// 请求当前云盘的全部目录（供移动 / 复制到选择目标）。
    pub fn request_folders(&mut self) {
        self.folder_choices_loading = true;
        self.folder_choices.clear();
        let pid = self.active_id().to_string();
        self.send(CloudRequest::ListFolders { provider_id: pid });
    }

    /// 打开「移动到 / 复制到」对话框并开始加载目录列表。
    pub fn open_transfer_dialog(&mut self, mode: TransferMode, file_id: &str, name: &str, is_dir: bool) {
        let source_rel = self.rel_in_cwd(name);
        self.transfer_dialog = Some(TransferDialog {
            mode,
            file_id: file_id.to_string(),
            name: name.to_string(),
            is_dir,
            source_rel,
            target: String::new(),
        });
        self.request_folders();
    }

    /// 确认移动 / 复制到选定目录。
    pub fn confirm_transfer(&mut self, dest_parent: String) {
        let Some(d) = self.transfer_dialog.take() else { return };
        let pid = self.active_id().to_string();
        match d.mode {
            TransferMode::Move => {
                self.last_notice = Some(format!("正在移动「{}」…", d.name));
                self.send(CloudRequest::Rename {
                    provider_id: pid,
                    file_id: d.file_id,
                    parent: dest_parent,
                    name: d.name,
                });
            }
            TransferMode::Copy => {
                self.last_notice = Some(format!("正在复制「{}」…", d.name));
                self.send(CloudRequest::CopyEntry {
                    provider_id: pid,
                    file_id: d.file_id,
                    dest_parent,
                });
            }
        }
    }

    /// 批量下载到本地目录（目录递归，保留结构）。
    pub fn batch_download(&mut self, file_id: &str, dst_dir: std::path::PathBuf) {
        let pid = self.active_id().to_string();
        self.last_notice = Some("正在下载到本地…".into());
        self.send(CloudRequest::DownloadFolder {
            provider_id: pid,
            file_id: file_id.to_string(),
            dst_dir,
        });
    }

    /// 保存某个条目的标签（本地 `~/.markd/cloud/tags.json`，不写回云端）。
    pub fn save_tags(&mut self, file_id: &str, draft: &str) {
        let mut tags: Vec<String> = draft
            .split(|c: char| c.is_whitespace() || matches!(c, ',' | '，' | ';' | '；' | '#'))
            .map(|s| s.trim().trim_start_matches('#').to_string())
            .filter(|s| !s.is_empty())
            .collect();
        tags.sort();
        tags.dedup();
        if tags.is_empty() {
            self.file_tags.remove(file_id);
        } else {
            self.file_tags.insert(file_id.to_string(), tags.clone());
        }
        let path = self.paths.root().join("tags.json");
        let _ = std::fs::create_dir_all(self.paths.root());
        match serde_json::to_string_pretty(&self.file_tags) {
            Ok(json) => {
                if let Err(e) = std::fs::write(&path, json) {
                    self.last_error = Some(format!("保存标签失败：{e}"));
                    return;
                }
            }
            Err(e) => {
                self.last_error = Some(format!("保存标签失败：{e}"));
                return;
            }
        }
        self.last_notice = Some(if tags.is_empty() {
            "已清除标签".to_string()
        } else {
            format!("已保存标签：{}", tags.iter().map(|t| format!("#{t}")).collect::<Vec<_>>().join(" "))
        });
    }

    pub fn create_folder(&mut self, name: String) {
        let pid = self.active_id().to_string();
        let parent = self.cwd.clone();
        self.inline.new_folder = None;
        self.inline.new_folder_fresh = false;
        self.send(CloudRequest::Mkdir {
            provider_id: pid,
            parent,
            name,
        });
    }

    pub fn rename_entry(&mut self, file_id: &str, new_name: String) {
        let pid = self.active_id().to_string();
        let parent = self.cwd.clone();
        self.inline.rename = None;
        self.send(CloudRequest::Rename {
            provider_id: pid,
            file_id: file_id.to_string(),
            parent,
            name: new_name,
        });
    }

    pub fn delete_entry(&mut self, file_id: &str) {
        let pid = self.active_id().to_string();
        self.inline.delete_confirm = None;
        self.send(CloudRequest::Delete {
            provider_id: pid,
            file_id: file_id.to_string(),
        });
    }

    pub fn read_version(&mut self, file_id: &str, rev: i64) {
        let pid = self.active_id().to_string();
        self.send(CloudRequest::ReadVersion {
            provider_id: pid,
            file_id: file_id.to_string(),
            rev,
        });
    }

    /// 右键「预览」：读取当前版本内容并在弹窗中展示。
    pub fn preview_file(&mut self, file_id: &str, rev: i64, name: &str) {
        self.preview_title = Some(format!("预览：{name}"));
        self.read_version(file_id, rev);
    }

    /// 右键「输出转换」：读取当前版本内容后按格式写出到 `dst`。
    pub fn export_file(&mut self, file_id: &str, rev: i64, name: &str, format: ExportFormat, dst: PathBuf) {
        self.pending_export = Some(PendingExport {
            file_id: file_id.to_string(),
            rev,
            name: name.to_string(),
            format,
            dst,
        });
        let pid = self.active_id().to_string();
        self.send(CloudRequest::ReadVersion {
            provider_id: pid,
            file_id: file_id.to_string(),
            rev,
        });
    }

    /// 右键「历史版本」：打开版本列表并请求后台列出。
    pub fn open_history(&mut self, file_id: &str, name: &str) {
        self.history_dialog = Some(HistoryDialog {
            file_id: file_id.to_string(),
            name: name.to_string(),
            versions: Vec::new(),
            loading: true,
            error: None,
        });
        let pid = self.active_id().to_string();
        self.send(CloudRequest::ListVersions {
            provider_id: pid,
            file_id: file_id.to_string(),
        });
    }

    /// 添加云盘首页快捷访问（同一云盘内同名 file_id 去重）。
    pub fn add_shortcut(&mut self, file_id: &str, name: &str, is_dir: bool, rel: &str) {
        let pid = self.active_id().to_string();
        if self.shortcuts.iter().any(|s| s.provider_id == pid && s.file_id == file_id) {
            self.last_notice = Some(format!("「{name}」已在云盘快捷访问中"));
            return;
        }
        self.shortcuts.push(ShortcutEntry {
            provider_id: pid,
            file_id: file_id.to_string(),
            name: name.to_string(),
            is_dir,
            rel: rel.to_string(),
        });
        self.persist_shortcuts();
        self.last_notice = Some(format!("已添加快捷访问：{name}"));
    }

    pub fn remove_shortcut(&mut self, file_id: &str) {
        let pid = self.active_id().to_string();
        self.shortcuts.retain(|s| !(s.provider_id == pid && s.file_id == file_id));
        self.persist_shortcuts();
    }

    fn persist_shortcuts(&self) {
        let path = self.paths.root().join("shortcuts.json");
        let _ = std::fs::create_dir_all(self.paths.root());
        match serde_json::to_string_pretty(&self.shortcuts) {
            Ok(json) => {
                if let Err(e) = std::fs::write(&path, json) {
                    eprintln!("[cloud] 保存快捷访问失败：{e}");
                }
            }
            Err(e) => eprintln!("[cloud] 序列化快捷访问失败：{e}"),
        }
    }

    /// 编辑器保存了某个文件（若它是云盘工作副本且开启自动同步 → 上传）。
    pub fn notify_saved_path(&mut self, path: &Path, cfg: &Config) {
        if !cfg.cloud_sync_enabled || !cfg.cloud_auto_sync {
            return;
        }
        let Some((pid, file_id)) = self.file_id_for_path(path) else {
            return;
        };
        self.send(CloudRequest::NotifySaved { provider_id: pid, file_id });
    }

    /// 从本地工作副本路径反查 (provider_id, file_id)：
    /// `~/.markd/cloud/files/<provider>/<file_id>/<name>`。
    pub fn file_id_for_path(&self, path: &Path) -> Option<(String, String)> {
        let base = self.paths.files_dir();
        let rel = path.strip_prefix(&base).ok()?;
        let mut it = rel.components();
        let pid = it.next()?.as_os_str().to_string_lossy().to_string();
        let fid = it.next()?.as_os_str().to_string_lossy().to_string();
        Some((pid, fid))
    }

    /// 某个标签页路径所属的云盘 file_id（状态栏/标签页云朵图标用）。
    pub fn cloud_file_of_path(&self, path: &Path) -> Option<String> {
        self.file_id_for_path(path).map(|(_, f)| f)
    }

    // ── 事件 ──────────────────────────────────────────────────────────

    /// 每帧调用：消化后台事件、同步 providers.json，返回需要主应用响应的事件。
    pub fn poll(&mut self, ctx: &egui::Context) -> Vec<CloudUiEvent> {
        self.sync_providers_from_store();
        let mut out = Vec::new();
        let mut n = 0;
        loop {
            let ev = match self.handle.as_ref().and_then(|h| h.try_recv()) {
                Some(e) => e,
                None => break,
            };
            n += 1;
            if n > 200 {
                ctx.request_repaint();
                break;
            }
            self.apply_event(ev, &mut out);
        }
        if n > 0 {
            ctx.request_repaint();
        }
        out
    }

    fn apply_event(&mut self, ev: CloudEvent, out: &mut Vec<CloudUiEvent>) {
        match ev {
            CloudEvent::Listed { provider_id, files } => {
                if provider_id == self.active_id() {
                    // 只保留当前目录直接子项（部分提供方会返回更深层）
                    let cwd = self.cwd.clone();
                    self.files = files
                        .into_iter()
                        .filter(|f| f.parent == cwd && !f.deleted)
                        .collect();
                    self.files.sort_by(|a, b| {
                        b.is_dir()
                            .cmp(&a.is_dir())
                            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                    });
                    self.listing = false;
                    if self.refresh_reveal_pending {
                        self.refresh_reveal_pending = false;
                        self.list_reveal_start = Some(std::time::Instant::now());
                    }
                }
            }
            CloudEvent::LocalListed { provider_id, entries } => {
                if provider_id == self.active_id() {
                    self.cached_ids = entries.into_iter().map(|e| e.0).collect();
                }
            }
            CloudEvent::Opened { provider_id, file_id, path, from_cache } => {
                self.progress.remove(&file_id);
                self.pending_open.remove(&file_id);
                if provider_id == self.active_id() {
                    self.cached_ids.insert(file_id.clone());
                }
                if let Some(target) = self.download_targets.remove(&file_id) {
                    // 「下载到…」：复制到用户选的目录
                    if let Some(parent) = target.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    match std::fs::copy(&path, &target) {
                        Ok(_) => {
                            self.last_notice = Some(format!("已下载到：{}", target.display()));
                            out.push(CloudUiEvent::Downloaded { file_id, path: target });
                        }
                        Err(e) => {
                            self.last_error = Some(format!("保存到目标目录失败：{e}"));
                        }
                    }
                    return;
                }
                if provider_id == self.active_id() {
                    out.push(CloudUiEvent::OpenRequested { path, file_id, from_cache });
                }
            }
            CloudEvent::Placeholder { provider_id, file_id, meta } => {
                if provider_id == self.active_id() {
                    self.pending_open.insert(file_id, meta);
                }
            }
            CloudEvent::Progress { provider_id, file_id, downloaded, total } => {
                if provider_id == self.active_id() {
                    self.progress.insert(file_id, (downloaded, total));
                }
            }
            CloudEvent::Synced { provider_id, uploaded, applied, conflicts, errors } => {
                if provider_id == self.active_id() {
                    self.syncing = false;
                    self.uploading = self.uploading.saturating_sub(1);
                }
                if !errors.is_empty() {
                    self.last_error = Some(format!("同步出错：{}", errors.join("；")));
                    out.push(CloudUiEvent::Error {
                        op: "sync".into(),
                        message: errors.join("；"),
                    });
                }
                if !conflicts.is_empty() {
                    let names: Vec<String> = conflicts.iter().map(|c| c.copy_name.clone()).collect();
                    self.last_notice = Some(format!("检测到云端并发修改，已保存冲突副本：{}", names.join("、")));
                } else if uploaded > 0 || applied > 0 {
                    self.last_notice = Some(format!("已同步：上传 {uploaded} 个，应用 {applied} 条变更"));
                }
                if uploaded > 0 || applied > 0 || !conflicts.is_empty() {
                    out.push(CloudUiEvent::Synced {
                        provider_id: provider_id.clone(),
                        uploaded,
                        applied,
                        conflicts,
                        errors,
                    });
                    if provider_id == self.active_id() {
                        self.refresh();
                    }
                }
            }
            CloudEvent::Status { provider_id, state } => {
                if provider_id == self.active_id() || provider_id.is_empty() {
                    self.sync_state = state;
                }
                if provider_id.is_empty() {
                    self.uploading = self.uploading.saturating_sub(1);
                }
            }
            CloudEvent::WorkspaceReady { provider_id, info } => {
                self.initializing = false;
                let state = WorkspaceState::Ready(info);
                if provider_id == self.active_id() {
                    self.workspace.insert(provider_id.clone(), state);
                    self.refresh();
                    self.send(CloudRequest::SyncNow { provider_id: provider_id.clone() });
                } else {
                    self.workspace.insert(provider_id.clone(), state);
                }
                out.push(CloudUiEvent::WorkspaceInit { provider_id, ok: true, message: None });
            }
            CloudEvent::Meta { provider_id, meta } => {
                if provider_id == self.active_id() {
                    if meta.is_dir() {
                        // 新建目录后直接刷新列表
                        self.refresh();
                    } else {
                        self.uploading = self.uploading.saturating_sub(1);
                        self.refresh();
                        let created = self
                            .pending_open_new
                            .as_ref()
                            .is_some_and(|(p, n)| *p == meta.parent && *n == meta.name);
                        if created {
                            self.pending_open_new = None;
                            self.last_notice = Some(format!("已新建：{}", meta.name));
                            self.open_file(&meta.file_id);
                        } else {
                            self.last_notice = Some(format!("已上传：{}", meta.name));
                        }
                    }
                }
            }
            CloudEvent::Version { file_id, rev, data, .. } => {
                let text = String::from_utf8_lossy(&data).to_string();
                if let Some(job) = self.pending_export.clone() {
                    if job.file_id == file_id && job.rev == rev {
                        self.pending_export = None;
                        let (stem, _) = split_name_ext(&job.name);
                        let body = match job.format {
                            ExportFormat::Html => {
                                markd_core_export::export::to_html(stem, &text, false)
                            }
                            ExportFormat::Txt => text.clone(),
                        };
                        if let Some(parent) = job.dst.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        match std::fs::write(&job.dst, body) {
                            Ok(_) => {
                                self.last_notice = Some(format!(
                                    "已导出为 {}：{}",
                                    job.format.label(),
                                    job.dst.display()
                                ));
                            }
                            Err(e) => {
                                self.last_error = Some(format!("导出失败：{e}"));
                            }
                        }
                        self.version_preview = None;
                        return;
                    }
                }
                self.version_preview = Some((file_id, rev, text));
            }
            CloudEvent::Versions { provider_id, file_id, versions } => {
                if provider_id == self.active_id() {
                    if let Some(d) = self.history_dialog.as_mut() {
                        if d.file_id == file_id {
                            d.versions = versions;
                            d.loading = false;
                            d.error = None;
                        }
                    }
                }
            }
            CloudEvent::DocUploaded {
                provider_id,
                tag,
                name,
                error,
                file_id,
                local_path,
            } => {
                let now = now_millis();
                let pending_local = local_path
                    .as_ref()
                    .and_then(|p| self.pending_local_uploads.remove(&(p.clone(), tag)));
                match error {
                    None => {
                        if let (Some(lp), Some(p)) = (local_path.as_ref(), pending_local.as_ref()) {
                            self.local_docs.record_success(
                                Path::new(lp),
                                &provider_id,
                                &p.parent,
                                &name,
                                file_id.clone(),
                                &p.hash,
                                now,
                            );
                            // 手动上传的未保存内容刚上云：标记旧磁盘哈希为忽略，避免自动同步回滚云端。
                            if tag != AUTO_UPLOAD_TAG {
                                if let Some(stale) = p.stale_disk_hash.as_deref() {
                                    self.local_docs.ignore_disk_hash(Path::new(lp), stale);
                                }
                            }
                            self.local_docs.save();
                        }
                        if tag == AUTO_UPLOAD_TAG {
                            // 静默自动上传：不弹提示；若对应标签页还开着且内容一致，
                            // 由主应用据此把云朵标成绿色对齐态。
                            if provider_id == self.active_id() {
                                self.refresh();
                                if let (Some(lp), Some(p)) = (local_path.as_ref(), pending_local.as_ref()) {
                                    out.push(CloudUiEvent::AutoSynced {
                                        local_path: lp.clone(),
                                        hash: p.hash.clone(),
                                    });
                                }
                            }
                        } else {
                            let doc_rev = match self.tab_upload.get(&tag) {
                                Some(TabUploadState::Uploading { rev }) => *rev,
                                _ => 0,
                            };
                            self.tab_upload.insert(
                                tag,
                                TabUploadState::Done {
                                    at: std::time::Instant::now(),
                                    rev: doc_rev,
                                    animate: true,
                                },
                            );
                            self.last_notice = Some(format!("已上传到云端：{name}"));
                            if provider_id == self.active_id() {
                                self.refresh();
                            }
                            out.push(CloudUiEvent::DocUploaded {
                                tab_uid: tag,
                                name,
                                ok: true,
                                message: None,
                            });
                        }
                    }
                    Some(message) => {
                        if let Some(lp) = local_path.as_ref() {
                            self.local_docs.record_failure(Path::new(lp), &message, now);
                            self.local_docs.save();
                        }
                        if tag == AUTO_UPLOAD_TAG {
                            // 自动上传失败保持无感：记录错误，下个周期自动重试。
                        } else {
                            self.tab_upload.insert(
                                tag,
                                TabUploadState::Failed {
                                    at: std::time::Instant::now(),
                                    message: message.clone(),
                                },
                            );
                            out.push(CloudUiEvent::DocUploaded {
                                tab_uid: tag,
                                name,
                                ok: false,
                                message: Some(message),
                            });
                        }
                    }
                }
            }
            CloudEvent::FolderStatus { links } => {
                let mut finished = false;
                for l in &links {
                    let prev = self.folder_seen_sync.insert(l.link.id.clone(), l.last_sync_ms).unwrap_or(0);
                    if l.last_sync_ms > 0 && l.last_sync_ms != prev {
                        finished = true;
                    }
                }
                let ids: std::collections::HashSet<String> = links.iter().map(|l| l.link.id.clone()).collect();
                self.folder_seen_sync.retain(|k, _| ids.contains(k));
                let active = self.active_id().to_string();
                let touched_active = links.iter().any(|l| l.link.provider_id == active);
                self.folder_links = links;
                if finished && touched_active {
                    // 文件夹同步可能改动了当前云盘的目录：刷新列表与缓存标记
                    self.refresh();
                }
            }
            CloudEvent::Folders { provider_id, folders } => {
                if provider_id == self.active_id() {
                    self.folder_choices = folders;
                    self.folder_choices_loading = false;
                }
            }
            CloudEvent::BatchDownloaded { provider_id, name, dst, files, error } => {
                if provider_id == self.active_id() {
                    if let Some(e) = error {
                        self.last_error = Some(format!("下载失败：{e}"));
                    } else {
                        self.last_notice = Some(format!(
                            "已下载「{name}」共 {files} 个文件到 {}",
                            dst.display()
                        ));
                    }
                }
            }
            CloudEvent::Error { provider_id, op, message } => {
                self.initializing = false;
                // 官方云盘的鉴权失败交给账号中心静默续期，不留在页面上当红色报错；
                // 自定义云盘（WebDAV/SFTP 等）的凭证错误仍按普通错误展示。
                let official_auth = provider_id == "official" && is_auth_failure(&message);
                if op == "folder_add" || op == "folder_sync" {
                    if official_auth {
                        out.push(CloudUiEvent::AuthExpired { op, message });
                    } else {
                        self.last_error = Some(message.clone());
                        out.push(CloudUiEvent::Error { op, message });
                    }
                    return;
                }
                if op == "list" {
                    self.listing = false;
                    self.refresh_reveal_pending = false;
                }
                if op == "list_folders" {
                    self.folder_choices_loading = false;
                }
                if op == "list_versions" {
                    if let Some(d) = self.history_dialog.as_mut() {
                        d.loading = false;
                        d.error = if official_auth {
                            None
                        } else {
                            Some(message.clone())
                        };
                    }
                    if official_auth {
                        out.push(CloudUiEvent::AuthExpired { op, message });
                    }
                    return;
                }
                if op == "read_version" {
                    if official_auth {
                        if self.pending_export.take().is_some() {
                            self.last_notice = Some("登录凭证已过期，正在自动续期后重试".into());
                        } else {
                            self.preview_title = None;
                        }
                        out.push(CloudUiEvent::AuthExpired { op, message });
                        return;
                    }
                    if self.pending_export.take().is_some() {
                        self.last_error = Some(format!("导出失败：{message}"));
                    } else {
                        self.preview_title = None;
                        self.last_error = Some(format!("读取历史版本失败：{message}"));
                    }
                    return;
                }
                if op == "create_file" || op == "save_new" {
                    self.pending_open_new = None;
                    self.uploading = self.uploading.saturating_sub(1);
                }
                if op == "register" || op == "init_workspace" {
                    if provider_id == "official" {
                        self.workspace.insert(provider_id.clone(), WorkspaceState::NotInitialized);
                    }
                }
                if !official_auth && (provider_id == self.active_id() || provider_id.is_empty()) {
                    self.last_error = Some(format!("{message}"));
                }
                if op == "init_workspace" {
                    out.push(CloudUiEvent::WorkspaceInit {
                        provider_id,
                        ok: false,
                        message: Some(message.clone()),
                    });
                }
                if official_auth {
                    out.push(CloudUiEvent::AuthExpired { op, message });
                } else {
                    out.push(CloudUiEvent::Error {
                        op,
                        message: format!("{}：{message}", self.active_name()),
                    });
                }
            }
        }
    }

    /// 取走背景线程仍排队中的请求统计：给主应用决定是否请求重绘（有进度时）。
    pub fn wants_repaint(&self) -> bool {
        self.listing
            || self.syncing
            || self.initializing
            || !self.progress.is_empty()
            || !self.pending_open.is_empty()
            || self.uploading > 0
            || !self.pending_local_uploads.is_empty()
            || self.folder_links.iter().any(|l| l.syncing)
            || self.refresh_animating()
    }
}

/// 是否是官方云盘返回的鉴权失败（access token 失效）。
pub fn is_auth_failure(message: &str) -> bool {
    message.contains("鉴权失败") || message.contains("INVALID_TOKEN")
}

/// 把文件名拆成 (stem, ".ext")，无扩展名时 ext 为空。
pub fn split_name_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

fn join_rel(base: &str, rel: &str) -> String {
    if base.is_empty() {
        rel.to_string()
    } else if rel.is_empty() {
        base.to_string()
    } else {
        format!("{base}/{rel}")
    }
}

fn hostname() -> String {
    std::env::var("HOSTNAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("{}", std::env::consts::OS))
}

/// 供外部构造 provider 引擎（设置页的「测试连接」用同一套 `build_provider + run_probe`）。
pub fn probe_provider(config: ProviderConfig, secret: String) -> Result<markd_core_cloud::ProbeReport, String> {
    let provider = markd_core_cloud::provider::build_provider(&config, &secret).map_err(|e| e.to_string())?;
    let report = markd_core_cloud::provider::run_probe(&*provider);
    if report.steps.is_empty() {
        return Err("探针没有返回任何步骤".into());
    }
    Ok(report)
}

/// 共享的 `Arc` 包装（设置页后台线程与 UI 状态互不持有锁）。
pub type SharedHandle = Arc<CloudHandle>;

#[cfg(test)]
mod local_sync_state_tests {
    use super::*;
    use markd_core_cloud::model::ProviderKind;

    fn test_provider() -> (ProviderConfig, String) {
        (
            ProviderConfig {
                id: "p-test".into(),
                name: "测试云盘".into(),
                kind: ProviderKind::LocalDir {
                    root: "/tmp/markd-local-sync-test-root".into(),
                    root_prefix: "Markd".into(),
                    user_dir: "u-test".into(),
                },
                lan_endpoint: None,
            },
            String::new(),
        )
    }

    #[test]
    fn periodic_tick_queues_changed_local_doc_silently_and_updates_mapping() {
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("云同步笔记.md");
        std::fs::write(&local, b"v1").unwrap();
        let mut cfg = Config::default();
        cfg.cloud_active_provider = "p-test".into();
        cfg.cloud_sync_enabled = true;
        cfg.cloud_auto_sync = true;
        cfg.cloud_doc_sync_interval_secs = 60;
        let mut state = CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
        state.providers.push(test_provider());

        state.observe_local_doc(&local);
        let key = local.to_string_lossy().to_string();
        // 新登记文档：首次 tick 立刻排队上传
        let wait = state.tick_local_doc_auto_sync(1_000_000).expect("开启时应返回下次检查时间");
        assert!(wait <= std::time::Duration::from_secs(60));
        let pending = state
            .pending_local_uploads
            .get(&(key.clone(), AUTO_UPLOAD_TAG))
            .cloned()
            .expect("应排队自动上传");
        assert_eq!(pending.name, "云同步笔记.md");
        assert_eq!(pending.parent, "");
        assert!(pending.stale_disk_hash.is_none());

        // 后台成功回包：静默更新映射，并发 AutoSynced 让主应用把标签页云朵标绿
        let mut out = Vec::new();
        state.apply_event(
            CloudEvent::DocUploaded {
                provider_id: "p-test".into(),
                tag: AUTO_UPLOAD_TAG,
                name: "云同步笔记.md".into(),
                error: None,
                file_id: Some("fid-1".into()),
                local_path: Some(key.clone()),
            },
            &mut out,
        );
        match out.as_slice() {
            [CloudUiEvent::AutoSynced { local_path, hash }] => {
                assert_eq!(local_path, &key);
                assert_eq!(hash, &pending.hash);
            }
            other => panic!("自动上传成功应发一条 AutoSynced 事件，实际：{other:?}"),
        }
        assert!(state.tab_upload.is_empty(), "自动上传由主应用匹配标签后再写云朵状态");
        let entry = state.local_docs.mapping(&local).unwrap();
        assert_eq!(entry.file_id.as_deref(), Some("fid-1"));
        assert_eq!(entry.provider_id, "p-test");
        assert_eq!(entry.last_hash, pending.hash);

        // 周期内 / 下个周期内容未变：不重复排队
        state.tick_local_doc_auto_sync(1_030_000);
        assert!(state.pending_local_uploads.is_empty());
        state.tick_local_doc_auto_sync(1_060_001);
        assert!(state.pending_local_uploads.is_empty());

        // 内容变化后下个周期再排队，并带上原 file_id 更新同一份云端文件
        std::fs::write(&local, b"v2-edited").unwrap();
        state.tick_local_doc_auto_sync(1_120_002);
        assert!(state.pending_local_uploads.contains_key(&(key.clone(), AUTO_UPLOAD_TAG)));
    }

    #[test]
    fn refresh_animation_spins_and_reveals_list() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::default();
        let mut state = CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
        state.listing = true;
        state.refresh_spin_start = Some(std::time::Instant::now());
        state.refresh_reveal_pending = true;
        let spin = state.refresh_spin_progress().expect("点击后应处于旋转动画中");
        assert!((0.0..0.2).contains(&spin), "刚点击时旋转进度应接近 0：{spin}");
        assert!(state.refresh_animating());

        let mut out = Vec::new();
        state.apply_event(
            CloudEvent::Listed {
                provider_id: state.active_id().to_string(),
                files: Vec::new(),
            },
            &mut out,
        );
        assert!(!state.listing);
        let opacity = state.list_reveal_opacity();
        assert!((0.35..1.0).contains(&opacity), "新列表应处于淡入中：{opacity}");
        assert!(state.refresh_animating());
    }

    #[test]
    fn open_non_markdown_prompts_and_does_not_request_download() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::default();
        let mut state = CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
        state.files.push(CloudFileMeta {
            file_id: "f-bin".into(),
            parent: String::new(),
            name: "备份.zip".into(),
            size: 10,
            hash: "h".into(),
            rev: 1,
            updated_at_ms: 1,
            deleted: false,
            kind: markd_core_cloud::model::FileKind::File,
        });
        state.open_file("f-bin");
        assert_eq!(state.last_notice.as_deref(), Some(MARKDOWN_ONLY_OPEN_NOTICE));
        assert!(state.pending_open.is_empty());
        assert!(state.handle.is_none(), "应在前台直接拦截，不启动后台打开");
    }

    #[test]
    fn official_upload_file_rejects_non_markdown_before_reading() {
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("数据备份.zip");
        std::fs::write(&local, b"PK").unwrap();
        let mut cfg = Config::default();
        cfg.cloud_active_provider = OFFICIAL_PROVIDER_ID.into();
        let mut state = CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
        assert!(state.is_official_active());
        state.upload_file(local);
        assert_eq!(state.last_notice.as_deref(), Some(OFFICIAL_MARKDOWN_UPLOAD_NOTICE));
        assert_eq!(state.uploading, 0, "被拦截的上传不应占用上传计数");
    }

    #[test]
    fn observe_skips_cloud_work_copy_and_folder_sync_paths() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::default();
        let paths = CloudPaths::new(dir.path().join("cloud"));
        let mut state = CloudUiState::new_with_paths(&cfg, paths.clone());
        let work_copy = paths.files_dir().join("official").join("fid-x").join("note.md");
        state.observe_local_doc(&work_copy);
        assert!(!state.local_docs.has_entries(), "云盘工作副本不应纳入本地文档周期同步");

        let folder = dir.path().join("folder-sync");
        let inside = folder.join("sub").join("a.md");
        std::fs::create_dir_all(inside.parent().unwrap()).unwrap();
        std::fs::write(&inside, b"x").unwrap();
        markd_core_cloud::folder_sync::save_links(
            &paths,
            &[markd_core_cloud::folder_sync::FolderLink::new(
                "official",
                "笔记",
                folder.to_string_lossy().to_string(),
            )],
        )
        .unwrap();
        state.observe_local_doc(&inside);
        assert!(!state.local_docs.has_entries(), "同步文件夹内的文件由文件夹同步负责，不重复登记");
    }

    #[test]
    fn cloud_alignment_state_persists_until_document_rev_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = Config::default();
        cfg.cloud_active_provider = OFFICIAL_PROVIDER_ID.into();
        let mut state = CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
        let uid = 7;

        // 上传成功：记录修订号并可长期保持对齐状态
        state.mark_tab_aligned(uid, 5, true);
        assert!(matches!(
            state.tab_upload_state_for(uid, 5),
            Some(TabUploadState::Done { .. })
        ));
        // 文档被编辑（rev 变化）：立即不再对齐，回到默认云朵
        assert!(state.tab_upload_state_for(uid, 6).is_none());
        // 成功态不会被 prune 清掉（区别于旧的 3 秒淡出）
        state.prune_tab_uploads();
        assert!(matches!(
            state.tab_upload.get(&uid),
            Some(TabUploadState::Done { rev: 5, .. })
        ));
        assert!(matches!(
            state.tab_upload_state_for(uid, 5),
            Some(TabUploadState::Done { .. })
        ));
        // 动效结束后不再持续请求逐帧重绘
        std::thread::sleep(std::time::Duration::from_millis(700));
        assert!(!state.tab_upload_animating());

        // 打开本地文件时按上次成功上传哈希恢复静态绿色
        let local = dir.path().join("对齐笔记.md");
        std::fs::write(&local, b"aligned").unwrap();
        state.observe_local_doc(&local);
        let hash = markd_core_cloud::paths::sha256_hex(b"aligned");
        state.local_docs.record_success(
            &local,
            OFFICIAL_PROVIDER_ID,
            "",
            "对齐笔记.md",
            Some("fid-1".into()),
            &hash,
            1_000,
        );
        assert!(state.align_tab_with_saved_local_doc(uid, &local, 6, b"aligned"));
        assert!(matches!(
            state.tab_upload_state_for(uid, 6),
            Some(TabUploadState::Done { animate: false, .. })
        ));
        assert!(state.tab_upload_state_for(uid, 7).is_none());
        // 磁盘内容不同（本地改过未上传）不能恢复绿色
        std::fs::write(&local, b"local edited").unwrap();
        assert!(!state.align_tab_with_saved_local_doc(uid, &local, 7, b"local edited"));

        // 自动同步回包哈希匹配当前内容才标绿，不匹配则不误标
        assert!(state.mark_tab_aligned_if_hash(uid, 7, b"aligned", &hash, false));
        assert!(state.tab_upload_state_for(uid, 7).is_some());
        assert!(!state.mark_tab_aligned_if_hash(uid, 8, b"edited meanwhile", &hash, true));
        assert!(state.tab_upload_state_for(uid, 8).is_none());
    }
}
