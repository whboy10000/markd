//! 云盘界面状态：持有 `CloudHandle`（后台线程）、提供方列表、当前目录、同步状态等。
//!
//! 与 egui 弱耦合：只依赖 `egui::Context::request_repaint`；所有网络/磁盘操作都在
//! `markd-core-cloud` 的后台线程里执行，这里负责发请求、消化事件。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use markd_core_cloud::model::{
    CloudFileMeta, MARKDOWN_ONLY_OPEN_NOTICE, OFFICIAL_MARKDOWN_UPLOAD_NOTICE,
    OFFICIAL_PROVIDER_ID, ProviderConfig, Quota, VersionEntry, WorkspaceState, is_markdown_name,
};
use markd_core_cloud::paths::CloudPaths;
use markd_core_cloud::worker::{
    BatchOp, CloudEvent, CloudHandle, CloudRequest, FolderLinkStatus, UploadConflictPolicy,
};
use markd_core_cloud::{ConflictCopy, ConflictPolicy, SyncState, SyncedFile, TrashEntry};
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
    /// 主云盘已成功，但至少一个备份云盘失败（后台会继续重试）；云朵显示琥珀色。
    Partial {
        at: std::time::Instant,
        rev: u64,
        message: String,
    },
    /// 上传失败：保留错误信息供悬停查看。
    Failed {
        at: std::time::Instant,
        message: String,
    },
}

/// 云盘右键 AI 动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloudAiFileAction {
    /// AI 总结：只在 MarkdAI 展示，不自动写回云端。
    Summarize,
    /// AI 整理标题与标签：走文档提案 → 接受保存 → 现有同步。
    OrganizeTitleAndTags,
}

impl CloudAiFileAction {
    pub fn action_key(self) -> &'static str {
        match self {
            CloudAiFileAction::Summarize => "ai_summary",
            CloudAiFileAction::OrganizeTitleAndTags => "ai_organize",
        }
    }
}

/// 主应用需要响应的事件（`poll` 的返回值）。
#[derive(Clone, Debug)]
pub enum CloudUiEvent {
    /// 云盘右键 AI：本地副本已校验与云端一致，主应用据此打开本地文档并发送 AI 指令。
    AiFile {
        path: PathBuf,
        name: String,
        file_id: String,
        action: CloudAiFileAction,
    },
    /// 秒开完成：把该本地工作副本路径交给主应用打开成标签页。
    OpenRequested {
        path: PathBuf,
        file_id: String,
        from_cache: bool,
    },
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
    DocUploaded {
        tab_uid: u64,
        name: String,
        ok: bool,
        message: Option<String>,
    },
    /// 本地文档的静默自动同步完成（主应用据此把对应标签页云朵标为已对齐）。
    AutoSynced { local_path: String, hash: String },
    /// 本地文档主云盘已同步但备份云盘失败（主应用把对应标签页云朵标为琥珀色并提示）。
    AutoSyncPartial {
        local_path: String,
        hash: String,
        message: String,
    },
    /// 手动上传主云盘成功但部分备份失败/正在重试（主应用 toast 提示）。
    BackupPartial { name: String, message: String },
    /// 设置页「初始化用户目录」完成（成功 / 失败，主应用转交给设置面板弹轻弹窗）。
    WorkspaceInit {
        provider_id: String,
        ok: bool,
        message: Option<String>,
    },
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

/// 批量操作选择的目标条目（也用作多选集合中的一项）。
#[derive(Clone, Debug)]
pub struct BatchItem {
    pub file_id: String,
    pub name: String,
    pub is_dir: bool,
    pub rel: String,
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
    /// 批量移动 / 复制时的全部条目（单条操作时长度为 1）。
    pub items: Vec<BatchItem>,
}

/// 批量删除确认对话框。
#[derive(Clone, Debug)]
pub struct BatchDeleteDialog {
    pub items: Vec<BatchItem>,
}

/// 云盘主页浏览范围（顶部标签）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CloudScope {
    /// 当前目录（全盘搜索时展示全盘匹配）。
    Files,
    /// 最近访问。
    Recent,
    /// 收藏。
    Favorites,
    /// 回收站。
    Trash,
}

impl CloudScope {
    pub fn label(self) -> &'static str {
        match self {
            CloudScope::Files => "全部文件",
            CloudScope::Recent => "最近访问",
            CloudScope::Favorites => "收藏",
            CloudScope::Trash => "回收站",
        }
    }
}

/// 最近访问记录（本地 `recent.json`）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecentEntry {
    pub provider_id: String,
    pub file_id: String,
    pub name: String,
    pub rel: String,
    pub is_dir: bool,
    pub at_ms: i64,
}

/// 传输 / 后台任务中心条目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferTaskState {
    Queued,
    Running,
    Done,
    Failed,
    Canceled,
}

impl TransferTaskState {
    pub fn label(self) -> &'static str {
        match self {
            TransferTaskState::Queued => "排队中",
            TransferTaskState::Running => "进行中",
            TransferTaskState::Done => "已完成",
            TransferTaskState::Failed => "失败",
            TransferTaskState::Canceled => "已取消",
        }
    }
}

/// 云盘「分享链接」弹窗与「团队空间」页面共用的状态（设计文档 CLOUD_DRIVE_P3 §5）。
#[derive(Clone, Debug, Default)]
pub struct ShareSpaceUi {
    pub open: bool,
    pub loading: bool,
    /// 团队空间页面是否已经发起过首次加载（避免每帧重复拉取）。
    pub team_loaded: bool,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub base_url: String,
    pub shares: Vec<serde_json::Value>,
    pub spaces: Vec<serde_json::Value>,
    pub space_id: Option<String>,
    pub members: Vec<serde_json::Value>,
    pub invites: Vec<serde_json::Value>,
    pub space_files: Vec<serde_json::Value>,
    pub share_file_id: String,
    pub share_file_name: String,
    pub share_password: String,
    pub share_expires_hours: String,
    pub share_allow_download: bool,
    pub share_max_downloads: String,
    pub created_url: Option<String>,
    pub new_space_name: String,
    pub new_space_desc: String,
    pub invite_role: String,
    pub invite_max_uses: String,
    pub invite_link: Option<String>,
    pub invite_token_input: String,
}

/// 一条传输 / 后台任务。
#[derive(Clone, Debug)]
pub struct TransferTaskUi {
    pub id: u64,
    pub provider_id: String,
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub state: TransferTaskState,
    /// `(已处理, 总量)`；未知总量时为 `None`。
    pub progress: Option<(u64, u64)>,
    pub at_ms: i64,
}

/// 最近一次同步的逐文件明细（「查看同步详情」弹窗展示）。
#[derive(Clone, Debug, Default)]
pub struct SyncDetail {
    pub provider_id: String,
    /// 同步完成时刻（毫秒时间戳）。
    pub at_ms: i64,
    pub uploaded: usize,
    pub applied: usize,
    /// 本次产生的冲突副本名。
    pub conflicts: Vec<String>,
    /// 本次同步中的错误信息。
    pub errors: Vec<String>,
    /// 本次同步涉及的文件（文件名 + 相对路径 + 动作）。
    pub files: Vec<SyncedFile>,
}

/// 同步冲突记录（冲突中心展示）。
#[derive(Clone, Debug)]
pub struct ConflictRecord {
    pub provider_id: String,
    pub conflict: ConflictCopy,
    pub at_ms: i64,
    pub resolved: bool,
}

/// 历史版本对比中的一行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Same,
    Added,
    Removed,
}

#[derive(Clone, Debug)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub text: String,
}

/// 两个历史版本之间的行级差异。
#[derive(Clone, Debug)]
pub struct VersionDiff {
    pub file_id: String,
    pub from_rev: i64,
    pub to_rev: i64,
    pub lines: Vec<DiffLine>,
    pub summary: String,
}

/// 手动上传前选择目标文件夹的确认面板状态。
#[derive(Clone, Debug)]
pub struct UploadDialog {
    /// 本机选中的文件或文件夹路径。
    pub sources: Vec<PathBuf>,
    /// 目标云端目录（"" 表示根目录）。
    pub target_parent: String,
    /// 上传文件夹时是否保留本地顶层文件夹名称。
    pub keep_root_folder: bool,
    /// 同名文件处理策略。
    pub conflict: UploadConflictPolicy,
    /// 确认面板里正在输入的新文件夹名称。
    pub new_folder: Option<String>,
    /// 新建文件夹输入行刚打开时自动聚焦。
    pub new_folder_fresh: bool,
}

/// 编辑器标签页首次手动上传本地文档时的「上传到」确认面板。
#[derive(Clone)]
pub struct TabUploadDialog {
    pub tab_uid: u64,
    pub name: String,
    pub data: Vec<u8>,
    pub local_path: String,
    pub doc_rev: u64,
    /// 目标云端目录（"" 表示根目录），默认带出 `cloud_doc_sync_folder`。
    pub target_parent: String,
    pub new_folder: Option<String>,
    pub new_folder_fresh: bool,
}

/// 文件 / 文件夹拖拽到目录树时暂存的信息。
#[derive(Clone, Debug)]
pub struct DragEntry {
    pub file_id: String,
    pub name: String,
    pub is_dir: bool,
    pub rel: String,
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
    /// 当前查看的云盘 id（空串等价于 official）；切换它不会改变主云盘和自动同步目标。
    pub active: String,
    /// 主云盘 id（空串等价于 official）；云盘页写操作与多服务器备份的来源。
    pub primary: String,
    /// 官方云盘是否作为备份目标（只支持 Markdown）。
    pub official_backup: bool,
    /// 各自定义云盘是否启用「参与多服务器备份」。
    provider_backups: HashMap<String, bool>,
    /// 已发给后台线程的复制目标配置：(主云盘, 备份列表)。
    replication_sent: Option<(String, Vec<String>)>,
    /// 各备份云盘最近一次复制失败的错误（成功后清除）。
    pub backup_errors: HashMap<String, String>,
    /// (主云盘 file_id, 目标云盘) → 最近一次复制是否成功（含 skipped）。
    replication_status: HashMap<(String, String), bool>,
    /// 标签页 uid → 上传成功后的主云盘 file_id（用于关联后台复制结果）。
    tab_primary_file: HashMap<u64, String>,
    /// 标签页 uid → 尚未完成备份的目标云盘集合。
    tab_backup_pending: HashMap<u64, HashSet<String>>,
    /// 标签页 uid → 备份失败摘要（重试成功后清除）。
    tab_backup_errors: HashMap<u64, String>,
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
    /// 手动上传「上传到文件夹」确认面板。
    pub upload_dialog: Option<UploadDialog>,
    /// 标签页首次手动上传本地文档时的目标文件夹确认面板。
    pub tab_upload_dialog: Option<TabUploadDialog>,
    /// 目录树已按哪个云盘加载过（用于按需触发 ListFolders）。
    pub folder_tree_loaded_for: Option<String>,
    /// 目录树中已折叠的目录路径。
    pub tree_collapsed: HashSet<String>,
    /// 每个云盘上一次手动上传选择的目标目录（本机 UI 记忆）。
    pub last_upload_dirs: HashMap<String, String>,
    /// 正在拖拽的文件 / 文件夹（拖到目录树节点或文件夹行上移动）。
    pub drag_entry: Option<DragEntry>,
    /// 当前指针悬停的目录树目标（"" 表示根目录；None 表示未悬停）。
    pub drag_hover_target: Option<String>,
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
    /// 最近一次同步的逐文件明细（「查看同步详情」）。
    pub last_sync_detail: Option<SyncDetail>,
    /// 「同步详情」弹窗是否打开。
    pub sync_detail_open: bool,
    /// 「容量详情」侧边抽屉是否打开。
    pub capacity_panel_open: bool,
    /// 首页云盘列表是否显示收藏星标（云功能设置轻弹层）。
    pub cloud_show_stars: bool,
    /// 仅 Wi-Fi 同步（云功能设置轻弹层偏好）。
    pub cloud_wifi_only: bool,
    /// 多选浮动操作条的滑入动画进度（0..1）。
    pub batch_bar_anim: f32,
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
    /// 云盘主页是否使用网格视图（false = 列表视图）。
    pub cloud_view_grid: bool,
    /// 云盘列表排序键：0 名称、1 大小、2 修改时间。
    pub cloud_sort_key: u8,
    /// 云盘列表是否降序（文件夹始终优先）。
    pub cloud_sort_desc: bool,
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
    /// 新本地文档首次自动同步进入的云端默认目录（空串 = 根目录）。
    pub doc_sync_folder: String,
    /// 「默认同步目录」分段控件是否切到「新文档首次同步」（自定义目录）一侧。
    pub doc_sync_custom_segment: bool,
    /// 冲突策略字符串（"copy" / "cloud" / "local"）。
    pub conflict_policy: String,
    /// 文档云同步开关 / 间隔 / 默认同步目录待主应用写回配置。
    prefs_pending: Option<(bool, bool, u64, String)>,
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
    /// 云盘右键 AI 待主应用消费的事件。
    pending_cloud_ai: Vec<CloudUiEvent>,
    /// 标签页小云按钮的上传状态（按标签页 uid 索引）。
    pub tab_upload: HashMap<u64, TabUploadState>,

    // ── 第一轮 / 第二轮增强：回收站、搜索、多选、传输中心、冲突中心 ──
    pub cloud_scope: CloudScope,
    /// 搜索类型过滤：0 全部、1 文件夹、2 Markdown、3 其他。
    pub filter_kind: u8,
    /// 修改时间过滤：0 不限、1 最近 7 天、2 最近 30 天。
    pub filter_time: u8,
    /// 全盘条目索引（全盘搜索 / 收藏 / 最近访问解析用）。
    pub all_files: Vec<CloudFileMeta>,
    pub all_files_loading: bool,
    /// 最近访问（本地持久化）。
    pub recent: Vec<RecentEntry>,
    /// 收藏（provider_id → file_id 列表，本地持久化）。
    pub favorites: HashMap<String, Vec<String>>,
    /// 回收站条目。
    pub trash_entries: Vec<TrashEntry>,
    pub trash_loading: bool,
    /// 正在二次确认彻底删除的回收站 file_id。
    pub trash_confirm_purge: Option<String>,
    /// 正在二次确认清空回收站。
    pub trash_confirm_empty: bool,
    /// 当前多选中的 file_id 集合。
    pub batch_selected: HashSet<String>,
    /// 批量删除确认框。
    pub batch_delete_dialog: Option<BatchDeleteDialog>,
    /// 传输 / 后台任务中心。
    pub transfers: Vec<TransferTaskUi>,
    transfer_seq: u64,
    pub transfer_panel_open: bool,
    /// 第三轮：分享与团队空间面板。
    pub share_space: ShareSpaceUi,
    /// 同步冲突中心。
    pub conflicts: Vec<ConflictRecord>,
    pub conflict_center_open: bool,
    /// 历史版本行级对比结果。
    pub version_diff: Option<VersionDiff>,
    diff_target: Option<(String, i64, i64)>,
    diff_buf: HashMap<i64, String>,
}

/// 静默自动上传使用的保留 tag（标签页 uid 从 1 开始，不会冲突）。
const AUTO_UPLOAD_TAG: u64 = 0;

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 简单的行级 LCS diff（文件历史版本对比用）。返回 `(行列表, 新增行数, 删除行数)`。
fn line_diff(a: &str, b: &str) -> (Vec<DiffLine>, usize, usize) {
    let al: Vec<&str> = a.lines().collect();
    let bl: Vec<&str> = b.lines().collect();
    // 极大文件退回逐行替换，避免 O(n*m) 内存暴涨。
    if al.len() > 800 || bl.len() > 800 {
        let mut out = Vec::new();
        for l in &al {
            out.push(DiffLine {
                kind: DiffKind::Removed,
                text: (*l).to_string(),
            });
        }
        for l in &bl {
            out.push(DiffLine {
                kind: DiffKind::Added,
                text: (*l).to_string(),
            });
        }
        return (out, bl.len(), al.len());
    }
    let n = al.len();
    let m = bl.len();
    let mut dp = vec![0u32; (n + 1) * (m + 1)];
    let idx = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[idx(i, j)] = if al[i] == bl[j] {
                dp[idx(i + 1, j + 1)] + 1
            } else {
                dp[idx(i + 1, j)].max(dp[idx(i, j + 1)])
            };
        }
    }
    let mut out = Vec::new();
    let mut added = 0;
    let mut removed = 0;
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if al[i] == bl[j] {
            out.push(DiffLine {
                kind: DiffKind::Same,
                text: al[i].to_string(),
            });
            i += 1;
            j += 1;
        } else if dp[idx(i + 1, j)] >= dp[idx(i, j + 1)] {
            out.push(DiffLine {
                kind: DiffKind::Removed,
                text: al[i].to_string(),
            });
            removed += 1;
            i += 1;
        } else {
            out.push(DiffLine {
                kind: DiffKind::Added,
                text: bl[j].to_string(),
            });
            added += 1;
            j += 1;
        }
    }
    while i < n {
        out.push(DiffLine {
            kind: DiffKind::Removed,
            text: al[i].to_string(),
        });
        removed += 1;
        i += 1;
    }
    while j < m {
        out.push(DiffLine {
            kind: DiffKind::Added,
            text: bl[j].to_string(),
        });
        added += 1;
        j += 1;
    }
    (out, added, removed)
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
        let primary = if !cfg.cloud_active_provider.is_empty() {
            cfg.cloud_active_provider.clone()
        } else {
            pf.active.clone()
        };
        let active = primary.clone();
        let official_backup = pf.official_backup;
        let provider_backups: HashMap<String, bool> = pf
            .providers
            .iter()
            .map(|sp| (sp.config.id.clone(), sp.backup))
            .collect();
        let store_stamp = std::fs::metadata(paths.providers_file())
            .and_then(|m| m.modified())
            .ok();
        let file_tags: HashMap<String, Vec<String>> =
            std::fs::read_to_string(paths.root().join("tags.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
        let shortcuts: Vec<ShortcutEntry> =
            std::fs::read_to_string(paths.root().join("shortcuts.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
        let local_docs = LocalDocRegistry::load(paths.root().join("local_docs.json"));
        let favorites: HashMap<String, Vec<String>> =
            std::fs::read_to_string(paths.root().join("favorites.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
        let recent: Vec<RecentEntry> = std::fs::read_to_string(paths.root().join("recent.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let mut me = Self {
            paths,
            device_id,
            handle: None,
            registered: Vec::new(),
            providers,
            active,
            primary,
            official_backup,
            provider_backups,
            replication_sent: None,
            backup_errors: HashMap::new(),
            replication_status: HashMap::new(),
            tab_primary_file: HashMap::new(),
            tab_backup_pending: HashMap::new(),
            tab_backup_errors: HashMap::new(),
            official: None,
            official_registered: None,
            cwd: String::new(),
            blank_menu: None,
            item_menu: None,
            cloud_clipboard: None,
            folder_choices: Vec::new(),
            folder_choices_loading: false,
            transfer_dialog: None,
            upload_dialog: None,
            tab_upload_dialog: None,
            folder_tree_loaded_for: None,
            tree_collapsed: HashSet::new(),
            last_upload_dirs: HashMap::new(),
            drag_entry: None,
            drag_hover_target: None,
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
            last_sync_detail: None,
            sync_detail_open: false,
            capacity_panel_open: false,
            cloud_show_stars: true,
            cloud_wifi_only: false,
            batch_bar_anim: 0.0,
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
            cloud_view_grid: false,
            cloud_sort_key: 0,
            cloud_sort_desc: false,
            folder_panel_open: false,
            folder_links: Vec::new(),
            folder_section_open: true,
            folder_draft_provider: String::new(),
            folder_draft_cloud: String::new(),
            folder_draft_local: String::new(),
            folder_confirm_remove: None,
            doc_sync_enabled: cfg.cloud_sync_enabled,
            doc_auto_sync: cfg.cloud_auto_sync,
            doc_sync_interval_secs: clamp_cloud_doc_sync_interval_secs(
                cfg.cloud_doc_sync_interval_secs,
            ),
            doc_sync_folder: cfg.cloud_doc_sync_folder.trim().to_string(),
            doc_sync_custom_segment: {
                let f = cfg.cloud_doc_sync_folder.trim();
                !f.is_empty() && f != "本地文档"
            },
            conflict_policy: cfg.cloud_conflict_policy.clone(),
            prefs_pending: None,
            prefs_sent: None,
            local_docs,
            pending_local_uploads: HashMap::new(),
            local_sync_last_scan_ms: 0,
            folder_seen_sync: HashMap::new(),
            pending_cloud_ai: Vec::new(),
            tab_upload: HashMap::new(),
            cloud_scope: CloudScope::Files,
            filter_kind: 0,
            filter_time: 0,
            all_files: Vec::new(),
            all_files_loading: false,
            recent,
            favorites,
            trash_entries: Vec::new(),
            trash_loading: false,
            trash_confirm_purge: None,
            trash_confirm_empty: false,
            batch_selected: HashSet::new(),
            batch_delete_dialog: None,
            transfers: Vec::new(),
            transfer_seq: 0,
            transfer_panel_open: false,
            share_space: ShareSpaceUi::default(),
            conflicts: Vec::new(),
            conflict_center_open: false,
            version_diff: None,
            diff_target: None,
            diff_buf: HashMap::new(),
        };
        // 第三轮：收藏 / 最近访问迁移到 SQLite（index.db v2）。首次升级把旧 JSON 导入，
        // 之后以 SQLite 为准；JSON 文件保留只读备份（仍会写出，但不作为主数据源）。
        if let Ok(idx) = markd_core_cloud::index::Index::open(&me.paths.index_db()) {
            for (pid, ids) in me.favorites.clone() {
                match idx.favorites_list(&pid) {
                    Ok(rows) if rows.is_empty() && !ids.is_empty() => {
                        let _ = idx.favorites_replace(&pid, &ids);
                    }
                    Ok(rows) if !rows.is_empty() => {
                        me.favorites.insert(pid, rows);
                    }
                    _ => {}
                }
            }
            let mut providers: HashSet<String> = HashSet::new();
            for r in &me.recent {
                providers.insert(r.provider_id.clone());
            }
            let mut rebuilt: Vec<RecentEntry> = Vec::new();
            for pid in providers {
                let json_rows: Vec<RecentEntry> = me
                    .recent
                    .iter()
                    .filter(|r| r.provider_id == pid)
                    .cloned()
                    .collect();
                match idx.recent_list(&pid, 60) {
                    Ok(rows) if rows.is_empty() && !json_rows.is_empty() => {
                        let pairs: Vec<(String, i64)> = json_rows
                            .iter()
                            .map(|r| (r.file_id.clone(), r.at_ms))
                            .collect();
                        let _ = idx.recent_replace(&pid, &pairs);
                        rebuilt.extend(json_rows);
                    }
                    Ok(rows) if !rows.is_empty() => {
                        for row in rows {
                            if let Some(old) = json_rows.iter().find(|r| r.file_id == row.file_id) {
                                let mut e = old.clone();
                                e.at_ms = row.opened_at;
                                rebuilt.push(e);
                            }
                        }
                    }
                    _ => rebuilt.extend(json_rows),
                }
            }
            rebuilt.sort_by(|a, b| b.at_ms.cmp(&a.at_ms));
            if !rebuilt.is_empty() {
                me.recent = rebuilt;
            }
        }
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

    /// 主云盘 id（空串归一为 official）。
    pub fn primary_id(&self) -> &str {
        if self.primary.is_empty() {
            markd_core_cloud::model::OFFICIAL_PROVIDER_ID
        } else {
            &self.primary
        }
    }

    pub fn is_official_primary(&self) -> bool {
        self.primary_id() == markd_core_cloud::model::OFFICIAL_PROVIDER_ID
    }

    /// 当前正在查看的是否不是主云盘（备份云盘只读查看，写操作会被拒绝）。
    pub fn is_read_only_view(&self) -> bool {
        self.active_id() != self.primary_id()
    }

    pub fn is_read_only_notice(&self) -> Option<&'static str> {
        if self.is_read_only_view() {
            Some("当前查看的是备份云盘（只读镜像），请先切回主云盘再操作")
        } else {
            None
        }
    }

    pub fn is_backup_enabled(&self, provider_id: &str) -> bool {
        if provider_id == self.primary_id() {
            return false;
        }
        if provider_id == markd_core_cloud::model::OFFICIAL_PROVIDER_ID {
            self.official_backup
        } else {
            self.provider_backups
                .get(provider_id)
                .copied()
                .unwrap_or(false)
        }
    }

    /// 启用的备份云盘 id 列表（按提供方列表顺序；不含主云盘）。
    pub fn backup_targets(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.official_backup && !self.is_official_primary() {
            out.push(markd_core_cloud::model::OFFICIAL_PROVIDER_ID.to_string());
        }
        for (c, _) in &self.providers {
            if c.id != self.primary_id()
                && self.provider_backups.get(&c.id).copied().unwrap_or(false)
            {
                out.push(c.id.clone());
            }
        }
        out
    }

    /// 主云盘 + 全部启用的备份云盘。
    pub fn all_sync_targets(&self) -> Vec<String> {
        let mut out = vec![self.primary_id().to_string()];
        out.extend(self.backup_targets());
        out
    }

    /// 当前查看云盘的角色标签：主 / 备份 / 未启用。
    pub fn provider_role_label(&self, provider_id: &str) -> &'static str {
        if provider_id == self.primary_id() {
            "主"
        } else if self.is_backup_enabled(provider_id) {
            "备份"
        } else {
            "未启用"
        }
    }

    /// 备份云盘最近一次错误（如果有）。
    pub fn backup_error(&self, provider_id: &str) -> Option<&str> {
        self.backup_errors.get(provider_id).map(|s| s.as_str())
    }

    /// 云功能设置 / 设置页展示用的多服务器备份摘要。
    pub fn backup_summary(&self) -> String {
        let backups = self.backup_targets();
        if backups.is_empty() {
            format!(
                "主云盘「{}」· 未启用备份服务器",
                self.provider_label(self.primary_id())
            )
        } else {
            let names: Vec<String> = backups.iter().map(|id| self.provider_label(id)).collect();
            format!(
                "主云盘「{}」→ 备份 {} 台（{}）",
                self.provider_label(self.primary_id()),
                names.len(),
                names.join("、")
            )
        }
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
                self.push_replication_targets();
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
        self.push_replication_targets();
    }

    /// 把主云盘 / 启用的备份云盘列表发给后台复制调度器（未变化不重发）。
    fn push_replication_targets(&mut self) {
        let Some(h) = &self.handle else { return };
        let primary = self.primary_id().to_string();
        let backups = self.backup_targets();
        let want = (primary.clone(), backups.clone());
        if self.replication_sent.as_ref() == Some(&want) {
            return;
        }
        if h.send(CloudRequest::SetReplicationTargets { primary, backups })
            .is_ok()
        {
            self.replication_sent = Some(want);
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
        self.prefs_pending = Some((
            enabled,
            self.doc_auto_sync,
            self.doc_sync_interval_secs,
            self.doc_sync_folder.clone(),
        ));
        self.push_prefs_to_worker();
    }

    /// 「自动同步」开关（云盘页顶部轻弹层 / 设置页共用）。
    pub fn set_doc_auto_sync(&mut self, enabled: bool) {
        if self.doc_auto_sync == enabled {
            return;
        }
        self.doc_auto_sync = enabled;
        self.local_sync_last_scan_ms = 0;
        self.prefs_pending = Some((
            self.doc_sync_enabled,
            enabled,
            self.doc_sync_interval_secs,
            self.doc_sync_folder.clone(),
        ));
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
        self.prefs_pending = Some((
            self.doc_sync_enabled,
            self.doc_auto_sync,
            secs,
            self.doc_sync_folder.clone(),
        ));
        self.push_prefs_to_worker();
    }

    /// 默认自动同步目录被编辑（输入框内容已写进 `doc_sync_folder` 后调用）。
    pub fn mark_doc_sync_folder_changed(&mut self) {
        let normalized = markd_core_cloud::model::normalize_rel(&self.doc_sync_folder)
            .unwrap_or_else(|_| self.doc_sync_folder.trim().trim_matches('/').to_string());
        if normalized != self.doc_sync_folder {
            self.doc_sync_folder = normalized;
        }
        self.local_sync_last_scan_ms = 0;
        self.prefs_pending = Some((
            self.doc_sync_enabled,
            self.doc_auto_sync,
            self.doc_sync_interval_secs,
            self.doc_sync_folder.clone(),
        ));
    }

    /// 主应用取走待写回配置的文档同步设置：
    /// `(sync_enabled, auto_sync, interval_secs, default_sync_folder)`。
    pub fn take_doc_sync_prefs(&mut self) -> Option<(bool, bool, u64, String)> {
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
            link.enabled
                && !link.local_root.is_empty()
                && path.starts_with(Path::new(&link.local_root))
        };
        if self.folder_links.iter().any(|l| in_link(&l.link))
            || markd_core_cloud::folder_sync::load_links(&self.paths)
                .iter()
                .any(in_link)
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
        if self.is_read_only_view() {
            return Some("当前查看的是备份云盘（只读镜像），请先切回主云盘再操作");
        }
        if self.is_official_primary() && self.official.is_none() {
            return Some("请先登录 Markd 账号后再上传");
        }
        if !matches!(
            self.workspace.get(self.primary_id()),
            Some(WorkspaceState::Ready(_))
        ) {
            return Some("云盘尚未就绪，请先完成初始化");
        }
        None
    }

    /// 备份云盘只读：写操作前检查，命中时给出提示并返回 true（调用方直接 return）。
    fn reject_if_read_only(&mut self) -> bool {
        if let Some(msg) = self.is_read_only_notice() {
            self.last_error = None;
            self.last_notice = Some(msg.to_string());
            true
        } else {
            false
        }
    }

    /// 主云盘是否已经可以上传本地文档（官方云盘需要已注入登录态；自定义云盘需要已注册）。
    fn local_upload_provider_ready(&self) -> bool {
        if self.is_official_primary() {
            self.official.is_some()
        } else {
            self.providers
                .iter()
                .any(|(c, _)| c.id == self.primary_id())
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
        let due = self.local_sync_last_scan_ms <= 0
            || now_ms.saturating_sub(self.local_sync_last_scan_ms) >= interval_ms;
        if due {
            self.local_sync_last_scan_ms = now_ms;
            let jobs: Vec<AutoUploadJob> = self.local_docs.collect_due_with_default(
                self.primary_id(),
                &self.pending_local_uploads,
                &self.doc_sync_folder,
            );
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
        let provider_id = self.primary_id().to_string();
        // 从备份云盘打开的文档是只读副本，不能把修改写回去。
        if let Some((pid, _)) = source.as_ref() {
            if pid != &provider_id {
                self.last_notice = Some("备份云盘为只读镜像，不能把修改上传到备份云盘".into());
                self.tab_upload.insert(
                    tab_uid,
                    TabUploadState::Failed {
                        at: std::time::Instant::now(),
                        message: "备份云盘为只读镜像".into(),
                    },
                );
                return;
            }
        }
        // 本地文档尚无主云盘映射：先弹「上传到」确认面板让用户选目标文件夹。
        if source.is_none() {
            if let Some(lp) = local_path.as_deref() {
                if self
                    .local_docs
                    .target(Path::new(lp), &provider_id)
                    .is_none()
                {
                    let default_parent = self.doc_sync_folder.trim().trim_matches('/').to_string();
                    self.tab_upload_dialog = Some(TabUploadDialog {
                        tab_uid,
                        name,
                        data,
                        local_path: lp.to_string(),
                        doc_rev,
                        target_parent: default_parent,
                        new_folder: None,
                        new_folder_fresh: false,
                    });
                    self.request_primary_folders();
                    return;
                }
            }
        }
        self.commit_document_upload(tab_uid, name, data, source, local_path, doc_rev, None);
    }

    /// 真正发出标签页文档上传请求；`explicit_parent` 为用户在首次上传面板里选中的目录。
    fn commit_document_upload(
        &mut self,
        tab_uid: u64,
        name: String,
        data: Vec<u8>,
        source: Option<(String, String)>,
        local_path: Option<String>,
        doc_rev: u64,
        explicit_parent: Option<String>,
    ) {
        self.ensure_handle();
        let provider_id = self.primary_id().to_string();
        self.tab_backup_pending.remove(&tab_uid);
        self.tab_backup_errors.remove(&tab_uid);
        self.tab_primary_file.remove(&tab_uid);
        self.tab_upload
            .insert(tab_uid, TabUploadState::Uploading { rev: doc_rev });
        let mut parent = if self.active_id() == provider_id {
            self.cwd.clone()
        } else {
            self.doc_sync_folder.trim().to_string()
        };
        let mut file_id = None;
        let local_target = local_path.is_some() && source.is_none();
        match source {
            Some((_pid, fid)) => {
                file_id = Some(fid);
            }
            None => {
                if let Some(lp) = local_path.as_deref() {
                    if let Some(t) = self.local_docs.target(Path::new(lp), &provider_id) {
                        // 沿用上次成功上传到主云盘的云端目录 / file_id
                        parent = t.cloud_parent.clone();
                        file_id = t.file_id.clone();
                    } else {
                        // 首次上传本地文档：进入默认自动同步目录（可留空表示根目录）
                        parent = self.doc_sync_folder.trim().to_string();
                    }
                }
            }
        }
        if let Some(p) = explicit_parent {
            parent = p;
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
            provider_id,
            parent,
            name,
            data,
            tag: tab_uid,
            file_id,
            local_path: if local_target { local_path } else { None },
        });
    }

    /// 仅为主云盘拉取目录列表（标签页首次上传面板用，与当前正在浏览哪个云盘无关）。
    fn request_primary_folders(&mut self) {
        self.folder_choices_loading = true;
        self.folder_choices.clear();
        let pid = self.primary_id().to_string();
        self.send(CloudRequest::ListFolders { provider_id: pid });
    }

    /// 标签页首次上传面板：在主云盘目标目录下现场新建文件夹并切过去。
    pub fn create_folder_in_tab_upload_dialog(&mut self, name: &str) -> bool {
        if self.reject_if_read_only() {
            return false;
        }
        let name = name.trim().to_string();
        if let Err(e) = markd_core_cloud::model::validate_name(&name) {
            self.last_error = Some(e.to_string());
            return false;
        }
        let Some(d) = self.tab_upload_dialog.as_mut() else {
            return false;
        };
        let parent = d.target_parent.clone();
        d.target_parent = join_rel(&parent, &name);
        d.new_folder = None;
        d.new_folder_fresh = false;
        self.last_error = None;
        let pid = self.primary_id().to_string();
        self.send(CloudRequest::Mkdir {
            provider_id: pid,
            parent,
            name,
        });
        self.request_primary_folders();
        true
    }

    /// 确认标签页首次上传面板：上传到用户选中的云端文件夹并记录映射。
    pub fn confirm_tab_upload_dialog(&mut self) {
        if self.reject_if_read_only() {
            return;
        }
        let Some(dlg) = self.tab_upload_dialog.take() else {
            return;
        };
        let target = markd_core_cloud::model::normalize_rel(&dlg.target_parent)
            .unwrap_or_else(|_| dlg.target_parent.trim().to_string());
        self.commit_document_upload(
            dlg.tab_uid,
            dlg.name,
            dlg.data,
            None,
            Some(dlg.local_path),
            dlg.doc_rev,
            Some(target),
        );
    }

    /// 某个标签页小云按钮的当前状态（结合当前文档修订号）：上传成功后文档被编辑过，
    /// 本地内容已经和云端不一致，不再返回对齐状态，云朵恢复默认色。
    pub fn tab_upload_state_for(&self, tab_uid: u64, doc_rev: u64) -> Option<TabUploadState> {
        match self.tab_upload.get(&tab_uid) {
            Some(TabUploadState::Done { rev, .. }) if *rev != doc_rev => None,
            Some(TabUploadState::Partial { rev, .. }) if *rev != doc_rev => None,
            Some(st) => Some(st.clone()),
            None => None,
        }
    }

    /// 把标签页标记为「本地与云端已对齐」（手动上传 / 自动同步 / 保存后同步成功时调用）。
    pub fn mark_tab_aligned(&mut self, tab_uid: u64, doc_rev: u64, animate: bool) {
        if matches!(self.tab_upload.get(&tab_uid), Some(TabUploadState::Done { rev, .. }) if *rev == doc_rev)
        {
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
        self.tab_backup_pending.remove(&tab_uid);
        self.tab_backup_errors.remove(&tab_uid);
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

    /// 自动同步到主云盘成功、但至少一个备份目标失败 / 尚未完成时，把标签页标成琥珀色 Partial。
    pub fn mark_tab_partial_if_hash(
        &mut self,
        tab_uid: u64,
        doc_rev: u64,
        content: &[u8],
        expected_hash: &str,
        message: &str,
    ) -> bool {
        if markd_core_cloud::paths::sha256_hex(content) != expected_hash {
            return false;
        }
        self.tab_upload.insert(
            tab_uid,
            TabUploadState::Partial {
                at: std::time::Instant::now(),
                rev: doc_rev,
                message: message.to_string(),
            },
        );
        true
    }

    pub fn mark_tab_partial_if_file_hash(
        &mut self,
        tab_uid: u64,
        doc_rev: u64,
        local_path: &Path,
        expected_hash: &str,
        message: &str,
    ) -> bool {
        let Ok(data) = std::fs::read(local_path) else {
            return false;
        };
        self.mark_tab_partial_if_hash(tab_uid, doc_rev, &data, expected_hash, message)
    }

    /// 打开本地文档时，如果磁盘内容正好等于上次成功上传到当前云盘的内容，直接恢复绿色对齐态。
    pub fn align_tab_with_saved_local_doc(
        &mut self,
        tab_uid: u64,
        local_path: &Path,
        doc_rev: u64,
        content: &[u8],
    ) -> bool {
        let primary = self.primary_id().to_string();
        let Some(t) = self.local_docs.target(local_path, &primary) else {
            return false;
        };
        if t.last_hash.is_empty() {
            return false;
        }
        let content_matches = markd_core_cloud::paths::sha256_hex(content) == t.last_hash;
        let disk_matches = !content_matches
            && std::fs::read(local_path)
                .map(|d| markd_core_cloud::paths::sha256_hex(&d) == t.last_hash)
                .unwrap_or(false);
        if !content_matches && !disk_matches {
            return false;
        }
        let targets = self.all_sync_targets();
        if self
            .local_docs
            .all_targets_aligned(local_path, &targets, &t.last_hash)
        {
            self.mark_tab_aligned(tab_uid, doc_rev, false);
        } else {
            let pending = self
                .local_docs
                .pending_target_names(local_path, &targets, &t.last_hash);
            let names: Vec<String> = pending.iter().map(|id| self.provider_label(id)).collect();
            self.tab_upload.insert(
                tab_uid,
                TabUploadState::Partial {
                    at: std::time::Instant::now(),
                    rev: doc_rev,
                    message: format!("主云盘已对齐；备份尚未完成：{}", names.join("、")),
                },
            );
        }
        true
    }

    /// 清理失败状态（约 5 秒）；成功对齐状态一直保留，直到文档修订号变化或重新上传覆盖。
    pub fn prune_tab_uploads(&mut self) {
        let now = std::time::Instant::now();
        self.tab_upload.retain(|_, st| match st {
            TabUploadState::Uploading { .. } => true,
            TabUploadState::Done { .. } => true,
            TabUploadState::Partial { .. } => true,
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
            TabUploadState::Partial { at, .. } => now.duration_since(*at).as_secs_f32() < 1.2,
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
            self.doc_sync_interval_secs =
                clamp_cloud_doc_sync_interval_secs(cfg.cloud_doc_sync_interval_secs);
            self.doc_sync_folder = cfg.cloud_doc_sync_folder.trim().to_string();
            self.conflict_policy = cfg.cloud_conflict_policy.clone();
            self.push_prefs_to_worker();
        }
        let want = if cfg.cloud_active_provider.is_empty() {
            "official".to_string()
        } else {
            cfg.cloud_active_provider.clone()
        };
        if want != self.primary_id() {
            let old_primary = self.primary_id().to_string();
            let norm = if want == "official" {
                String::new()
            } else {
                want
            };
            self.primary = norm.clone();
            // 用户原来正看着旧主云盘时，跟随切到新主云盘；如果正查看某台备份则保持当前查看。
            if self.active_id() == old_primary {
                self.active = norm;
                self.cwd.clear();
                self.files.clear();
                self.inline = InlineEdit::default();
                self.refresh();
            }
            self.local_sync_last_scan_ms = 0;
            self.push_replication_targets();
        }
    }

    /// 打开「分享链接」弹窗并拉取分享列表。
    pub fn share_space_open(&mut self) {
        self.share_space.open = true;
        self.share_space.error = None;
        self.share_space.notice = None;
        self.share_space.base_url = self
            .official
            .as_ref()
            .map(|o| o.base_url.trim_end_matches('/').to_string())
            .unwrap_or_default();
        self.refresh_share_space();
    }

    /// 从文件右键「分享」进入：预填该文件并打开分享面板。
    pub fn share_space_open_for_file(&mut self, file_id: &str, name: &str) {
        self.share_space_open();
        self.share_space.share_file_id = file_id.to_string();
        self.share_space.share_file_name = name.to_string();
    }

    pub fn share_space_close(&mut self) {
        self.share_space.open = false;
        self.share_space.error = None;
        self.share_space.notice = None;
    }

    /// 只刷新分享链接列表（「分享链接」弹窗用）。
    pub fn refresh_share_space(&mut self) {
        self.share_space.loading = true;
        self.share_space_call("share_list", serde_json::json!({}));
    }

    /// 首次进入「团队空间」页面时按需拉取一次数据。
    pub fn ensure_team_space_loaded(&mut self) {
        if self.share_space.team_loaded {
            return;
        }
        self.share_space.team_loaded = true;
        self.refresh_team_space();
    }

    /// 刷新「团队空间」页面：空间列表、当前空间成员 / 邀请 / 文件。
    pub fn refresh_team_space(&mut self) {
        self.share_space.loading = true;
        self.share_space.error = None;
        self.share_space.base_url = self
            .official
            .as_ref()
            .map(|o| o.base_url.trim_end_matches('/').to_string())
            .unwrap_or_default();
        self.share_space_call("space_list", serde_json::json!({}));
        if let Some(sid) = self.share_space.space_id.clone() {
            self.share_space_call("space_members", serde_json::json!({"space_id": sid}));
            self.share_space_call("space_invite_list", serde_json::json!({"space_id": sid}));
            self.share_space_call(
                "space_files_list",
                serde_json::json!({"space_id": sid, "prefix": "", "recursive": true}),
            );
        }
    }

    /// 发送一条第三轮 API 请求（仅官方云盘支持）。
    pub fn share_space_call(&mut self, op: &str, params: serde_json::Value) {
        self.send(CloudRequest::ApiCall {
            provider_id: OFFICIAL_PROVIDER_ID.to_string(),
            op: op.to_string(),
            params,
        });
    }

    /// 切换当前团队空间并拉取其成员 / 邀请 / 文件。
    pub fn select_space(&mut self, space_id: Option<String>) {
        self.share_space.space_id = space_id.clone();
        self.share_space.members.clear();
        self.share_space.invites.clear();
        self.share_space.space_files.clear();
        self.share_space.invite_link = None;
        if let Some(sid) = space_id {
            self.share_space_call("space_members", serde_json::json!({"space_id": sid}));
            self.share_space_call("space_invite_list", serde_json::json!({"space_id": sid}));
            self.share_space_call(
                "space_files_list",
                serde_json::json!({"space_id": sid, "prefix": "", "recursive": true}),
            );
        }
    }

    /// 按当前表单创建分享链接（个人云盘文件）。
    pub fn submit_share_create(&mut self) {
        let file_id = self.share_space.share_file_id.trim().to_string();
        if file_id.is_empty() {
            self.share_space.error =
                Some("请先填写要分享的文件 ID（可从文件右键「分享」进入）".into());
            return;
        }
        let mut req = serde_json::json!({
            "file_id": file_id,
            "scope_kind": "personal",
            "allow_download": self.share_space.share_allow_download,
        });
        let pwd = self.share_space.share_password.trim();
        if !pwd.is_empty() {
            req["password"] = serde_json::json!(pwd);
        }
        let hrs = self.share_space.share_expires_hours.trim();
        if let Ok(h) = hrs.parse::<i64>() {
            if h > 0 {
                req["expires_in_seconds"] = serde_json::json!(h * 3600);
            }
        }
        let maxd = self.share_space.share_max_downloads.trim();
        if let Ok(n) = maxd.parse::<i32>() {
            if n > 0 {
                req["max_downloads"] = serde_json::json!(n);
            }
        }
        self.share_space.error = None;
        self.share_space.notice = None;
        self.share_space_call("share_create", serde_json::json!({"req": req}));
    }

    /// 创建团队空间。
    pub fn submit_space_create(&mut self) {
        let name = self.share_space.new_space_name.trim().to_string();
        if name.is_empty() {
            self.share_space.error = Some("请输入团队空间名称".into());
            return;
        }
        let desc = self.share_space.new_space_desc.trim().to_string();
        self.share_space.error = None;
        self.share_space_call(
            "space_create",
            serde_json::json!({"name": name, "description": desc}),
        );
    }

    /// 为当前空间创建邀请链接。
    pub fn submit_invite_create(&mut self) {
        let Some(sid) = self.share_space.space_id.clone() else {
            self.share_space.error = Some("请先选择一个团队空间".into());
            return;
        };
        let mut params = serde_json::json!({
            "space_id": sid,
            "role": if self.share_space.invite_role.is_empty() { "viewer" } else { self.share_space.invite_role.as_str() },
        });
        if let Ok(n) = self.share_space.invite_max_uses.trim().parse::<i64>() {
            if n > 0 {
                params["max_uses"] = serde_json::json!(n);
            }
        }
        self.share_space.error = None;
        self.share_space_call("space_invite_create", params);
    }

    /// 接受邀请 token 加入团队空间。
    pub fn submit_invite_accept(&mut self) {
        let token = self.share_space.invite_token_input.trim().to_string();
        if token.is_empty() {
            self.share_space.error = Some("请粘贴邀请链接中的令牌".into());
            return;
        }
        self.share_space.error = None;
        self.share_space_call("space_invite_accept", serde_json::json!({"token": token}));
    }

    /// 把相对分享 / 邀请链接拼成完整 URL。
    pub fn share_abs_url(&self, rel: &str) -> String {
        if rel.starts_with("http://") || rel.starts_with("https://") {
            rel.to_string()
        } else {
            format!("{}{}", self.share_space.base_url, rel)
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
                self.reset_team_space_cache();
            }
            Some(a) => {
                let key = format!("{}|{}|{}", a.base_url, a.token, a.device_name);
                if self.official_registered.as_deref() != Some(key.as_str()) {
                    self.reset_team_space_cache();
                    self.send(CloudRequest::RegisterOfficial {
                        base_url: a.base_url.clone(),
                        token: a.token.clone(),
                        device_id: self.device_id.clone(),
                        device_name: a.device_name.clone(),
                    });
                    self.official_registered = Some(key);
                    // 注册后立刻探测一次：已初始化则恢复就绪状态，未初始化才显示「初始化」引导
                    self.workspace.remove("official");
                    self.send(CloudRequest::InspectWorkspace {
                        provider_id: "official".into(),
                    });
                }
                self.official = Some(a);
            }
        }
    }

    /// 账号登录态切换时清空团队空间缓存，回到页面后重新拉取。
    fn reset_team_space_cache(&mut self) {
        let ss = &mut self.share_space;
        ss.team_loaded = false;
        ss.spaces.clear();
        ss.space_id = None;
        ss.members.clear();
        ss.invites.clear();
        ss.space_files.clear();
        ss.invite_link = None;
        ss.error = None;
        ss.notice = None;
    }

    /// 重新加载 providers.json 并把新出现的自定义云盘注册进后台线程。
    pub fn sync_providers_from_store(&mut self) {
        let stamp = std::fs::metadata(self.paths.providers_file())
            .and_then(|m| m.modified())
            .ok();
        if stamp == self.store_stamp && !self.providers.is_empty() {
            // 仍然确保每个提供方都注册过
        } else {
            let (pf, list) = store::load(&self.paths);
            self.providers = list;
            self.official_backup = pf.official_backup;
            self.provider_backups = pf
                .providers
                .iter()
                .map(|sp| (sp.config.id.clone(), sp.backup))
                .collect();
            self.store_stamp = stamp;
            self.push_replication_targets();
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
            // 注册后探测云端已有用户云目录，避免重启后已初始化的云盘被误判为未初始化
            self.send(CloudRequest::InspectWorkspace {
                provider_id: cfg.id.clone(),
            });
        }
    }

    /// 保存提供方列表到 providers.json（并让后台线程注册）。
    pub fn save_providers(&mut self) {
        let list: Vec<(ProviderConfig, String, bool)> = self
            .providers
            .iter()
            .filter(|(c, _)| !c.is_official())
            .map(|(c, s)| {
                let backup = self.provider_backups.get(&c.id).copied().unwrap_or(false);
                (c.clone(), s.clone(), backup)
            })
            .collect();
        let official_backup = !self.primary.is_empty() && self.official_backup;
        if let Err(e) = store::save(&self.paths, self.primary_id(), official_backup, &list) {
            self.last_error = Some(format!("保存云盘配置失败：{e}"));
        }
        self.store_stamp = std::fs::metadata(self.paths.providers_file())
            .and_then(|m| m.modified())
            .ok();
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
        self.push_replication_targets();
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
            self.provider_backups.entry(id.clone()).or_insert(false);
        }
        self.save_providers();
    }

    /// 删除本机配置（不删除云端文件）。
    pub fn remove_provider(&mut self, id: &str) {
        self.providers.retain(|(c, _)| c.id != id);
        self.registered.retain(|x| x != id);
        self.provider_backups.remove(id);
        self.backup_errors.remove(id);
        if self.primary == id {
            self.primary.clear();
        }
        if self.active == id {
            self.active = self.primary.clone();
            self.cwd.clear();
            self.files.clear();
            self.refresh();
        }
        let _ = self.index_rep_remove_target(id);
        self.save_providers();
    }

    fn index_rep_remove_target(&mut self, _id: &str) {
        // 复制任务清理由后台 SetReplicationTargets 自动完成（目标不在 backups 列表里会丢弃任务）。
    }

    /// 切换当前查看的云盘（只影响云盘页浏览，不改变主云盘与自动同步目标）。
    pub fn set_active(&mut self, id: &str, _cfg: &mut Config) {
        self.set_view(id);
    }

    pub fn set_view(&mut self, id: &str) {
        let norm = if id == markd_core_cloud::model::OFFICIAL_PROVIDER_ID || id.is_empty() {
            String::new()
        } else {
            id.to_string()
        };
        if self.active == norm {
            return;
        }
        self.active = norm;
        self.cwd.clear();
        self.files.clear();
        self.inline = InlineEdit::default();
        self.item_menu = None;
        self.blank_menu = None;
        self.transfer_dialog = None;
        self.delete_dialog = None;
        self.tag_dialog = None;
        self.history_dialog = None;
        self.sync_state = SyncState::default();
        self.cloud_scope = CloudScope::Files;
        self.all_files.clear();
        self.trash_entries.clear();
        self.trash_confirm_purge = None;
        self.trash_confirm_empty = false;
        self.batch_selected.clear();
        self.batch_delete_dialog = None;
        self.transfer_dialog = None;
        self.version_diff = None;
        self.diff_target = None;
        self.diff_buf.clear();
        self.refresh();
    }

    /// 在设置页把某个云盘设为主云盘：更新配置、停用其备份身份并通知后台复制目标。
    pub fn set_primary(&mut self, id: &str, cfg: &mut Config) {
        let norm = if id == markd_core_cloud::model::OFFICIAL_PROVIDER_ID || id.is_empty() {
            String::new()
        } else {
            id.to_string()
        };
        let old_primary = self.primary.clone();
        if norm == old_primary {
            return;
        }
        self.primary = norm.clone();
        cfg.cloud_active_provider = norm.clone();
        self.provider_backups.insert(norm.clone(), false);
        // 原主云盘若仍在本机配置里，自动转为备份目标（用户可随后在设置页关闭）。
        let old_primary_norm = if old_primary.is_empty() {
            "official".to_string()
        } else {
            old_primary.clone()
        };
        if old_primary_norm == "official" {
            if norm != "official" {
                self.official_backup = true;
            }
        } else if old_primary_norm != norm
            && self.providers.iter().any(|(c, _)| c.id == old_primary_norm)
        {
            self.provider_backups.insert(old_primary_norm.clone(), true);
        }
        if self.active == old_primary || self.active.is_empty() {
            self.active = norm;
            self.cwd.clear();
            self.files.clear();
            self.inline = InlineEdit::default();
            self.refresh();
        }
        self.local_sync_last_scan_ms = 0;
        self.save_providers();
        for target in self.backup_targets() {
            self.send(CloudRequest::BackfillReplication { target });
        }
    }

    /// 设置官方云盘是否作为备份目标。
    pub fn set_official_backup(&mut self, enabled: bool) {
        if self.is_official_primary() || self.official_backup == enabled {
            return;
        }
        self.official_backup = enabled;
        self.save_providers();
        if enabled {
            self.send(CloudRequest::BackfillReplication {
                target: markd_core_cloud::model::OFFICIAL_PROVIDER_ID.to_string(),
            });
        }
    }

    /// 设置某个自定义云盘是否参与多服务器备份。
    pub fn set_provider_backup(&mut self, id: &str, enabled: bool) {
        if id == self.primary_id() {
            return;
        }
        let prev = self.provider_backups.get(id).copied().unwrap_or(false);
        if prev == enabled {
            return;
        }
        self.provider_backups.insert(id.to_string(), enabled);
        if enabled {
            self.backup_errors.remove(id);
        }
        self.save_providers();
        if enabled {
            self.send(CloudRequest::BackfillReplication {
                target: id.to_string(),
            });
        }
    }

    /// 立即重试全部失败的复制任务。
    pub fn retry_replication(&mut self) {
        self.send(CloudRequest::RetryReplication);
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
        self.refresh_listing();
        // 每次刷新同时探测云目录状态：云端已经初始化过时恢复「就绪」，不再误报未初始化。
        self.send(CloudRequest::InspectWorkspace {
            provider_id: pid.clone(),
        });
        self.send(CloudRequest::ListAll {
            provider_id: pid.clone(),
        });
        self.send(CloudRequest::RefreshQuota {
            provider_id: pid.clone(),
        });
        self.send(CloudRequest::ListTrash { provider_id: pid });
    }

    /// 只重新拉取当前目录列表与同步状态（不触发云目录状态探测，供探测回调内部使用）。
    fn refresh_listing(&mut self) {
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
        self.send(CloudRequest::ListLocal {
            provider_id: pid.clone(),
        });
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
        self.cloud_scope = CloudScope::Files;
        self.batch_selected.clear();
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
        self.last_sync_detail = None;
        self.send(CloudRequest::SyncNow {
            provider_id: pid.clone(),
        });
        self.push_transfer(&pid, "同步", "手动同步".into(), "拉取并上传变更".into());
    }

    pub fn init_workspace(&mut self) {
        if self.reject_if_read_only() {
            return;
        }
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
        if let Some(meta) = self
            .files
            .iter()
            .chain(self.all_files.iter())
            .find(|f| f.file_id == file_id)
            .cloned()
        {
            self.record_recent(&pid, &meta);
        }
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
                provider_id: pid.clone(),
                file_id: file_id.to_string(),
            });
            self.push_transfer(
                &pid,
                "下载",
                format!("下载 {}", meta.name),
                format!("保存到 {}", dst_dir.display()),
            );
        }
    }

    /// 打开「上传到文件夹」确认面板：选择一个或多个本机文件。
    pub fn begin_upload_files(&mut self, sources: Vec<PathBuf>) {
        if self.reject_if_read_only() || sources.is_empty() {
            return;
        }
        let pid = self.active_id().to_string();
        if pid == OFFICIAL_PROVIDER_ID {
            let md: Vec<&PathBuf> = sources
                .iter()
                .filter(|p| {
                    p.file_name()
                        .is_some_and(|n| is_markdown_name(&n.to_string_lossy()))
                })
                .collect();
            if md.is_empty() {
                self.last_error = None;
                self.last_notice = Some(OFFICIAL_MARKDOWN_UPLOAD_NOTICE.to_string());
                return;
            }
        }
        self.open_upload_dialog(sources, false);
    }

    /// 兼容入口：单个本机文件也走「上传到文件夹」确认，不直接上传。
    pub fn upload_file(&mut self, path: PathBuf) {
        self.begin_upload_files(vec![path]);
    }

    /// 打开「上传到文件夹」确认面板：选择一个本机文件夹（递归保留结构）。
    pub fn begin_upload_dir(&mut self, dir: PathBuf) {
        if self.reject_if_read_only() {
            return;
        }
        if self.active_id() == OFFICIAL_PROVIDER_ID {
            self.last_error = None;
            self.last_notice =
                Some("官方云盘仅支持上传 Markdown 文件，文件夹中的其他格式会自动跳过".into());
        }
        self.open_upload_dialog(vec![dir], true);
    }

    /// 兼容入口：上传文件夹同样先进入确认面板。
    pub fn upload_dir(&mut self, dir: PathBuf) {
        self.begin_upload_dir(dir);
    }

    fn open_upload_dialog(&mut self, sources: Vec<PathBuf>, from_folder: bool) {
        let pid = self.active_id().to_string();
        let target = self
            .last_upload_dirs
            .get(&pid)
            .cloned()
            .unwrap_or_else(|| self.cwd.clone());
        self.upload_dialog = Some(UploadDialog {
            sources,
            target_parent: target,
            keep_root_folder: from_folder,
            conflict: UploadConflictPolicy::KeepBoth,
            new_folder: None,
            new_folder_fresh: false,
        });
        self.inline.new_folder = None;
        self.inline.new_file = None;
        self.request_folders();
    }

    /// 在「上传到文件夹」面板里：于当前选中的目标目录下现场新建文件夹并切过去。
    pub fn create_folder_in_upload_dialog(&mut self, name: &str) -> bool {
        if self.reject_if_read_only() {
            return false;
        }
        let name = name.trim().to_string();
        if let Err(e) = markd_core_cloud::model::validate_name(&name) {
            self.last_error = Some(e.to_string());
            return false;
        }
        let pid = self.active_id().to_string();
        let Some(d) = self.upload_dialog.as_mut() else {
            return false;
        };
        let parent = d.target_parent.clone();
        d.target_parent = join_rel(&parent, &name);
        d.new_folder = None;
        d.new_folder_fresh = false;
        self.last_error = None;
        self.send(CloudRequest::Mkdir {
            provider_id: pid,
            parent,
            name,
        });
        self.request_folders();
        true
    }

    /// 确认「上传到文件夹」面板：后台读取本机内容并上传到选定目录。
    pub fn confirm_upload_dialog(&mut self) {
        if self.reject_if_read_only() {
            return;
        }
        let Some(dlg) = self.upload_dialog.take() else {
            return;
        };
        if dlg.sources.is_empty() {
            return;
        }
        let pid = self.active_id().to_string();
        let target = markd_core_cloud::model::normalize_rel(&dlg.target_parent)
            .unwrap_or_else(|_| dlg.target_parent.trim().to_string());
        self.last_upload_dirs.insert(pid.clone(), target.clone());
        self.last_error = None;
        self.last_notice = Some(if target.is_empty() {
            format!("正在上传到「{}」根目录…", self.provider_label(&pid))
        } else {
            format!("正在上传到「{target}」…")
        });
        self.ensure_handle();
        self.uploading += 1;
        let n = dlg.sources.len();
        let dest_label = if target.is_empty() {
            "根目录".to_string()
        } else {
            format!("「{target}」")
        };
        self.send(CloudRequest::UploadLocal {
            provider_id: pid.clone(),
            sources: dlg.sources,
            target_parent: target,
            keep_root_folder: dlg.keep_root_folder,
            conflict: dlg.conflict,
        });
        self.push_transfer(
            &pid,
            "上传",
            format!("上传 {n} 项"),
            format!("目标：{dest_label}"),
        );
    }

    /// 在当前目录新建一个空的 Markdown 文件；成功后自动打开成编辑器标签页。
    pub fn create_file(&mut self, name: String) {
        if self.reject_if_read_only() {
            return;
        }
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
        self.last_notice = Some(format!(
            "已复制「{name}」，到目标文件夹空白处右键选择「粘贴」"
        ));
    }

    /// 空白处右键「粘贴」：把剪贴板里的条目复制到当前目录。
    pub fn paste_clipboard(&mut self) {
        if self.reject_if_read_only() {
            return;
        }
        let Some(c) = self.cloud_clipboard.clone() else {
            return;
        };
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

    /// 左侧目录树按需加载：同一个云盘只加载一次，变更后再失效重拉。
    pub fn ensure_folder_tree_loaded(&mut self) {
        let pid = self.active_id().to_string();
        if self.folder_choices_loading
            || self.folder_tree_loaded_for.as_deref() == Some(pid.as_str())
        {
            return;
        }
        self.folder_choices_loading = true;
        self.folder_tree_loaded_for = Some(pid.clone());
        self.send(CloudRequest::ListFolders { provider_id: pid });
    }

    /// 目录发生增删改后让目录树下次进入页面时重新拉取。
    pub fn invalidate_folder_tree(&mut self) {
        self.folder_tree_loaded_for = None;
    }

    /// 打开「移动到 / 复制到」对话框并开始加载目录列表。
    pub fn open_transfer_dialog(
        &mut self,
        mode: TransferMode,
        file_id: &str,
        name: &str,
        is_dir: bool,
    ) {
        let source_rel = self.rel_in_cwd(name);
        self.transfer_dialog = Some(TransferDialog {
            mode,
            file_id: file_id.to_string(),
            name: name.to_string(),
            is_dir,
            source_rel: source_rel.clone(),
            target: String::new(),
            items: vec![BatchItem {
                file_id: file_id.to_string(),
                name: name.to_string(),
                is_dir,
                rel: source_rel,
            }],
        });
        self.request_folders();
    }

    /// 打开批量「移动到 / 复制到」对话框。
    pub fn open_batch_transfer_dialog(&mut self, mode: TransferMode, items: Vec<BatchItem>) {
        if items.is_empty() {
            return;
        }
        let first = items[0].clone();
        let name = if items.len() == 1 {
            first.name.clone()
        } else {
            format!("{} 等 {} 项", first.name, items.len())
        };
        self.transfer_dialog = Some(TransferDialog {
            mode,
            file_id: first.file_id.clone(),
            name,
            is_dir: first.is_dir,
            source_rel: first.rel.clone(),
            target: String::new(),
            items,
        });
        self.request_folders();
    }

    /// 确认移动 / 复制到选定目录。
    pub fn confirm_transfer(&mut self, dest_parent: String) {
        if self.reject_if_read_only() {
            return;
        }
        let Some(d) = self.transfer_dialog.take() else {
            return;
        };
        let pid = self.active_id().to_string();
        let items = if d.items.is_empty() {
            vec![BatchItem {
                file_id: d.file_id.clone(),
                name: d.name.clone(),
                is_dir: d.is_dir,
                rel: d.source_rel.clone(),
            }]
        } else {
            d.items.clone()
        };
        let op = match d.mode {
            TransferMode::Move => BatchOp::Move,
            TransferMode::Copy => BatchOp::Copy,
        };
        let verb = match d.mode {
            TransferMode::Move => "移动",
            TransferMode::Copy => "复制",
        };
        let target_label = if dest_parent.trim().is_empty() {
            "根目录".to_string()
        } else {
            format!("「{dest_parent}」")
        };
        if items.len() == 1 {
            let item = &items[0];
            self.last_notice = Some(format!("正在{verb}「{}」到{target_label}…", item.name));
            match d.mode {
                TransferMode::Move => self.send(CloudRequest::Rename {
                    provider_id: pid.clone(),
                    file_id: item.file_id.clone(),
                    parent: dest_parent,
                    name: item.name.clone(),
                }),
                TransferMode::Copy => self.send(CloudRequest::CopyEntry {
                    provider_id: pid.clone(),
                    file_id: item.file_id.clone(),
                    dest_parent,
                }),
            }
        } else {
            self.last_notice = Some(format!("正在{verb} {} 项到{target_label}…", items.len()));
            self.send(CloudRequest::BatchOperate {
                provider_id: pid.clone(),
                op,
                file_ids: items.iter().map(|i| i.file_id.clone()).collect(),
                dest_parent,
            });
            self.batch_selected.clear();
        }
        self.push_transfer(
            &pid,
            verb,
            format!("{verb} {} 项", items.len()),
            format!("目标：{target_label}"),
        );
    }

    /// 批量下载到本地目录（目录递归，保留结构）。
    pub fn batch_download(&mut self, file_id: &str, dst_dir: std::path::PathBuf) {
        let pid = self.active_id().to_string();
        self.last_notice = Some("正在下载到本地…".into());
        let name = self
            .files
            .iter()
            .chain(self.all_files.iter())
            .find(|f| f.file_id == file_id)
            .map(|f| f.name.clone())
            .unwrap_or_else(|| "文件夹".into());
        self.send(CloudRequest::DownloadFolder {
            provider_id: pid.clone(),
            file_id: file_id.to_string(),
            dst_dir: dst_dir.clone(),
        });
        self.push_transfer(
            &pid,
            "下载",
            format!("下载文件夹 {name}"),
            format!("保存到 {}", dst_dir.display()),
        );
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
            format!(
                "已保存标签：{}",
                tags.iter()
                    .map(|t| format!("#{t}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            )
        });
    }

    pub fn create_folder(&mut self, name: String) {
        if self.reject_if_read_only() {
            return;
        }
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

    /// 把条目移动到指定云端目录（拖到目录树节点 / 文件夹行）。
    pub fn move_entry_to_folder(
        &mut self,
        file_id: &str,
        name: &str,
        is_dir: bool,
        source_rel: &str,
        dest_parent: &str,
    ) {
        if self.reject_if_read_only() {
            return;
        }
        let dest = dest_parent.trim().trim_matches('/').to_string();
        let current_parent = markd_core_cloud::model::parent_rel(source_rel);
        if dest == current_parent {
            return;
        }
        if is_dir {
            let prefix = format!("{source_rel}/");
            if dest == source_rel || dest.starts_with(&prefix) {
                self.last_notice = Some("不能把文件夹移动到它自己或子文件夹里".into());
                return;
            }
        }
        let pid = self.active_id().to_string();
        self.last_notice = Some(if dest.is_empty() {
            format!("正在移动「{name}」到根目录…")
        } else {
            format!("正在移动「{name}」到「{dest}」…")
        });
        self.send(CloudRequest::Rename {
            provider_id: pid,
            file_id: file_id.to_string(),
            parent: dest,
            name: name.to_string(),
        });
    }

    pub fn rename_entry(&mut self, file_id: &str, new_name: String) {
        if self.reject_if_read_only() {
            return;
        }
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
        if self.reject_if_read_only() {
            return;
        }
        let pid = self.active_id().to_string();
        self.inline.delete_confirm = None;
        self.send(CloudRequest::Delete {
            provider_id: pid,
            file_id: file_id.to_string(),
        });
    }

    // ── 收藏 / 最近访问 / 多选 / 批量操作 / 回收站 / 传输中心 ──────

    pub fn save_favorites(&self) {
        let path = self.paths.root().join("favorites.json");
        let _ = std::fs::create_dir_all(self.paths.root());
        if let Ok(json) = serde_json::to_string_pretty(&self.favorites) {
            let _ = std::fs::write(path, json);
        }
        // 主数据源：SQLite（失败不阻塞界面，JSON 仍保留为只读备份）
        if let Ok(idx) = markd_core_cloud::index::Index::open(&self.paths.index_db()) {
            for (pid, ids) in &self.favorites {
                let _ = idx.favorites_replace(pid, ids);
            }
        }
    }

    pub fn save_recent(&self) {
        let path = self.paths.root().join("recent.json");
        let _ = std::fs::create_dir_all(self.paths.root());
        if let Ok(json) = serde_json::to_string_pretty(&self.recent) {
            let _ = std::fs::write(path, json);
        }
        if let Ok(idx) = markd_core_cloud::index::Index::open(&self.paths.index_db()) {
            let mut by_provider: HashMap<String, Vec<(String, i64)>> = HashMap::new();
            for r in &self.recent {
                by_provider
                    .entry(r.provider_id.clone())
                    .or_default()
                    .push((r.file_id.clone(), r.at_ms));
            }
            for (pid, rows) in by_provider {
                let _ = idx.recent_replace(&pid, &rows);
            }
        }
    }

    pub fn is_favorite(&self, file_id: &str) -> bool {
        self.favorites
            .get(self.active_id())
            .is_some_and(|v| v.iter().any(|id| id == file_id))
    }

    pub fn toggle_favorite(&mut self, file_id: &str, name: &str) {
        let pid = self.active_id().to_string();
        let list = self.favorites.entry(pid).or_default();
        if let Some(pos) = list.iter().position(|id| id == file_id) {
            list.remove(pos);
            self.last_notice = Some(format!("已取消收藏「{name}」"));
        } else {
            list.push(file_id.to_string());
            self.last_notice = Some(format!("已收藏「{name}」"));
        }
        self.save_favorites();
    }

    /// 从当前云盘的全盘索引 / 当前列表中查元数据。
    pub fn meta_by_id(&self, file_id: &str) -> Option<CloudFileMeta> {
        self.all_files
            .iter()
            .chain(self.files.iter())
            .find(|f| f.file_id == file_id && !f.deleted)
            .cloned()
    }

    pub fn record_recent(&mut self, provider_id: &str, meta: &CloudFileMeta) {
        self.recent
            .retain(|r| !(r.provider_id == provider_id && r.file_id == meta.file_id));
        self.recent.insert(
            0,
            RecentEntry {
                provider_id: provider_id.to_string(),
                file_id: meta.file_id.clone(),
                name: meta.name.clone(),
                rel: meta.rel_path(),
                is_dir: meta.is_dir(),
                at_ms: now_millis(),
            },
        );
        self.recent.truncate(60);
        self.save_recent();
    }

    pub fn clear_recent(&mut self) {
        self.recent.clear();
        if let Ok(idx) = markd_core_cloud::index::Index::open(&self.paths.index_db()) {
            let _ = idx.recent_clear(self.active_id());
        }
        self.save_recent();
    }

    /// 收藏视图用的元数据列表（按全盘索引解析，不存在的条目自动跳过）。
    pub fn favorite_metas(&self) -> Vec<CloudFileMeta> {
        let ids = self
            .favorites
            .get(self.active_id())
            .cloned()
            .unwrap_or_default();
        ids.iter().filter_map(|id| self.meta_by_id(id)).collect()
    }

    /// 最近访问视图用的元数据列表（当前云盘，按时间倒序）。
    pub fn recent_metas(&self) -> Vec<CloudFileMeta> {
        let pid = self.active_id();
        self.recent
            .iter()
            .filter(|r| r.provider_id == pid)
            .filter_map(|r| self.meta_by_id(&r.file_id))
            .collect()
    }

    /// 切换多选状态。
    pub fn toggle_batch_select(&mut self, file_id: &str) {
        if !self.batch_selected.remove(file_id) {
            self.batch_selected.insert(file_id.to_string());
        }
    }

    pub fn clear_batch_selection(&mut self) {
        self.batch_selected.clear();
    }

    /// 把当前多选集合解析成批量条目（按当前视图的可见顺序优先）。
    pub fn selected_batch_items(&self) -> Vec<BatchItem> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for m in self.files.iter().chain(self.all_files.iter()) {
            if self.batch_selected.contains(&m.file_id) && seen.insert(m.file_id.clone()) {
                out.push(BatchItem {
                    file_id: m.file_id.clone(),
                    name: m.name.clone(),
                    is_dir: m.is_dir(),
                    rel: m.rel_path(),
                });
            }
        }
        for id in &self.batch_selected {
            if seen.insert(id.clone()) {
                if let Some(m) = self.meta_by_id(id) {
                    out.push(BatchItem {
                        file_id: m.file_id.clone(),
                        name: m.name.clone(),
                        is_dir: m.is_dir(),
                        rel: m.rel_path(),
                    });
                } else if let Some(r) = self.recent.iter().find(|r| &r.file_id == id) {
                    out.push(BatchItem {
                        file_id: id.clone(),
                        name: r.name.clone(),
                        is_dir: r.is_dir,
                        rel: r.rel.clone(),
                    });
                }
            }
        }
        out
    }

    /// 批量删除（移入回收站），进入确认对话框。
    pub fn open_batch_delete_dialog(&mut self) {
        let items = self.selected_batch_items();
        if items.is_empty() {
            return;
        }
        self.batch_delete_dialog = Some(BatchDeleteDialog { items });
    }

    /// 确认批量删除。
    pub fn confirm_batch_delete(&mut self) {
        if self.reject_if_read_only() {
            return;
        }
        let Some(dlg) = self.batch_delete_dialog.take() else {
            return;
        };
        if dlg.items.is_empty() {
            return;
        }
        let pid = self.active_id().to_string();
        let n = dlg.items.len();
        self.last_notice = Some(format!("正在将 {n} 项移入回收站…"));
        self.send(CloudRequest::BatchOperate {
            provider_id: pid.clone(),
            op: BatchOp::Delete,
            file_ids: dlg.items.iter().map(|i| i.file_id.clone()).collect(),
            dest_parent: String::new(),
        });
        self.push_transfer(
            &pid,
            "批量操作",
            format!("删除 {n} 项到回收站"),
            "可在回收站中恢复".into(),
        );
        self.batch_selected.clear();
    }

    /// 批量收藏 / 取消收藏。
    pub fn batch_toggle_favorite(&mut self) {
        let items = self.selected_batch_items();
        if items.is_empty() {
            return;
        }
        let pid = self.active_id().to_string();
        let list = self.favorites.entry(pid).or_default();
        let all_fav = items.iter().all(|i| list.iter().any(|id| id == &i.file_id));
        for i in &items {
            if all_fav {
                list.retain(|id| id != &i.file_id);
            } else if !list.iter().any(|id| id == &i.file_id) {
                list.push(i.file_id.clone());
            }
        }
        self.save_favorites();
        self.last_notice = Some(if all_fav {
            format!("已取消收藏 {} 项", items.len())
        } else {
            format!("已收藏 {} 项", items.len())
        });
        self.batch_selected.clear();
    }

    // ── 回收站 ─────────────────────────────────────────────────────

    pub fn set_cloud_scope(&mut self, scope: CloudScope) {
        if self.cloud_scope == scope {
            return;
        }
        self.cloud_scope = scope;
        self.batch_selected.clear();
        let pid = self.active_id().to_string();
        match scope {
            CloudScope::Trash => {
                self.trash_loading = true;
                self.send(CloudRequest::ListTrash { provider_id: pid });
            }
            CloudScope::Files => {}
            _ => {
                if self.all_files.is_empty() {
                    self.all_files_loading = true;
                    self.send(CloudRequest::ListAll { provider_id: pid });
                }
            }
        }
    }

    pub fn restore_trash(&mut self, file_id: &str, name: &str) {
        if self.reject_if_read_only() {
            return;
        }
        let pid = self.active_id().to_string();
        self.last_notice = Some(format!("正在恢复「{name}」…"));
        self.send(CloudRequest::RestoreTrash {
            provider_id: pid.clone(),
            file_id: file_id.to_string(),
        });
        self.push_transfer(&pid, "恢复", format!("恢复 {name}"), "从回收站恢复".into());
    }

    pub fn purge_trash(&mut self, file_id: &str) {
        let pid = self.active_id().to_string();
        self.send(CloudRequest::PurgeTrash {
            provider_id: pid,
            file_id: file_id.to_string(),
        });
    }

    pub fn empty_trash(&mut self) {
        let pid = self.active_id().to_string();
        self.last_notice = Some("正在清空回收站…".into());
        self.send(CloudRequest::EmptyTrash { provider_id: pid });
    }

    // ── 传输 / 任务中心 ─────────────────────────────────────────────

    pub fn push_transfer(
        &mut self,
        provider_id: &str,
        kind: &str,
        title: String,
        detail: String,
    ) -> u64 {
        self.transfer_seq = self.transfer_seq.wrapping_add(1);
        let id = self.transfer_seq;
        self.transfers.insert(
            0,
            TransferTaskUi {
                id,
                provider_id: provider_id.to_string(),
                kind: kind.to_string(),
                title,
                detail,
                state: TransferTaskState::Running,
                progress: None,
                at_ms: now_millis(),
            },
        );
        if self.transfers.len() > 80 {
            self.transfers.truncate(80);
        }
        id
    }

    pub fn finish_transfer(&mut self, kind: &str, ok: bool, detail: Option<String>) {
        if let Some(t) = self.transfers.iter_mut().find(|t| {
            t.kind == kind
                && matches!(
                    t.state,
                    TransferTaskState::Running | TransferTaskState::Queued
                )
        }) {
            t.state = if ok {
                TransferTaskState::Done
            } else {
                TransferTaskState::Failed
            };
            if let Some(d) = detail {
                t.detail = d;
            }
        }
    }

    pub fn clear_finished_transfers(&mut self) {
        self.transfers.retain(|t| {
            matches!(
                t.state,
                TransferTaskState::Running | TransferTaskState::Queued
            )
        });
    }

    /// 同步到本地的进度更新（`Progress` 事件）。
    pub fn update_download_progress(&mut self, file_id: &str, downloaded: u64, total: Option<u64>) {
        self.progress
            .insert(file_id.to_string(), (downloaded, total));
    }

    // ── 冲突中心 ────────────────────────────────────────────────────

    pub fn resolve_conflict(&mut self, idx: usize) {
        let Some(rec) = self.conflicts.get_mut(idx) else {
            return;
        };
        rec.resolved = true;
    }

    pub fn clear_resolved_conflicts(&mut self) {
        self.conflicts.retain(|c| !c.resolved);
    }

    // ── 历史版本对比 ────────────────────────────────────────────────

    /// 请求对比某个文件的两个版本（行级 diff）。
    pub fn compare_versions(&mut self, file_id: &str, from_rev: i64, to_rev: i64) {
        let pid = self.active_id().to_string();
        self.diff_target = Some((file_id.to_string(), from_rev, to_rev));
        self.diff_buf.clear();
        self.send(CloudRequest::ReadVersion {
            provider_id: pid.clone(),
            file_id: file_id.to_string(),
            rev: from_rev,
        });
        self.send(CloudRequest::ReadVersion {
            provider_id: pid,
            file_id: file_id.to_string(),
            rev: to_rev,
        });
    }

    fn maybe_compute_diff(&mut self, file_id: &str, rev: i64, text: String) {
        let Some((target_fid, from, to)) = self.diff_target.clone() else {
            return;
        };
        if target_fid != file_id || (rev != from && rev != to) {
            return;
        }
        self.diff_buf.insert(rev, text);
        if let (Some(a), Some(b)) = (self.diff_buf.get(&from), self.diff_buf.get(&to)) {
            let (lines, added, removed) = line_diff(a, b);
            self.version_diff = Some(VersionDiff {
                file_id: file_id.to_string(),
                from_rev: from,
                to_rev: to,
                lines,
                summary: format!("+{added} 行 / -{removed} 行"),
            });
            self.diff_target = None;
            self.diff_buf.clear();
        }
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
    pub fn export_file(
        &mut self,
        file_id: &str,
        rev: i64,
        name: &str,
        format: ExportFormat,
        dst: PathBuf,
    ) {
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
        if self
            .shortcuts
            .iter()
            .any(|s| s.provider_id == pid && s.file_id == file_id)
        {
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
        self.shortcuts
            .retain(|s| !(s.provider_id == pid && s.file_id == file_id));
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
        // 备份云盘是只读镜像：从备份云盘打开的只读副本不向上推送修改。
        if pid != self.primary_id() {
            return;
        }
        self.send(CloudRequest::NotifySaved {
            provider_id: pid,
            file_id,
        });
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

    /// 云盘右键 AI：仅对本地已打开/已缓存的 Markdown 副本生效；先校验与云端一致，
    /// 本地落后或冲突时提示先同步，不直接修改云端。返回事件并排队交给主应用。
    pub fn request_ai_file_action(
        &mut self,
        file_id: &str,
        name: &str,
        action: CloudAiFileAction,
    ) -> Option<CloudUiEvent> {
        if !is_markdown_name(name) {
            self.last_notice = Some("AI 功能仅支持 Markdown 文档".to_string());
            return None;
        }
        let pid = self.active_id().to_string();
        let meta = self
            .files
            .iter()
            .chain(self.all_files.iter())
            .find(|f| f.file_id == file_id)
            .cloned();
        let local = self
            .local_docs
            .local_path_for_file(&pid, file_id)
            .filter(|p| p.exists())
            .or_else(|| {
                let p = self.paths.work_file(&pid, file_id, name);
                p.exists().then_some(p)
            });
        let Some(path) = local else {
            self.last_notice = Some(
                "该文件还没有本地已打开或已缓存的副本：请先打开或同步到本地后再用 AI".to_string(),
            );
            return None;
        };
        if let Some(meta) = &meta {
            let disk = std::fs::read(&path).ok();
            let same = disk
                .as_ref()
                .map(|d| markd_core_cloud::paths::sha256_hex(d) == meta.hash)
                .unwrap_or(false);
            if !meta.hash.is_empty() && !same {
                self.last_notice =
                    Some("本地副本与云端版本不一致，请先同步后再使用 AI 整理".to_string());
                return None;
            }
        }
        let ev = CloudUiEvent::AiFile {
            path,
            name: name.to_string(),
            file_id: file_id.to_string(),
            action,
        };
        self.pending_cloud_ai.push(ev.clone());
        self.last_notice = Some(format!("已为「{name}」准备 AI 指令…"));
        Some(ev)
    }

    // ── 事件 ──────────────────────────────────────────────────────────

    /// 每帧调用：消化后台事件、同步 providers.json，返回需要主应用响应的事件。
    pub fn poll(&mut self, ctx: &egui::Context) -> Vec<CloudUiEvent> {
        self.sync_providers_from_store();
        let mut out = std::mem::take(&mut self.pending_cloud_ai);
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
                    // 列表重新拉取成功说明服务已恢复：清掉上一次的离线 / 网络错误红条，避免恢复后仍残留报错。
                    if self.last_error.as_deref().is_some_and(is_network_failure) {
                        self.last_error = None;
                    }
                    if self.refresh_reveal_pending {
                        self.refresh_reveal_pending = false;
                        self.list_reveal_start = Some(std::time::Instant::now());
                    }
                }
            }
            CloudEvent::LocalListed {
                provider_id,
                entries,
            } => {
                if provider_id == self.active_id() {
                    self.cached_ids = entries.into_iter().map(|e| e.0).collect();
                }
            }
            CloudEvent::Opened {
                provider_id,
                file_id,
                path,
                from_cache,
            } => {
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
                            self.finish_transfer(
                                "下载",
                                true,
                                Some(format!("已保存到 {}", target.display())),
                            );
                            out.push(CloudUiEvent::Downloaded {
                                file_id,
                                path: target,
                            });
                        }
                        Err(e) => {
                            self.last_error = Some(format!("保存到目标目录失败：{e}"));
                        }
                    }
                    return;
                }
                if provider_id == self.active_id() {
                    out.push(CloudUiEvent::OpenRequested {
                        path,
                        file_id,
                        from_cache,
                    });
                }
            }
            CloudEvent::Placeholder {
                provider_id,
                file_id,
                meta,
            } => {
                if provider_id == self.active_id() {
                    self.pending_open.insert(file_id, meta);
                }
            }
            CloudEvent::Progress {
                provider_id,
                file_id,
                downloaded,
                total,
            } => {
                if provider_id == self.active_id() {
                    self.progress.insert(file_id.clone(), (downloaded, total));
                    if let Some(t) = self.transfers.iter_mut().find(|t| {
                        t.kind == "下载"
                            && t.title.contains("下载")
                            && matches!(
                                t.state,
                                TransferTaskState::Running | TransferTaskState::Queued
                            )
                    }) {
                        t.progress = total.map(|tot| (downloaded, tot.max(downloaded)));
                    }
                    if total.is_some_and(|t| downloaded >= t) {
                        self.finish_transfer("下载", true, None);
                    }
                }
            }
            CloudEvent::ApiResult {
                provider_id,
                op,
                data,
            } => {
                if provider_id == OFFICIAL_PROVIDER_ID || provider_id == self.active_id() {
                    let ui = &mut self.share_space;
                    match op.as_str() {
                        "share_list" => {
                            ui.loading = false;
                            ui.shares = data
                                .get("shares")
                                .and_then(|v| v.as_array())
                                .cloned()
                                .unwrap_or_default();
                        }
                        "share_create" => {
                            ui.loading = false;
                            let rel = data.get("url").and_then(|v| v.as_str()).unwrap_or("");
                            if !rel.is_empty() {
                                let abs = if ui.base_url.is_empty() {
                                    rel.to_string()
                                } else {
                                    format!("{}{}", ui.base_url, rel)
                                };
                                ui.created_url = Some(abs.clone());
                                ui.notice = Some(format!("分享链接已创建：{abs}"));
                            } else {
                                ui.notice = Some("分享链接已创建".into());
                            }
                            self.share_space_call("share_list", serde_json::json!({}));
                        }
                        "share_update" | "share_revoke" | "share_delete" => {
                            ui.loading = false;
                            ui.notice = Some(match op.as_str() {
                                "share_update" => "分享设置已更新".into(),
                                "share_revoke" => "分享链接已撤销".into(),
                                _ => "分享记录已删除".into(),
                            });
                            self.share_space_call("share_list", serde_json::json!({}));
                        }
                        "space_list" => {
                            ui.loading = false;
                            ui.spaces = data
                                .get("spaces")
                                .and_then(|v| v.as_array())
                                .cloned()
                                .unwrap_or_default();
                        }
                        "space_create" => {
                            ui.loading = false;
                            ui.new_space_name.clear();
                            ui.new_space_desc.clear();
                            ui.notice = Some("团队空间已创建".into());
                            self.share_space_call("space_list", serde_json::json!({}));
                        }
                        "space_update" | "space_delete" | "space_leave" | "space_transfer" => {
                            ui.loading = false;
                            ui.notice = Some(match op.as_str() {
                                "space_update" => "团队空间已更新".into(),
                                "space_delete" => "团队空间已删除".into(),
                                "space_leave" => "已退出团队空间".into(),
                                _ => "所有权已转让".into(),
                            });
                            let keep = ui.space_id.clone();
                            let still = ui.spaces.iter().any(|sp| {
                                sp.get("space_id")
                                    .and_then(|v| v.as_str())
                                    .map(|v| Some(v.to_string()) == keep)
                                    .unwrap_or(false)
                            });
                            if !still {
                                ui.space_id = None;
                            }
                            self.share_space_call("space_list", serde_json::json!({}));
                            if let Some(sid) = self.share_space.space_id.clone() {
                                self.share_space_call(
                                    "space_members",
                                    serde_json::json!({"space_id": sid}),
                                );
                                self.share_space_call(
                                    "space_invite_list",
                                    serde_json::json!({"space_id": sid}),
                                );
                            }
                        }
                        "space_members" => {
                            ui.members = data
                                .get("members")
                                .and_then(|v| v.as_array())
                                .cloned()
                                .unwrap_or_default();
                        }
                        "space_member_role" | "space_member_remove" => {
                            ui.notice = Some(if op == "space_member_role" {
                                "成员角色已更新".into()
                            } else {
                                "成员已移除".into()
                            });
                            if let Some(sid) = ui.space_id.clone() {
                                self.share_space_call(
                                    "space_members",
                                    serde_json::json!({"space_id": sid}),
                                );
                            }
                        }
                        "space_invite_list" => {
                            ui.invites = data
                                .get("invites")
                                .and_then(|v| v.as_array())
                                .cloned()
                                .unwrap_or_default();
                        }
                        "space_invite_create" => {
                            ui.loading = false;
                            if let Some(tok) = data.get("token").and_then(|v| v.as_str()) {
                                let rel = format!("/s/invite/{tok}");
                                let abs = if ui.base_url.is_empty() {
                                    rel
                                } else {
                                    format!("{}{}", ui.base_url, rel)
                                };
                                ui.invite_link = Some(abs.clone());
                                ui.notice = Some(format!("邀请链接已创建：{abs}"));
                            } else {
                                ui.notice = Some("邀请链接已创建".into());
                            }
                            if let Some(sid) = ui.space_id.clone() {
                                self.share_space_call(
                                    "space_invite_list",
                                    serde_json::json!({"space_id": sid}),
                                );
                            }
                        }
                        "space_invite_revoke" => {
                            ui.notice = Some("邀请已撤销".into());
                            if let Some(sid) = ui.space_id.clone() {
                                self.share_space_call(
                                    "space_invite_list",
                                    serde_json::json!({"space_id": sid}),
                                );
                            }
                        }
                        "space_invite_accept" => {
                            ui.loading = false;
                            ui.invite_token_input.clear();
                            ui.notice = Some("已加入团队空间".into());
                            self.share_space_call("space_list", serde_json::json!({}));
                        }
                        "space_files_list" => {
                            ui.space_files = data
                                .get("files")
                                .and_then(|v| v.as_array())
                                .cloned()
                                .unwrap_or_default();
                        }
                        _ => {}
                    }
                }
            }
            CloudEvent::ApiError {
                provider_id,
                op,
                message,
            } => {
                if provider_id == OFFICIAL_PROVIDER_ID || provider_id == self.active_id() {
                    let msg = friendly_cloud_error(&message);
                    self.share_space.loading = false;
                    self.share_space.error = Some(msg.clone());
                    // 分享弹窗关闭后的异步错误落到云盘页横幅；团队空间页自己展示
                    // `share_space.error`，不再污染云盘页的 last_error。
                    if !self.share_space.open && !op.starts_with("space_") {
                        self.last_error = Some(format!("分享：{msg}"));
                    }
                }
                let _ = op;
            }
            CloudEvent::Synced {
                provider_id,
                uploaded,
                applied,
                conflicts,
                errors,
                files,
            } => {
                if provider_id == self.active_id() {
                    self.syncing = false;
                    self.uploading = self.uploading.saturating_sub(1);
                    self.finish_transfer("同步", errors.is_empty(), None);
                    self.last_sync_detail = Some(SyncDetail {
                        provider_id: provider_id.clone(),
                        at_ms: now_millis(),
                        uploaded,
                        applied,
                        conflicts: conflicts.iter().map(|c| c.copy_name.clone()).collect(),
                        errors: errors.clone(),
                        files,
                    });
                    if uploaded > 0 || applied > 0 || !conflicts.is_empty() {
                        self.invalidate_folder_tree();
                    }
                }
                if !conflicts.is_empty() {
                    let now = now_millis();
                    for c in &conflicts {
                        self.conflicts.insert(
                            0,
                            ConflictRecord {
                                provider_id: provider_id.clone(),
                                conflict: c.clone(),
                                at_ms: now,
                                resolved: false,
                            },
                        );
                    }
                    if self.conflicts.len() > 50 {
                        self.conflicts.truncate(50);
                    }
                }
                if !errors.is_empty() {
                    self.last_error = Some(format!("同步出错：{}", errors.join("；")));
                    out.push(CloudUiEvent::Error {
                        op: "sync".into(),
                        message: errors.join("；"),
                    });
                }
                if !conflicts.is_empty() {
                    let names: Vec<String> =
                        conflicts.iter().map(|c| c.copy_name.clone()).collect();
                    self.last_notice = Some(format!(
                        "检测到云端并发修改，已保存冲突副本：{}",
                        names.join("、")
                    ));
                } else if uploaded > 0 || applied > 0 {
                    self.last_notice =
                        Some(format!("已同步：上传 {uploaded} 个，应用 {applied} 条变更"));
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
                    self.send(CloudRequest::SyncNow {
                        provider_id: provider_id.clone(),
                    });
                } else {
                    self.workspace.insert(provider_id.clone(), state);
                }
                out.push(CloudUiEvent::WorkspaceInit {
                    provider_id,
                    ok: true,
                    message: None,
                });
            }
            CloudEvent::WorkspaceChecked { provider_id, state } => {
                let was_ready = matches!(
                    self.workspace.get(&provider_id),
                    Some(WorkspaceState::Ready(_))
                );
                let now_ready = matches!(state, WorkspaceState::Ready(_));
                self.workspace.insert(provider_id.clone(), state);
                if provider_id == self.active_id() && now_ready && !was_ready {
                    self.refresh_listing();
                }
            }
            CloudEvent::UploadBatchDone {
                provider_id,
                uploaded,
                skipped,
                failed,
            } => {
                if provider_id == self.active_id() {
                    self.uploading = self.uploading.saturating_sub(1);
                    self.invalidate_folder_tree();
                    self.finish_transfer(
                        "上传",
                        failed.is_empty(),
                        Some(format!(
                            "上传 {uploaded}，跳过 {skipped}，失败 {}",
                            failed.len()
                        )),
                    );
                    self.refresh();
                    let target = self
                        .last_upload_dirs
                        .get(&provider_id)
                        .cloned()
                        .unwrap_or_default();
                    let place = if target.is_empty() {
                        "根目录".to_string()
                    } else {
                        format!("「{target}」")
                    };
                    if !failed.is_empty() {
                        self.last_error = Some(format!("部分文件上传失败：{}", failed.join("；")));
                    }
                    if uploaded > 0 || skipped > 0 {
                        let mut msg = format!("已上传 {uploaded} 个文件到{place}");
                        if skipped > 0 {
                            msg.push_str(&format!("，跳过 {skipped} 个"));
                        }
                        if !failed.is_empty() {
                            msg.push_str(&format!("，失败 {} 个", failed.len()));
                        }
                        self.last_notice = Some(msg);
                    } else if failed.is_empty() {
                        self.last_notice = Some(format!("没有可上传的文件（跳过 {skipped} 个）"));
                    }
                }
            }
            CloudEvent::Meta { provider_id, meta } => {
                // 云端移动 / 重命名文件后同步更新本地文档映射，后续自动同步跟随到新位置。
                if !meta.is_dir()
                    && self.local_docs.update_cloud_location(
                        &provider_id,
                        &meta.file_id,
                        &meta.parent,
                        &meta.name,
                    )
                {
                    self.local_docs.save();
                }
                if provider_id == self.active_id() {
                    self.invalidate_folder_tree();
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
            CloudEvent::Version {
                file_id, rev, data, ..
            } => {
                let text = String::from_utf8_lossy(&data).to_string();
                if self
                    .diff_target
                    .as_ref()
                    .is_some_and(|(fid, _, _)| fid == &file_id)
                {
                    self.maybe_compute_diff(&file_id, rev, text);
                    return;
                }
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
            CloudEvent::Versions {
                provider_id,
                file_id,
                versions,
            } => {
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
                let backups = self.backup_targets();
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
                                    self.local_docs.ignore_disk_hash(
                                        Path::new(lp),
                                        &provider_id,
                                        stale,
                                    );
                                }
                            }
                            self.local_docs.save();
                        }
                        if tag == AUTO_UPLOAD_TAG {
                            // 静默自动上传：主云盘成功后若没有启用的备份目标，直接通知主应用标绿；
                            // 有备份时等后台复制任务逐个回传，全部成功后再发 AutoSynced，失败发 Partial。
                            if provider_id == self.active_id() {
                                self.refresh();
                            }
                            if backups.is_empty() {
                                if let (Some(lp), Some(p)) =
                                    (local_path.as_ref(), pending_local.as_ref())
                                {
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
                            if provider_id == self.active_id() {
                                self.refresh();
                            }
                            if backups.is_empty() {
                                self.tab_upload.insert(
                                    tag,
                                    TabUploadState::Done {
                                        at: std::time::Instant::now(),
                                        rev: doc_rev,
                                        animate: true,
                                    },
                                );
                                self.last_notice = Some(format!("已上传到云端：{name}"));
                                out.push(CloudUiEvent::DocUploaded {
                                    tab_uid: tag,
                                    name,
                                    ok: true,
                                    message: None,
                                });
                            } else {
                                // 主云盘已成功：保持「上传中」直到所有备份目标回传结果。
                                if let Some(fid) = file_id.clone() {
                                    self.tab_primary_file.insert(tag, fid);
                                }
                                self.tab_backup_pending
                                    .insert(tag, backups.iter().cloned().collect::<HashSet<_>>());
                                self.last_notice = Some(format!(
                                    "已上传到主云盘，正在备份到 {} 台服务器…",
                                    backups.len()
                                ));
                                out.push(CloudUiEvent::DocUploaded {
                                    tab_uid: tag,
                                    name,
                                    ok: true,
                                    message: Some(format!(
                                        "正在备份到 {} 台服务器…",
                                        backups.len()
                                    )),
                                });
                            }
                        }
                    }
                    Some(message) => {
                        if let Some(lp) = local_path.as_ref() {
                            self.local_docs.record_failure(
                                Path::new(lp),
                                &provider_id,
                                &message,
                                now,
                            );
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
                    let prev = self
                        .folder_seen_sync
                        .insert(l.link.id.clone(), l.last_sync_ms)
                        .unwrap_or(0);
                    if l.last_sync_ms > 0 && l.last_sync_ms != prev {
                        finished = true;
                    }
                }
                let ids: std::collections::HashSet<String> =
                    links.iter().map(|l| l.link.id.clone()).collect();
                self.folder_seen_sync.retain(|k, _| ids.contains(k));
                let active = self.active_id().to_string();
                let touched_active = links.iter().any(|l| l.link.provider_id == active);
                self.folder_links = links;
                if finished && touched_active {
                    // 文件夹同步可能改动了当前云盘的目录：刷新列表与缓存标记
                    self.refresh();
                }
            }
            CloudEvent::Folders {
                provider_id,
                folders,
            } => {
                if provider_id == self.active_id() {
                    self.folder_choices = folders;
                    self.folder_choices_loading = false;
                    self.folder_tree_loaded_for = Some(provider_id);
                }
            }
            CloudEvent::AllListed { provider_id, files } => {
                if provider_id == self.active_id() {
                    let mut list: Vec<CloudFileMeta> =
                        files.into_iter().filter(|f| !f.deleted).collect();
                    list.sort_by(|a, b| {
                        b.is_dir()
                            .cmp(&a.is_dir())
                            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                    });
                    self.all_files = list;
                    self.all_files_loading = false;
                }
            }
            CloudEvent::QuotaUpdated { provider_id, quota } => {
                if provider_id == self.active_id() {
                    self.quota = Some(quota);
                }
            }
            CloudEvent::TrashListed {
                provider_id,
                entries,
            } => {
                if provider_id == self.active_id() {
                    self.trash_entries = entries;
                    self.trash_loading = false;
                }
            }
            CloudEvent::BatchDone {
                provider_id,
                op,
                succeeded,
                failed,
            } => {
                if provider_id == self.active_id() {
                    let (kind, verb, from_trash) = match op {
                        BatchOp::Move => ("移动", "移动", false),
                        BatchOp::Copy => ("复制", "复制", false),
                        BatchOp::Delete => ("批量操作", "删除", false),
                        BatchOp::Restore => ("恢复", "恢复", false),
                    };
                    let ok = failed.is_empty();
                    let detail = if failed.is_empty() {
                        format!("{verb} {succeeded} 项完成")
                    } else {
                        format!(
                            "{verb} {succeeded} 项，失败 {} 项：{}",
                            failed.len(),
                            failed.first().map(|(_, e)| e.clone()).unwrap_or_default()
                        )
                    };
                    self.finish_transfer(kind, ok, Some(detail.clone()));
                    if failed.is_empty() {
                        self.last_notice = Some(format!("{detail}"));
                    } else {
                        self.last_error = Some(detail);
                    }
                    let _ = from_trash;
                }
            }
            CloudEvent::BatchDownloaded {
                provider_id,
                name,
                dst,
                files,
                error,
            } => {
                if provider_id == self.active_id() {
                    self.finish_transfer(
                        "下载",
                        error.is_none(),
                        Some(match &error {
                            Some(e) => format!("下载失败：{e}"),
                            None => format!("已下载 {files} 个文件到 {}", dst.display()),
                        }),
                    );
                }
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
            CloudEvent::Replication {
                primary_provider,
                primary_file_id,
                target_provider,
                target_file_id,
                op,
                rel_path,
                hash,
                ok,
                skipped,
                error,
            } => {
                let success = ok || skipped;
                let err_text = error.clone().unwrap_or_else(|| "备份失败".to_string());
                if success {
                    self.backup_errors.remove(&target_provider);
                } else {
                    self.backup_errors
                        .insert(target_provider.clone(), err_text.clone());
                }
                self.replication_status
                    .insert((primary_file_id.clone(), target_provider.clone()), success);
                let now = now_millis();

                // 1) 更新本地文档在各备份目标上的独立映射与对齐状态。
                let affected = if success {
                    self.local_docs.record_replica_success(
                        &primary_provider,
                        &primary_file_id,
                        &target_provider,
                        &rel_path,
                        target_file_id.clone(),
                        &hash,
                        now,
                    )
                } else {
                    self.local_docs.record_replica_failure(
                        &primary_provider,
                        &primary_file_id,
                        &target_provider,
                        &err_text,
                        now,
                    )
                };
                if !affected.is_empty() {
                    self.local_docs.save();
                    let targets = self.all_sync_targets();
                    for lp in affected {
                        let Some(primary_hash) = self
                            .local_docs
                            .target(Path::new(&lp), &primary_provider)
                            .map(|t| t.last_hash.clone())
                        else {
                            continue;
                        };
                        if self.local_docs.all_targets_aligned(
                            Path::new(&lp),
                            &targets,
                            &primary_hash,
                        ) {
                            out.push(CloudUiEvent::AutoSynced {
                                local_path: lp,
                                hash: primary_hash,
                            });
                        } else if !success {
                            let msg = format!(
                                "主云盘已同步；备份「{}」失败：{}，将自动重试",
                                self.provider_label(&target_provider),
                                err_text
                            );
                            out.push(CloudUiEvent::AutoSyncPartial {
                                local_path: lp,
                                hash: primary_hash,
                                message: msg,
                            });
                        }
                    }
                }

                // 2) 更新标签页小云：全部备份完成后才转绿 / 灰变琥珀。
                let tab_uids: Vec<u64> = self
                    .tab_primary_file
                    .iter()
                    .filter(|(_, fid)| *fid == &primary_file_id)
                    .map(|(u, _)| *u)
                    .collect();
                for uid in tab_uids {
                    if let Some(set) = self.tab_backup_pending.get_mut(&uid) {
                        set.remove(&target_provider);
                    }
                    if !success && !skipped {
                        self.tab_backup_errors.insert(
                            uid,
                            format!(
                                "备份「{}」失败：{}，将自动重试",
                                self.provider_label(&target_provider),
                                err_text
                            ),
                        );
                    }
                    let pending_empty = self
                        .tab_backup_pending
                        .get(&uid)
                        .map(|s| s.is_empty())
                        .unwrap_or(true);
                    if !pending_empty {
                        continue;
                    }
                    let backups = self.backup_targets();
                    let any_fail = backups.iter().any(|t| {
                        self.replication_status
                            .get(&(primary_file_id.clone(), t.clone()))
                            .copied()
                            == Some(false)
                    });
                    let rev = match self.tab_upload.get(&uid) {
                        Some(TabUploadState::Uploading { rev })
                        | Some(TabUploadState::Done { rev, .. })
                        | Some(TabUploadState::Partial { rev, .. }) => *rev,
                        _ => 0,
                    };
                    if any_fail {
                        let msg = self
                            .tab_backup_errors
                            .get(&uid)
                            .cloned()
                            .unwrap_or_else(|| "部分备份失败，将自动重试".into());
                        let was_partial = matches!(
                            self.tab_upload.get(&uid),
                            Some(TabUploadState::Partial { .. })
                        );
                        self.tab_upload.insert(
                            uid,
                            TabUploadState::Partial {
                                at: std::time::Instant::now(),
                                rev,
                                message: msg.clone(),
                            },
                        );
                        if !was_partial {
                            let name = rel_path
                                .rsplit('/')
                                .next()
                                .unwrap_or(rel_path.as_str())
                                .to_string();
                            out.push(CloudUiEvent::BackupPartial { name, message: msg });
                        }
                    } else if matches!(
                        self.tab_upload.get(&uid),
                        Some(TabUploadState::Uploading { .. })
                            | Some(TabUploadState::Partial { .. })
                    ) {
                        self.tab_backup_errors.remove(&uid);
                        self.tab_upload.insert(
                            uid,
                            TabUploadState::Done {
                                at: std::time::Instant::now(),
                                rev,
                                animate: true,
                            },
                        );
                    }
                }
                if success
                    && op != "delete"
                    && primary_provider == self.active_id()
                    && primary_provider == self.primary_id()
                {
                    self.refresh();
                }
            }
            CloudEvent::Error {
                provider_id,
                op,
                message,
            } => {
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
                if op == "list_all" {
                    self.all_files_loading = false;
                }
                // 刷新时附带的配额 / 全盘索引请求失败不单独弹红条：只保留当前目录列表的错误提示，
                // 避免一次离线同时冒出多条网络错误；服务恢复后由列表成功事件清掉红条。
                if matches!(op.as_str(), "quota" | "list_all") && is_network_failure(&message) {
                    return;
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
                        self.workspace
                            .insert(provider_id.clone(), WorkspaceState::NotInitialized);
                    }
                }
                let display_message = friendly_cloud_error(&message);
                if !official_auth && (provider_id == self.active_id() || provider_id.is_empty()) {
                    self.last_error = Some(display_message.clone());
                }
                if op == "init_workspace" {
                    out.push(CloudUiEvent::WorkspaceInit {
                        provider_id,
                        ok: false,
                        message: Some(display_message.clone()),
                    });
                }
                if official_auth {
                    out.push(CloudUiEvent::AuthExpired { op, message });
                } else {
                    out.push(CloudUiEvent::Error {
                        op,
                        message: format!("{}：{display_message}", self.active_name()),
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
            || !self.tab_backup_pending.is_empty()
            || !self.backup_errors.is_empty()
            || self.folder_links.iter().any(|l| l.syncing)
            || self.refresh_animating()
    }
}

/// 是否是官方云盘返回的鉴权失败（access token 失效）。
pub fn is_auth_failure(message: &str) -> bool {
    message.contains("鉴权失败") || message.contains("INVALID_TOKEN")
}

/// 是否为网络 / 离线类错误（连接被拒绝、超时、DNS 失败等）。
pub fn is_network_failure(message: &str) -> bool {
    let lower = message.to_lowercase();
    message.contains("网络错误")
        || lower.contains("connection refused")
        || lower.contains("connection reset")
        || lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("dns error")
        || lower.contains("failed to connect")
        || lower.contains("network is unreachable")
        || lower.contains("broken pipe")
}

/// 把底层网络错误翻译成用户看得懂的提示，避免把 `io: Connection refused (os error 61)` 这类
/// 系统错误原文直接显示在页面顶部。
pub fn friendly_cloud_error(message: &str) -> String {
    if is_network_failure(message) {
        "无法连接云盘服务，请检查网络连接，或确认云盘服务已启动后点击刷新重试。".to_string()
    } else {
        message.to_string()
    }
}

#[cfg(test)]
mod friendly_error_tests {
    use super::*;

    #[test]
    fn connection_refused_is_translated_to_friendly_message() {
        let raw = "网络错误：云盘请求失败（GET /files）：io: Connection refused (os error 61)";
        assert!(is_network_failure(raw));
        let msg = friendly_cloud_error(raw);
        assert!(!msg.contains("os error 61"));
        assert!(msg.contains("无法连接云盘服务"));
    }

    #[test]
    fn non_network_error_is_kept() {
        assert_eq!(friendly_cloud_error("云端不存在：文件"), "云端不存在：文件");
    }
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
pub fn probe_provider(
    config: ProviderConfig,
    secret: String,
) -> Result<markd_core_cloud::ProbeReport, String> {
    let provider =
        markd_core_cloud::provider::build_provider(&config, &secret).map_err(|e| e.to_string())?;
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
        let mut state =
            CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
        state.providers.push(test_provider());

        state.observe_local_doc(&local);
        let key = local.to_string_lossy().to_string();
        // 新登记文档：首次 tick 立刻排队上传
        let wait = state
            .tick_local_doc_auto_sync(1_000_000)
            .expect("开启时应返回下次检查时间");
        assert!(wait <= std::time::Duration::from_secs(60));
        let pending = state
            .pending_local_uploads
            .get(&(key.clone(), AUTO_UPLOAD_TAG))
            .cloned()
            .expect("应排队自动上传");
        assert_eq!(pending.name, "云同步笔记.md");
        assert_eq!(pending.parent, "本地文档");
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
        assert!(
            state.tab_upload.is_empty(),
            "自动上传由主应用匹配标签后再写云朵状态"
        );
        let entry = state.local_docs.target(&local, "p-test").unwrap();
        assert_eq!(entry.file_id.as_deref(), Some("fid-1"));
        assert_eq!(entry.last_hash, pending.hash);

        // 周期内 / 下个周期内容未变：不重复排队
        state.tick_local_doc_auto_sync(1_030_000);
        assert!(state.pending_local_uploads.is_empty());
        state.tick_local_doc_auto_sync(1_060_001);
        assert!(state.pending_local_uploads.is_empty());

        // 内容变化后下个周期再排队，并带上原 file_id 更新同一份云端文件
        std::fs::write(&local, b"v2-edited").unwrap();
        state.tick_local_doc_auto_sync(1_120_002);
        assert!(
            state
                .pending_local_uploads
                .contains_key(&(key.clone(), AUTO_UPLOAD_TAG))
        );
    }

    fn provider_named(id: &str, name: &str) -> (ProviderConfig, String) {
        (
            ProviderConfig {
                id: id.into(),
                name: name.into(),
                kind: ProviderKind::LocalDir {
                    root: format!("/tmp/markd-multi-{id}"),
                    root_prefix: "Markd".into(),
                    user_dir: format!("u-{id}"),
                },
                lan_endpoint: None,
            },
            String::new(),
        )
    }

    #[test]
    fn backup_view_is_read_only_and_switching_view_keeps_primary() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = Config::default();
        cfg.cloud_active_provider = "p-main".into();
        let mut state =
            CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
        state.providers.push(provider_named("p-main", "主云盘"));
        state.providers.push(provider_named("p-bak", "备份盘"));
        state.primary = "p-main".into();
        state.active = "p-main".into();
        state.provider_backups.insert("p-bak".into(), true);

        // 下拉切到备份云盘：只改查看目标，不改主云盘
        state.set_view("p-bak");
        assert_eq!(state.active_id(), "p-bak");
        assert_eq!(state.primary_id(), "p-main");
        assert!(state.is_read_only_view());
        assert!(state.is_backup_enabled("p-bak"));

        // 备份视图写操作被拒绝并给出提示
        state.create_folder("不允许".into());
        assert!(state.last_notice.as_deref().unwrap_or("").contains("只读"));
        assert!(state.pending_local_uploads.is_empty());

        // 切回主云盘后恢复可写
        state.set_view("p-main");
        assert!(!state.is_read_only_view());
        assert_eq!(state.primary_id(), "p-main");
    }

    #[test]
    fn tab_upload_waits_for_all_replicas_then_green_or_partial() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = Config::default();
        cfg.cloud_active_provider = "p-main".into();
        let mut state =
            CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
        state.providers.push(provider_named("p-main", "主云盘"));
        state.providers.push(provider_named("p-bak", "备份盘"));
        state.primary = "p-main".into();
        state.active = "p-main".into();
        state.provider_backups.insert("p-bak".into(), true);

        // 有备份目标时：主云盘上传成功后标签页保持 Uploading，等待备份回传
        state
            .tab_upload
            .insert(77, TabUploadState::Uploading { rev: 3 });
        let mut out = Vec::new();
        state.apply_event(
            CloudEvent::DocUploaded {
                provider_id: "p-main".into(),
                tag: 77,
                name: "a.md".into(),
                error: None,
                file_id: Some("f1".into()),
                local_path: None,
            },
            &mut out,
        );
        assert!(matches!(
            state.tab_upload.get(&77),
            Some(TabUploadState::Uploading { .. })
        ));
        assert!(
            state
                .tab_backup_pending
                .get(&77)
                .is_some_and(|s| s.contains("p-bak"))
        );
        assert!(out.iter().any(|e| matches!(
            e,
            CloudUiEvent::DocUploaded {
                ok: true,
                message: Some(_),
                ..
            }
        )));

        out.clear();
        state.apply_event(
            CloudEvent::Replication {
                primary_provider: "p-main".into(),
                primary_file_id: "f1".into(),
                target_provider: "p-bak".into(),
                target_file_id: Some("b1".into()),
                op: "upsert".into(),
                rel_path: "a.md".into(),
                hash: "h".into(),
                ok: true,
                skipped: false,
                error: None,
            },
            &mut out,
        );
        assert!(matches!(
            state.tab_upload.get(&77),
            Some(TabUploadState::Done { rev: 3, .. })
        ));
        assert!(
            state
                .tab_backup_pending
                .get(&77)
                .is_none_or(|s| s.is_empty())
        );
        assert!(
            !out.iter()
                .any(|e| matches!(e, CloudUiEvent::BackupPartial { .. }))
        );

        // 备份失败：标签页转 Partial（琥珀色）并提示，主云盘结果不受影响
        state
            .tab_upload
            .insert(78, TabUploadState::Uploading { rev: 1 });
        out.clear();
        state.apply_event(
            CloudEvent::DocUploaded {
                provider_id: "p-main".into(),
                tag: 78,
                name: "b.md".into(),
                error: None,
                file_id: Some("f2".into()),
                local_path: None,
            },
            &mut out,
        );
        out.clear();
        state.apply_event(
            CloudEvent::Replication {
                primary_provider: "p-main".into(),
                primary_file_id: "f2".into(),
                target_provider: "p-bak".into(),
                target_file_id: None,
                op: "upsert".into(),
                rel_path: "b.md".into(),
                hash: "h2".into(),
                ok: false,
                skipped: false,
                error: Some("连接超时".into()),
            },
            &mut out,
        );
        match state.tab_upload.get(&78) {
            Some(TabUploadState::Partial { message, .. }) => assert!(message.contains("连接超时")),
            other => panic!("备份失败后应为 Partial，实际 {other:?}"),
        }
        assert!(
            out.iter()
                .any(|e| matches!(e, CloudUiEvent::BackupPartial { .. }))
        );
        assert_eq!(state.backup_error("p-bak"), Some("连接超时"));

        // 重试成功：同一主云盘 file_id 的标签页从 Partial 恢复 Done
        state.backup_errors.remove("p-bak");
        state
            .replication_status
            .insert(("f2".into(), "p-bak".into()), true);
        state.tab_upload.insert(
            78,
            TabUploadState::Partial {
                at: std::time::Instant::now(),
                rev: 1,
                message: "x".into(),
            },
        );
        state.tab_primary_file.insert(78, "f2".into());
        state.tab_backup_pending.insert(78, HashSet::new());
        out.clear();
        // 直接模拟一次成功事件（同一 file_id 的后续写入同样会触发恢复）
        state.apply_event(
            CloudEvent::Replication {
                primary_provider: "p-main".into(),
                primary_file_id: "f2".into(),
                target_provider: "p-bak".into(),
                target_file_id: Some("b2".into()),
                op: "upsert".into(),
                rel_path: "b.md".into(),
                hash: "h3".into(),
                ok: true,
                skipped: false,
                error: None,
            },
            &mut out,
        );
        assert!(matches!(
            state.tab_upload.get(&78),
            Some(TabUploadState::Done { .. })
        ));
    }

    #[test]
    fn refresh_animation_spins_and_reveals_list() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::default();
        let mut state =
            CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
        state.listing = true;
        state.refresh_spin_start = Some(std::time::Instant::now());
        state.refresh_reveal_pending = true;
        let spin = state
            .refresh_spin_progress()
            .expect("点击后应处于旋转动画中");
        assert!(
            (0.0..0.2).contains(&spin),
            "刚点击时旋转进度应接近 0：{spin}"
        );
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
        assert!(
            (0.35..1.0).contains(&opacity),
            "新列表应处于淡入中：{opacity}"
        );
        assert!(state.refresh_animating());
    }

    #[test]
    fn open_non_markdown_prompts_and_does_not_request_download() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::default();
        let mut state =
            CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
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
        assert_eq!(
            state.last_notice.as_deref(),
            Some(MARKDOWN_ONLY_OPEN_NOTICE)
        );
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
        let mut state =
            CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
        assert!(state.is_official_active());
        state.upload_file(local);
        assert_eq!(
            state.last_notice.as_deref(),
            Some(OFFICIAL_MARKDOWN_UPLOAD_NOTICE)
        );
        assert_eq!(state.uploading, 0, "被拦截的上传不应占用上传计数");
    }

    #[test]
    fn observe_skips_cloud_work_copy_and_folder_sync_paths() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::default();
        let paths = CloudPaths::new(dir.path().join("cloud"));
        let mut state = CloudUiState::new_with_paths(&cfg, paths.clone());
        let work_copy = paths
            .files_dir()
            .join("official")
            .join("fid-x")
            .join("note.md");
        state.observe_local_doc(&work_copy);
        assert!(
            !state.local_docs.has_entries(),
            "云盘工作副本不应纳入本地文档周期同步"
        );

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
        assert!(
            !state.local_docs.has_entries(),
            "同步文件夹内的文件由文件夹同步负责，不重复登记"
        );
    }

    #[test]
    fn cloud_alignment_state_persists_until_document_rev_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = Config::default();
        cfg.cloud_active_provider = OFFICIAL_PROVIDER_ID.into();
        let mut state =
            CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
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
    #[test]
    fn upload_dialog_defaults_to_current_folder_and_validates_official_files() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("方案.md");
        let txt = dir.path().join("数据.txt");
        std::fs::write(&md, "# 方案").unwrap();
        std::fs::write(&txt, b"data").unwrap();
        let cfg = Config::default();
        let mut state =
            CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
        state.cwd = "工作".into();

        // 官方云盘：纯非 Markdown 文件直接提示，不打开确认面板
        state.upload_file(txt.clone());
        assert!(state.upload_dialog.is_none());
        assert_eq!(
            state.last_notice.as_deref(),
            Some(OFFICIAL_MARKDOWN_UPLOAD_NOTICE)
        );

        // Markdown 文件进入确认面板，默认目标是当前目录，并默认保留两者
        state.upload_file(md.clone());
        let dlg = state.upload_dialog.clone().expect("应打开上传确认面板");
        assert_eq!(dlg.target_parent, "工作");
        assert_eq!(dlg.conflict, UploadConflictPolicy::KeepBoth);
        assert_eq!(dlg.sources, vec![md]);

        // 面板里现场新建文件夹：目标切到新目录，后续记住该云盘上次上传位置
        assert!(state.create_folder_in_upload_dialog("项目A"));
        let dlg = state.upload_dialog.clone().unwrap();
        assert_eq!(dlg.target_parent, "工作/项目A");
        state.confirm_upload_dialog();
        assert!(state.upload_dialog.is_none());
        assert_eq!(
            state.last_upload_dirs.get("official").map(String::as_str),
            Some("工作/项目A")
        );
    }

    #[test]
    fn upload_batch_done_reports_uploaded_and_skipped_counts() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::default();
        let mut state =
            CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
        state.uploading = 1;
        state
            .last_upload_dirs
            .insert("official".into(), "资料".into());
        let mut out = Vec::new();
        state.apply_event(
            CloudEvent::UploadBatchDone {
                provider_id: "official".into(),
                uploaded: 3,
                skipped: 2,
                failed: Vec::new(),
            },
            &mut out,
        );
        assert_eq!(state.uploading, 0);
        let notice = state.last_notice.clone().unwrap_or_default();
        assert!(notice.contains("已上传 3 个文件"), "{notice}");
        assert!(notice.contains("资料"), "{notice}");
        assert!(notice.contains("跳过 2 个"), "{notice}");
        assert!(state.last_error.is_none());
    }
    #[test]
    fn first_manual_tab_upload_asks_for_target_folder_once_then_reuses_mapping() {
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("本地笔记.md");
        std::fs::write(&local, b"hello").unwrap();
        let mut cfg = Config::default();
        cfg.cloud_doc_sync_folder = "本地文档".into();
        let mut state =
            CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
        state.cwd = "当前目录".into();

        // 首次手动上传：不直接发上传，先打开目标文件夹确认面板，默认带出默认同步目录
        state.upload_document(
            9,
            "本地笔记.md".into(),
            b"hello".to_vec(),
            None,
            Some(local.to_string_lossy().to_string()),
            3,
        );
        let dlg = state.tab_upload_dialog.clone().expect("应弹出上传到面板");
        assert_eq!(dlg.tab_uid, 9);
        assert_eq!(dlg.target_parent, "本地文档");
        assert!(!state.tab_upload.contains_key(&9), "确认前不应进入上传中");

        // 面板内新建文件夹后目标切到新目录，确认后关闭面板并进入上传中
        assert!(state.create_folder_in_tab_upload_dialog("项目A"));
        let dlg = state.tab_upload_dialog.clone().unwrap();
        assert_eq!(dlg.target_parent, "本地文档/项目A");
        state.confirm_tab_upload_dialog();
        assert!(state.tab_upload_dialog.is_none());
        assert!(matches!(
            state.tab_upload.get(&9),
            Some(TabUploadState::Uploading { rev: 3 })
        ));

        // 已有映射后再点上传：不再弹面板
        state.tab_upload.clear();
        state.local_docs.record_success(
            &local,
            &state.primary_id().to_string(),
            "本地文档/项目A",
            "本地笔记.md",
            Some("fid-1".into()),
            &markd_core_cloud::paths::sha256_hex(b"hello"),
            1_000,
        );
        state.upload_document(
            9,
            "本地笔记.md".into(),
            b"hello".to_vec(),
            None,
            Some(local.to_string_lossy().to_string()),
            4,
        );
        assert!(state.tab_upload_dialog.is_none());
        assert!(matches!(
            state.tab_upload.get(&9),
            Some(TabUploadState::Uploading { rev: 4 })
        ));
    }
    #[test]
    fn workspace_checked_ready_clears_stale_uninitialized_state() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = Config::default();
        cfg.cloud_active_provider = "official".into();
        let mut state =
            CloudUiState::new_with_paths(&cfg, CloudPaths::new(dir.path().join("cloud")));
        state.set_official_auth(Some(OfficialAuth {
            base_url: "http://127.0.0.1".into(),
            token: "t".into(),
            account_id: "user:1".into(),
            device_name: "Mac".into(),
        }));
        state
            .workspace
            .insert("official".into(), WorkspaceState::NotInitialized);
        assert_eq!(
            state.upload_block_reason(),
            Some("云盘尚未就绪，请先完成初始化")
        );

        let info = markd_core_cloud::WorkspaceInfo {
            workspace_id: "ws-1".into(),
            account_id: "acct".into(),
            device_name: "Mac".into(),
            created_at_ms: 1,
            layout: 1,
        };
        let mut out = Vec::new();
        state.apply_event(
            CloudEvent::WorkspaceChecked {
                provider_id: "official".into(),
                state: WorkspaceState::Ready(info),
            },
            &mut out,
        );
        assert!(matches!(
            state.workspace.get("official"),
            Some(WorkspaceState::Ready(info)) if info.workspace_id == "ws-1"
        ));
        assert!(
            state.upload_block_reason().is_none(),
            "探测为已就绪后不应再阻止上传"
        );

        // 探测到确实未初始化时仍保持提示
        state.apply_event(
            CloudEvent::WorkspaceChecked {
                provider_id: "official".into(),
                state: WorkspaceState::NotInitialized,
            },
            &mut out,
        );
        assert_eq!(
            state.upload_block_reason(),
            Some("云盘尚未就绪，请先完成初始化")
        );
    }
}

#[cfg(test)]
mod cloud_diff_tests {
    use super::*;

    #[test]
    fn line_diff_reports_added_and_removed_lines() {
        let (lines, added, removed) = line_diff("a\nb\nc", "a\nx\nc");
        assert_eq!(added, 1);
        assert_eq!(removed, 1);
        assert_eq!(lines.iter().filter(|l| l.kind == DiffKind::Same).count(), 2);
        assert!(
            lines
                .iter()
                .any(|l| l.kind == DiffKind::Added && l.text == "x")
        );
        assert!(
            lines
                .iter()
                .any(|l| l.kind == DiffKind::Removed && l.text == "b")
        );
    }

    #[test]
    fn line_diff_large_input_uses_fallback_without_panicking() {
        let a: String = (0..900).map(|i| format!("old{i}\n")).collect();
        let b: String = (0..900).map(|i| format!("new{i}\n")).collect();
        let (lines, added, removed) = line_diff(&a, &b);
        assert_eq!(added, 900);
        assert_eq!(removed, 900);
        assert_eq!(lines.len(), 1800);
    }
}

#[cfg(test)]
mod p2c_cloud_ai_tests {
    use super::*;
    use markd_core_cloud::model::FileKind;

    fn state_with_temp() -> (tempfile::TempDir, CloudUiState) {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = Config::default();
        cfg.cloud_active_provider = "p-test".into();
        let paths = CloudPaths::new(dir.path().join("cloud"));
        let state = CloudUiState::new_with_paths(&cfg, paths);
        (dir, state)
    }

    fn meta(file_id: &str, name: &str, hash: &str) -> CloudFileMeta {
        CloudFileMeta {
            file_id: file_id.into(),
            parent: String::new(),
            name: name.into(),
            size: 0,
            hash: hash.into(),
            rev: 1,
            updated_at_ms: 0,
            deleted: false,
            kind: FileKind::File,
        }
    }

    #[test]
    fn request_ai_file_action_requires_markdown_local_copy_and_matching_hash() {
        let (_dir, mut state) = state_with_temp();
        // 非 Markdown 拒绝
        assert!(
            state
                .request_ai_file_action("f1", "图.png", CloudAiFileAction::Summarize)
                .is_none()
        );
        assert!(
            state
                .last_notice
                .as_deref()
                .unwrap()
                .contains("仅支持 Markdown")
        );

        // 没有本地副本拒绝
        state.files.push(meta("f1", "笔记.md", ""));
        assert!(
            state
                .request_ai_file_action("f1", "笔记.md", CloudAiFileAction::OrganizeTitleAndTags)
                .is_none()
        );
        assert!(
            state
                .last_notice
                .as_deref()
                .unwrap()
                .contains("先打开或同步到本地")
        );

        // 哈希不一致（云端版本更新）拒绝并提示先同步
        let path = state.paths.work_file("p-test", "f1", "笔记.md");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "本地旧版本").unwrap();
        state.files[0].hash = "deadbeef".into();
        assert!(
            state
                .request_ai_file_action("f1", "笔记.md", CloudAiFileAction::Summarize)
                .is_none()
        );
        assert!(state.last_notice.as_deref().unwrap().contains("不一致"));

        // 一致时返回事件并排队，poll 取走且不重复
        let hash = markd_core_cloud::paths::sha256_hex("本地旧版本".as_bytes());
        state.files[0].hash = hash;
        let ev = state
            .request_ai_file_action("f1", "笔记.md", CloudAiFileAction::OrganizeTitleAndTags)
            .expect("校验一致应返回事件");
        match &ev {
            CloudUiEvent::AiFile {
                path: p,
                name,
                file_id,
                action,
            } => {
                assert_eq!(p, &path);
                assert_eq!(name, "笔记.md");
                assert_eq!(file_id, "f1");
                assert_eq!(*action, CloudAiFileAction::OrganizeTitleAndTags);
            }
            other => panic!("unexpected event: {other:?}"),
        }
        let ctx = egui::Context::default();
        let out = state.poll(&ctx);
        assert_eq!(out.len(), 1);
        assert!(matches!(out[0], CloudUiEvent::AiFile { .. }));
        assert!(state.poll(&ctx).is_empty());
    }
}
