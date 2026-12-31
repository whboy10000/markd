//! 后台同步线程：界面通过 [`CloudHandle`] 发请求，通过事件通道收结果（egui 每帧 `try_recv` 轮询）。
//!
//! 线程模型：一个专门的同步线程（min 1）按顺序处理请求 + 每 25 秒做一轮自动拉取/上传；
//! 所有网络 IO 都在这个线程上完成，界面线程永不阻塞。

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::backend::UploadRequest;
use crate::backend::{CloudBackend, OfficialBackend};
use crate::client::{CloudClient, StaticToken};
use crate::error::{CloudError, Result};
use crate::folder_sync::{self, FolderLink, FolderSyncOptions, FolderSyncReport};
use crate::index::{Index, MirrorEntry, ReplicationJob};
use crate::model::{
    CloudFileMeta, ConflictPolicy, DeviceInfo, ProviderConfig, SyncState, WorkspaceInfo,
    WorkspaceState, is_markdown_name, split_rel,
};
use crate::paths::{CloudPaths, now_ms, sha256_hex};
use crate::provider::build_provider;
use crate::sync::{
    ConflictCopy, OpenEvent, SyncConfig, SyncEngine, SyncFileAction, SyncReport, SyncedFile,
};
use crate::trash;

/// 自动同步间隔。
pub const AUTO_SYNC_INTERVAL: Duration = Duration::from_secs(25);
/// 「同步文件夹」自动巡检间隔。
pub const FOLDER_AUTO_SYNC_INTERVAL: Duration = Duration::from_secs(10);
const FOLDER_META_FILE: &str = "folder_sync_meta.json";

/// 一条同步文件夹的界面展示状态（配置 + 运行态 + 最近一次结果）。
#[derive(Clone, Debug)]
pub struct FolderLinkStatus {
    pub link: FolderLink,
    pub syncing: bool,
    /// 最近一次同步完成的时间（毫秒时间戳，0 表示尚未同步）。
    pub last_sync_ms: i64,
    /// 最近一次结果摘要（如「上传 2 · 下载 1」）或错误信息。
    pub summary: String,
    pub ok: bool,
}

/// 手动上传遇到同名文件时的处理策略。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadConflictPolicy {
    /// 保留两者：新文件自动加 `(1)`、`(2)` 后缀。
    KeepBoth,
    /// 覆盖已有同名文件（保留其 file_id 与云端版本链）。
    Overwrite,
    /// 跳过同名文件。
    Skip,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct FolderMeta {
    #[serde(default)]
    last_sync_ms: i64,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    ok: bool,
}

#[derive(Clone, Copy, Debug)]
struct WorkerPrefs {
    /// 文档云同步总开关（仅作记录，文档上传由界面侧配置控制）。
    #[allow(dead_code)]
    sync_enabled: bool,
    auto_sync: bool,
    conflict_policy: ConflictPolicy,
}

impl Default for WorkerPrefs {
    fn default() -> Self {
        Self {
            sync_enabled: true,
            auto_sync: true,
            conflict_policy: ConflictPolicy::ConflictCopy,
        }
    }
}

/// 界面发给后台线程的请求。
#[derive(Debug)]
pub enum CloudRequest {
    /// 注册/更新一个自定义云盘配置（secret 为密码/密钥明文，仅保存在内存）。
    RegisterProvider {
        config: ProviderConfig,
        secret: String,
    },
    /// 注册官方云盘（token 来自登录态）。
    RegisterOfficial {
        base_url: String,
        token: String,
        device_id: String,
        device_name: String,
    },
    /// 初始化用户云目录（.markd/workspace.json）。
    InitWorkspace {
        provider_id: String,
        account_id: String,
        device_name: String,
    },
    /// 探测云端是否已有用户云目录（用于启动 / 刷新时恢复已初始化状态，不会创建或修改云端内容）。
    InspectWorkspace { provider_id: String },
    /// 打开文件（秒开）：完成后发 `CloudEvent::Opened`；只允许 Markdown 文件。
    Open {
        provider_id: String,
        file_id: String,
    },
    /// 下载文件到本地工作副本（不限格式，不交给编辑器打开；用于「下载到…」）。
    Download {
        provider_id: String,
        file_id: String,
    },
    /// 按逻辑路径打开（先查云端/索引找到 file_id 再秒开）。
    OpenByPath { provider_id: String, rel: String },
    /// 编辑器保存了云端文件：标记脏并立即尝试上传。
    NotifySaved {
        provider_id: String,
        file_id: String,
    },
    /// 立即拉取 + 上传。
    SyncNow { provider_id: String },
    /// 只拉取。
    Pull { provider_id: String },
    /// 列云端文件。
    ListRemote {
        provider_id: String,
        prefix: String,
        recursive: bool,
    },
    /// 列本地缓存条目（离线文件树）。
    ListLocal { provider_id: String },
    /// 新建目录。
    Mkdir {
        provider_id: String,
        parent: String,
        name: String,
    },
    /// 新建一个空的云端 Markdown 文件（同名已存在时报错，不覆盖原内容）。
    CreateFile {
        provider_id: String,
        parent: String,
        name: String,
    },
    /// 复制云端条目到目标目录（目录递归复制，重名自动生成副本）。
    CopyEntry {
        provider_id: String,
        file_id: String,
        dest_parent: String,
    },
    /// 列出当前云盘所有目录（移动到 / 复制到 / 添加到同步文件夹时选择目标）。
    ListFolders { provider_id: String },
    /// 列出全盘所有存活条目（供全盘搜索 / 最近访问 / 收藏使用）。
    ListAll { provider_id: String },
    /// 刷新配额与空间统计。
    RefreshQuota { provider_id: String },
    /// 列出本地回收站条目。
    ListTrash { provider_id: String },
    /// 从回收站恢复条目。
    RestoreTrash { provider_id: String, file_id: String },
    /// 彻底删除某个回收站条目。
    PurgeTrash { provider_id: String, file_id: String },
    /// 清空回收站。
    EmptyTrash { provider_id: String },
    /// 批量操作（多选移动 / 复制 / 删除到回收站）。
    BatchOperate {
        provider_id: String,
        op: BatchOp,
        file_ids: Vec<String>,
        dest_parent: String,
    },
    /// 批量下载云端条目到本地目录（目录递归，保留相对结构）。
    DownloadFolder {
        provider_id: String,
        file_id: String,
        dst_dir: std::path::PathBuf,
    },
    /// 重命名/移动。
    Rename {
        provider_id: String,
        file_id: String,
        parent: String,
        name: String,
    },
    /// 删除。
    Delete {
        provider_id: String,
        file_id: String,
    },
    /// 新建云端文件（上传内容）。
    SaveNew {
        provider_id: String,
        parent: String,
        name: String,
        data: Vec<u8>,
    },
    /// 查询同步状态。
    Status { provider_id: String },
    /// 云盘第三轮通用 API 调用（分享 / 团队空间 / 空间文件），仅官方云盘支持。
    /// `op` 为操作名（如 `share_create` / `space_list` / `space_files_list`），`params` 为该操作的 JSON 参数。
    ApiCall {
        provider_id: String,
        op: String,
        params: serde_json::Value,
    },
    /// 读取某历史版本内容。
    ReadVersion {
        provider_id: String,
        file_id: String,
        rev: i64,
    },
    /// 列出某文件的历史版本（按 rev 倒序）。
    ListVersions {
        provider_id: String,
        file_id: String,
    },
    /// 列出全部「同步文件夹」链接及其状态。
    FolderList,
    /// 新增一条「同步文件夹」关联并立即尝试同步。
    FolderAdd {
        provider_id: String,
        cloud_root: String,
        local_root: String,
    },
    /// 解除关联（不删除本地与云端文件）。
    FolderRemove { link_id: String },
    /// 暂停 / 恢复某条关联。
    FolderSetEnabled { link_id: String, enabled: bool },
    /// 立即同步某条关联。
    FolderSyncNow { link_id: String },
    /// 后台线程内部回调：一轮文件夹同步结束。
    FolderSyncFinished {
        link_id: String,
        result: std::result::Result<FolderSyncReport, String>,
    },
    /// 标签页小云按钮：把当前文档内容上传为云端文件（`tag` 为标签页 uid，用于回传结果）。
    UploadDoc {
        provider_id: String,
        parent: String,
        name: String,
        data: Vec<u8>,
        tag: u64,
        /// 文档来自云盘工作副本时带上原 `file_id`：优先更新该文件而不是按同名新建。
        file_id: Option<String>,
        /// 本地文档自动云同步 / 标签页手动上传本地文件时带上本机路径：
        /// 上传成功后界面层据此回填「本地路径 → 云端 file_id」映射；`tag == 0` 表示静默自动上传。
        local_path: Option<String>,
    },
    /// 多服务器备份：设置当前主云盘与启用的备份云盘列表。
    SetReplicationTargets {
        primary: String,
        backups: Vec<String>,
    },
    /// 立即重试所有失败的复制任务。
    RetryReplication,
    /// 把主云盘现有文件全量补传到某个备份云盘（新启用备份目标时使用）。
    BackfillReplication { target: String },
    /// 界面同步过来的同步偏好（文档自动同步 / 文件夹自动同步 / 冲突策略）。
    SetSyncPrefs {
        sync_enabled: bool,
        auto_sync: bool,
        conflict_policy: ConflictPolicy,
    },
    /// 手动上传本机文件 / 文件夹（后台读取磁盘、递归建目录并上传）。
    UploadLocal {
        provider_id: String,
        sources: Vec<std::path::PathBuf>,
        target_parent: String,
        keep_root_folder: bool,
        conflict: UploadConflictPolicy,
    },
    /// 停止线程。
    Shutdown,
}

/// 批量操作类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchOp {
    Move,
    Copy,
    Delete,
    Restore,
}

impl BatchOp {
    pub fn as_str(self) -> &'static str {
        match self {
            BatchOp::Move => "move",
            BatchOp::Copy => "copy",
            BatchOp::Delete => "delete",
            BatchOp::Restore => "restore",
        }
    }
}

/// 后台线程发给界面的事件。
#[derive(Clone, Debug)]
pub enum CloudEvent {
    Opened {
        provider_id: String,
        file_id: String,
        path: std::path::PathBuf,
        from_cache: bool,
    },
    Placeholder {
        provider_id: String,
        file_id: String,
        meta: CloudFileMeta,
    },
    Progress {
        provider_id: String,
        file_id: String,
        downloaded: u64,
        total: Option<u64>,
    },
    /// 云盘第三轮通用 API 调用成功结果。
    ApiResult {
        provider_id: String,
        op: String,
        data: serde_json::Value,
    },
    /// 云盘第三轮通用 API 调用失败。
    ApiError {
        provider_id: String,
        op: String,
        message: String,
    },
    Synced {
        provider_id: String,
        uploaded: usize,
        applied: usize,
        conflicts: Vec<ConflictCopy>,
        errors: Vec<String>,
        /// 本次同步逐文件明细（文件名 + 动作），供「查看同步详情」展示。
        files: Vec<SyncedFile>,
    },
    Listed {
        provider_id: String,
        files: Vec<CloudFileMeta>,
    },
    LocalListed {
        provider_id: String,
        entries: Vec<(String, String, i64, String)>,
    },
    Status {
        provider_id: String,
        state: SyncState,
    },
    WorkspaceReady {
        provider_id: String,
        info: WorkspaceInfo,
    },
    /// 探测云目录状态的结果（Ready / NotInitialized / OccupiedByOther / Corrupted）。
    WorkspaceChecked {
        provider_id: String,
        state: WorkspaceState,
    },
    Meta {
        provider_id: String,
        meta: CloudFileMeta,
    },
    Version {
        provider_id: String,
        file_id: String,
        rev: i64,
        data: Vec<u8>,
    },
    /// 历史版本列表。
    Versions {
        provider_id: String,
        file_id: String,
        versions: Vec<crate::model::VersionEntry>,
    },
    /// 全部「同步文件夹」链接的最新状态。
    FolderStatus { links: Vec<FolderLinkStatus> },
    /// 标签页小云按钮的文档上传结果。
    DocUploaded {
        provider_id: String,
        tag: u64,
        name: String,
        error: Option<String>,
        /// 上传成功后云端文件 id（用于本地文档同步映射）。
        file_id: Option<String>,
        /// 请求携带的本地路径（若有）。
        local_path: Option<String>,
    },
    /// 当前云盘全部目录（用于移动到 / 复制到的目标选择）。
    Folders {
        provider_id: String,
        folders: Vec<String>,
    },
    /// 全盘条目（搜索索引）。
    AllListed {
        provider_id: String,
        files: Vec<CloudFileMeta>,
    },
    /// 配额与空间统计更新。
    QuotaUpdated {
        provider_id: String,
        quota: crate::model::Quota,
    },
    /// 回收站列表。
    TrashListed {
        provider_id: String,
        entries: Vec<crate::trash::TrashEntry>,
    },
    /// 批量操作完成。
    BatchDone {
        provider_id: String,
        op: BatchOp,
        succeeded: usize,
        failed: Vec<(String, String)>,
    },
    /// 手动上传批次结果（文件 / 文件夹）。
    UploadBatchDone {
        provider_id: String,
        uploaded: usize,
        skipped: usize,
        failed: Vec<String>,
    },
    /// 批量下载结果。
    BatchDownloaded {
        provider_id: String,
        name: String,
        dst: std::path::PathBuf,
        files: usize,
        error: Option<String>,
    },
    /// 多服务器备份：某个主云盘文件复制到备份云盘的结果。
    Replication {
        primary_provider: String,
        primary_file_id: String,
        target_provider: String,
        target_file_id: Option<String>,
        op: String,
        rel_path: String,
        hash: String,
        ok: bool,
        /// 目标不支持该格式（例如官方云盘备份非 Markdown）时跳过，不算失败。
        skipped: bool,
        error: Option<String>,
    },
    Error {
        provider_id: String,
        op: String,
        message: String,
    },
}

/// 界面持有的句柄（请求发送端 + 事件接收端）。
pub struct CloudHandle {
    tx: Sender<CloudRequest>,
    rx: Receiver<CloudEvent>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl CloudHandle {
    /// 启动后台线程。
    pub fn spawn(paths: CloudPaths) -> Result<Self> {
        paths.ensure()?;
        let index = Arc::new(Index::open(&paths.index_db())?);
        let (tx_req, rx_req) = channel::<CloudRequest>();
        let (tx_evt, rx_evt) = channel::<CloudEvent>();
        let worker = CloudWorker::new(paths, index, tx_evt).with_requests(tx_req.clone());
        let thread = std::thread::Builder::new()
            .name("markd-cloud".into())
            .spawn(move || worker.run(rx_req))
            .map_err(|e| CloudError::Io(format!("启动云盘同步线程失败：{e}")))?;
        Ok(Self {
            tx: tx_req,
            rx: rx_evt,
            thread: Some(thread),
        })
    }

    /// 克隆一份请求发送端（供后台线程直接投递请求，例如大文件读取后上传）。
    pub fn sender(&self) -> std::sync::mpsc::Sender<CloudRequest> {
        self.tx.clone()
    }

    pub fn send(&self, req: CloudRequest) -> Result<()> {
        self.tx
            .send(req)
            .map_err(|_| CloudError::Provider("云盘同步线程已退出".into()))
    }

    /// 非阻塞取一个事件（egui 每帧调用）。
    pub fn try_recv(&self) -> Option<CloudEvent> {
        self.rx.try_recv().ok()
    }

    /// 阻塞等待事件（测试/命令行用）。
    pub fn recv_timeout(&self, timeout: Duration) -> Option<CloudEvent> {
        self.rx.recv_timeout(timeout).ok()
    }

    /// 等待一个满足条件的事件（测试用），其它事件被丢弃。
    pub fn wait_for(
        &self,
        timeout: Duration,
        mut pred: impl FnMut(&CloudEvent) -> bool,
    ) -> Option<CloudEvent> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return None;
            }
            match self.rx.recv_timeout(left) {
                Ok(ev) if pred(&ev) => return Some(ev),
                Ok(_) => continue,
                Err(_) => return None,
            }
        }
    }
}

impl Drop for CloudHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(CloudRequest::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// 后台工作线程本体。
pub struct CloudWorker {
    paths: CloudPaths,
    index: Arc<Index>,
    events: Sender<CloudEvent>,
    engines: HashMap<String, SyncEngine>,
    folder_links: Vec<FolderLink>,
    folder_meta: HashMap<String, FolderMeta>,
    folder_busy: Arc<Mutex<HashSet<String>>>,
    folder_prefs: WorkerPrefs,
    /// 多服务器备份：主云盘 id 与启用的备份云盘 id 列表。
    replication_primary: String,
    replication_backups: Vec<String>,
    /// 官方云盘 API 客户端（分享 / 团队空间 / 空间文件浏览）。
    official_clients: HashMap<String, CloudClient>,
    tx_self: Option<Sender<CloudRequest>>,
}

impl CloudWorker {
    pub fn new(paths: CloudPaths, index: Arc<Index>, events: Sender<CloudEvent>) -> Self {
        let folder_links = folder_sync::load_links(&paths);
        let folder_meta = Self::load_folder_meta(&paths);
        let _ = index.rep_reset_running();
        Self {
            paths,
            index,
            events,
            engines: HashMap::new(),
            folder_links,
            folder_meta,
            folder_busy: Arc::new(Mutex::new(HashSet::new())),
            folder_prefs: WorkerPrefs::default(),
            replication_primary: "official".into(),
            replication_backups: Vec::new(),
            official_clients: HashMap::new(),
            tx_self: None,
        }
    }

    /// 注入请求发送端：文件夹同步在独立线程里跑，结束后通过它把结果投回本线程。
    pub fn with_requests(mut self, tx: Sender<CloudRequest>) -> Self {
        self.tx_self = Some(tx);
        self
    }

    /// 确保云端逻辑目录 `rel` 及其所有父目录存在（已存在则复用，不报重名）。
    fn ensure_remote_dir(
        &mut self,
        provider_id: &str,
        engine: &SyncEngine,
        rel: &str,
        ensured: &mut HashSet<String>,
    ) -> Result<()> {
        let rel = crate::model::normalize_rel(rel)?;
        if rel.is_empty() {
            return Ok(());
        }
        let mut parent = String::new();
        for seg in rel.split('/') {
            let cur = crate::model::join_rel(&parent, seg);
            if ensured.contains(&cur) {
                parent = cur;
                continue;
            }
            let existing = engine.backend().find_by_rel(&cur)?;
            match existing {
                Some(m) if !m.deleted && m.is_dir() => {
                    ensured.insert(cur.clone());
                }
                Some(m) if !m.deleted => {
                    return Err(CloudError::AlreadyExists(format!(
                        "目标位置已有同名文件：{cur}"
                    )));
                }
                _ => match engine.create_folder(&parent, seg) {
                    Ok(meta) => {
                        self.enqueue_replication(
                            provider_id,
                            &meta.file_id,
                            "mkdir",
                            &meta.rel_path(),
                            "",
                            &meta.name,
                            &meta.hash,
                        );
                        ensured.insert(cur.clone());
                    }
                    Err(CloudError::AlreadyExists(_)) => {
                        let ok = engine
                            .backend()
                            .find_by_rel(&cur)?
                            .is_some_and(|m| !m.deleted && m.is_dir());
                        if !ok {
                            return Err(CloudError::AlreadyExists(format!(
                                "目标位置已有同名文件：{cur}"
                            )));
                        }
                        ensured.insert(cur.clone());
                    }
                    Err(e) => return Err(e),
                },
            }
            parent = cur;
        }
        Ok(())
    }

    /// 为同名文件生成不冲突的名称：`笔记.md` → `笔记(1).md`、`笔记(2).md`…
    fn free_upload_name(engine: &SyncEngine, parent: &str, name: &str) -> Result<String> {
        let rel = crate::model::join_rel(parent, name);
        if engine.backend().find_by_rel(&rel)?.is_none() {
            return Ok(name.to_string());
        }
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() && !e.is_empty() => (s, Some(e)),
            _ => (name, None),
        };
        for n in 1..=9999u32 {
            let candidate = match ext {
                Some(e) => format!("{stem}({n}).{e}"),
                None => format!("{stem}({n})"),
            };
            let rel = crate::model::join_rel(parent, &candidate);
            if engine.backend().find_by_rel(&rel)?.is_none() {
                return Ok(candidate);
            }
        }
        Err(CloudError::other("同名文件过多，无法生成新文件名"))
    }

    fn push_upload_failure(failed: &mut Vec<String>, rel: &str, e: impl std::fmt::Display) {
        if failed.len() < 12 {
            failed.push(format!("{rel}：{e}"));
        }
    }

    /// 手动上传批次：后台读取本机文件 / 文件夹，按目标目录递归建目录并上传。
    #[allow(clippy::too_many_arguments)]
    fn upload_local_batch(
        &mut self,
        provider_id: &str,
        engine: &SyncEngine,
        sources: &[std::path::PathBuf],
        target_parent: &str,
        keep_root_folder: bool,
        conflict: UploadConflictPolicy,
    ) -> (usize, usize, Vec<String>) {
        let mut uploaded = 0usize;
        let mut skipped = 0usize;
        let mut failed: Vec<String> = Vec::new();
        let target_parent = match crate::model::normalize_rel(target_parent) {
            Ok(p) => p,
            Err(e) => return (0, 0, vec![e.to_string()]),
        };
        let mut ensured: HashSet<String> = HashSet::new();
        if let Err(e) = self.ensure_remote_dir(provider_id, engine, &target_parent, &mut ensured) {
            return (0, 0, vec![format!("目标文件夹不可用：{e}")]);
        }
        enum Entry {
            Dir { parent: String, name: String },
            File { parent: String, name: String, path: std::path::PathBuf },
        }
        fn walk(dir: &std::path::Path, remote_parent: &str, out: &mut Vec<Entry>) {
            let Ok(rd) = std::fs::read_dir(dir) else { return };
            let mut entries: Vec<_> = rd.flatten().collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                let p = e.path();
                if p.is_dir() {
                    out.push(Entry::Dir { parent: remote_parent.to_string(), name: name.clone() });
                    let child = crate::model::join_rel(remote_parent, &name);
                    walk(&p, &child, out);
                } else if p.is_file() {
                    out.push(Entry::File {
                        parent: remote_parent.to_string(),
                        name,
                        path: p,
                    });
                }
            }
        }
        let mut entries: Vec<Entry> = Vec::new();
        for src in sources {
            if src.is_dir() {
                if keep_root_folder {
                    let name = match src.file_name() {
                        Some(n) => n.to_string_lossy().to_string(),
                        None => continue,
                    };
                    entries.push(Entry::Dir { parent: target_parent.clone(), name: name.clone() });
                    let child = crate::model::join_rel(&target_parent, &name);
                    walk(src, &child, &mut entries);
                } else {
                    walk(src, &target_parent, &mut entries);
                }
            } else if src.is_file() {
                if let Some(name) = src.file_name().map(|n| n.to_string_lossy().to_string()) {
                    entries.push(Entry::File {
                        parent: target_parent.clone(),
                        name,
                        path: src.clone(),
                    });
                }
            }
        }
        let official = provider_id == crate::model::OFFICIAL_PROVIDER_ID;
        for entry in entries {
            match entry {
                Entry::Dir { parent, name } => {
                    let rel = crate::model::join_rel(&parent, &name);
                    if let Err(e) =
                        self.ensure_remote_dir(provider_id, engine, &rel, &mut ensured)
                    {
                        Self::push_upload_failure(&mut failed, &rel, e);
                    }
                }
                Entry::File { parent, name, path } => {
                    let rel = crate::model::join_rel(&parent, &name);
                    if official && !is_markdown_name(&name) {
                        skipped += 1;
                        continue;
                    }
                    if let Err(e) =
                        self.ensure_remote_dir(provider_id, engine, &parent, &mut ensured)
                    {
                        Self::push_upload_failure(&mut failed, &rel, e);
                        continue;
                    }
                    let data = match std::fs::read(&path) {
                        Ok(d) => d,
                        Err(e) => {
                            Self::push_upload_failure(&mut failed, &rel, e);
                            continue;
                        }
                    };
                    let existing = match engine.backend().find_by_rel(&rel) {
                        Ok(m) => m.filter(|m| !m.deleted),
                        Err(e) => {
                            Self::push_upload_failure(&mut failed, &rel, e);
                            continue;
                        }
                    };
                    let (final_name, target_id) = match (&existing, conflict) {
                        (Some(_), UploadConflictPolicy::Skip) => {
                            skipped += 1;
                            continue;
                        }
                        (Some(m), UploadConflictPolicy::Overwrite) => {
                            if m.is_dir() {
                                Self::push_upload_failure(
                                    &mut failed,
                                    &rel,
                                    "目标位置存在同名文件夹",
                                );
                                continue;
                            }
                            (name.clone(), Some(m.file_id.clone()))
                        }
                        (Some(_), UploadConflictPolicy::KeepBoth) => {
                            match Self::free_upload_name(engine, &parent, &name) {
                                Ok(n) => (n, None),
                                Err(e) => {
                                    Self::push_upload_failure(&mut failed, &rel, e);
                                    continue;
                                }
                            }
                        }
                        (None, _) => (name.clone(), None),
                    };
                    match engine.save_or_update_file(
                        &parent,
                        &final_name,
                        &data,
                        target_id.as_deref(),
                    ) {
                        Ok((meta, _updated)) => {
                            self.enqueue_replication(
                                provider_id,
                                &meta.file_id,
                                "upsert",
                                &meta.rel_path(),
                                "",
                                &meta.name,
                                &meta.hash,
                            );
                            uploaded += 1;
                        }
                        Err(e) => Self::push_upload_failure(
                            &mut failed,
                            &crate::model::join_rel(&parent, &final_name),
                            e,
                        ),
                    }
                }
            }
        }
        (uploaded, skipped, failed)
    }

    pub fn run(mut self, rx: Receiver<CloudRequest>) {
        let mut last_doc = Instant::now();
        let mut last_folder = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(CloudRequest::Shutdown) => break,
                Ok(req) => self.handle(req),
                Err(RecvTimeoutError::Timeout) => {
                    if last_doc.elapsed() >= AUTO_SYNC_INTERVAL {
                        last_doc = Instant::now();
                        self.auto_sync();
                    }
                    if last_folder.elapsed() >= FOLDER_AUTO_SYNC_INTERVAL {
                        last_folder = Instant::now();
                        self.folder_auto_tick();
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
            // 复制任务（主云盘 → 备份云盘）由后台线程按退避时间驱动，不阻塞界面。
            self.process_replication(16);
        }
    }

    fn emit(&self, ev: CloudEvent) {
        let _ = self.events.send(ev);
    }

    fn engine(&self, provider_id: &str) -> Option<SyncEngine> {
        self.engines.get(provider_id).cloned()
    }

    /// 执行一次云盘第三轮 API 调用（分享链接、团队空间、空间文件浏览），结果以事件回传。
    fn handle_api_call(&mut self, provider_id: &str, op: &str, params: &serde_json::Value) {
        let Some(client) = self.official_clients.get(provider_id).cloned() else {
            self.emit(CloudEvent::ApiError {
                provider_id: provider_id.to_string(),
                op: op.to_string(),
                message: "该云盘不支持分享与团队空间（仅官方云盘可用）".into(),
            });
            return;
        };
        let s = |key: &str| params.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let i = |key: &str| params.get(key).and_then(|v| v.as_i64());
        let result: crate::error::Result<serde_json::Value> = match op {
            "share_list" => {
                let file_id = params.get("file_id").and_then(|v| v.as_str()).filter(|v| !v.is_empty());
                let space_id = params.get("space_id").and_then(|v| v.as_str()).filter(|v| !v.is_empty());
                client.list_shares(file_id, space_id)
            }
            "share_create" => {
                let req = params.get("req").cloned().unwrap_or(serde_json::Value::Null);
                client.create_share(&req)
            }
            "share_update" => {
                let req = params.get("req").cloned().unwrap_or(serde_json::Value::Null);
                client.update_share(&s("share_id"), &req)
            }
            "share_revoke" => client.revoke_share(&s("share_id")),
            "share_delete" => client.delete_share(&s("share_id")),
            "space_list" => client.list_spaces(),
            "space_create" => client.create_space(&s("name"), &s("description")),
            "space_update" => {
                let req = params.get("req").cloned().unwrap_or(serde_json::Value::Null);
                client.update_space(&s("space_id"), &req)
            }
            "space_delete" => client.delete_space(&s("space_id")),
            "space_members" => client.list_space_members(&s("space_id")),
            "space_member_role" => client.update_space_member_role(&s("space_id"), i("user_id").unwrap_or(0), &s("role")),
            "space_member_remove" => client.remove_space_member(&s("space_id"), i("user_id").unwrap_or(0)),
            "space_leave" => client.leave_space(&s("space_id")),
            "space_transfer" => client.transfer_space_owner(&s("space_id"), i("user_id").unwrap_or(0)),
            "space_invite_create" => client.create_space_invite(
                &s("space_id"),
                &s("role"),
                i("expires_in_seconds"),
                i("max_uses").map(|v| v as i32),
            ),
            "space_invite_list" => client.list_space_invites(&s("space_id")),
            "space_invite_revoke" => client.revoke_space_invite(&s("space_id"), &s("invite_id")),
            "space_invite_accept" => client.accept_space_invite(&s("token")),
            "space_files_list" => client.list_space_files(
                &s("space_id"),
                &s("prefix"),
                params.get("recursive").and_then(|v| v.as_bool()).unwrap_or(true),
            ),
            other => {
                self.emit(CloudEvent::ApiError {
                    provider_id: provider_id.to_string(),
                    op: other.to_string(),
                    message: format!("未知的云盘操作：{other}"),
                });
                return;
            }
        };
        match result {
            Ok(data) => self.emit(CloudEvent::ApiResult {
                provider_id: provider_id.to_string(),
                op: op.to_string(),
                data,
            }),
            Err(e) => self.emit(CloudEvent::ApiError {
                provider_id: provider_id.to_string(),
                op: op.to_string(),
                message: e.to_string(),
            }),
        }
    }

    fn handle(&mut self, req: CloudRequest) {
        match req {
            CloudRequest::Shutdown => {}
            CloudRequest::RegisterProvider { config, secret } => {
                let id = config.id.clone();
                match self.build_provider_engine(&config, &secret) {
                    Ok(engine) => {
                        self.engines.insert(id, engine);
                    }
                    Err(e) => self.emit(CloudEvent::Error {
                        provider_id: config.id,
                        op: "register".into(),
                        message: e.to_string(),
                    }),
                }
            }
            CloudRequest::RegisterOfficial {
                base_url,
                token,
                device_id,
                device_name,
            } => {
                let client = CloudClient::new(&base_url, Arc::new(StaticToken(token)), &device_id);
                self.official_clients.insert("official".into(), client.clone());
                let backend: Arc<dyn CloudBackend> = Arc::new(OfficialBackend::new(client));
                let cfg = SyncConfig::new("official", device_id, device_name);
                let engine = SyncEngine::new(backend, self.index.clone(), self.paths.clone(), cfg);
                self.engines.insert("official".into(), engine);
            }
            CloudRequest::InitWorkspace {
                provider_id,
                account_id,
                device_name,
            } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                match engine.backend().init_workspace(&account_id, &device_name) {
                    Ok(info) => {
                        if let Ok(json) = serde_json::to_string(&info) {
                            let _ = self.index.set_workspace_json(&provider_id, &json);
                        }
                        self.emit(CloudEvent::WorkspaceReady {
                            provider_id: provider_id.clone(),
                            info,
                        });
                        self.sync_cycle(&provider_id);
                    }
                    Err(e) => self.emit(CloudEvent::Error {
                        provider_id,
                        op: "init_workspace".into(),
                        message: e.to_string(),
                    }),
                }
            }
            CloudRequest::InspectWorkspace { provider_id } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                match engine.backend().workspace() {
                    Ok(state) => {
                        if let WorkspaceState::Ready(info) = &state {
                            if let Ok(json) = serde_json::to_string(info) {
                                let _ = self.index.set_workspace_json(&provider_id, &json);
                            }
                        }
                        self.emit(CloudEvent::WorkspaceChecked { provider_id, state });
                    }
                    Err(e) => self.emit(CloudEvent::Error {
                        provider_id,
                        op: "workspace".into(),
                        message: e.to_string(),
                    }),
                }
            }
            CloudRequest::Open {
                provider_id,
                file_id,
            } => self.open(&provider_id, &file_id, true),
            CloudRequest::Download {
                provider_id,
                file_id,
            } => self.open(&provider_id, &file_id, false),
            CloudRequest::OpenByPath { provider_id, rel } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                let found = engine.backend().find_by_rel(&rel).and_then(|o| match o {
                    Some(m) => Ok(Some(m)),
                    None => engine.index().all(&provider_id).map(|all| {
                        all.into_iter()
                            .find(|e| !e.deleted && e.rel_path() == rel)
                            .map(|e| e.to_meta())
                    }),
                });
                match found {
                    Ok(Some(meta)) => self.open(&provider_id, &meta.file_id, true),
                    Ok(None) => self.emit(CloudEvent::Error {
                        provider_id,
                        op: "open".into(),
                        message: format!("云端与本地都找不到：{rel}"),
                    }),
                    Err(e) => self.emit(CloudEvent::Error {
                        provider_id,
                        op: "open".into(),
                        message: e.to_string(),
                    }),
                }
            }
            CloudRequest::NotifySaved {
                provider_id,
                file_id,
            } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                if let Err(e) = engine.notify_local_saved(&file_id) {
                    self.emit(CloudEvent::Error {
                        provider_id,
                        op: "notify_saved".into(),
                        message: e.to_string(),
                    });
                    return;
                }
                self.push_and_report(&provider_id, &engine);
            }
            CloudRequest::SyncNow { provider_id } => self.sync_cycle(&provider_id),
            CloudRequest::Pull { provider_id } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                match engine.sync_pull(0) {
                    Ok(r) => self.emit_synced(&provider_id, r),
                    Err(e) => self.emit_error(&provider_id, "pull", e),
                }
            }
            CloudRequest::ListRemote {
                provider_id,
                prefix,
                recursive,
            } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                match engine.list_remote(&prefix, recursive) {
                    Ok(files) => self.emit(CloudEvent::Listed { provider_id, files }),
                    Err(e) => self.emit_error(&provider_id, "list", e),
                }
            }
            CloudRequest::ListLocal { provider_id } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                match engine.list_local() {
                    Ok(entries) => {
                        let list = entries
                            .into_iter()
                            .map(|e| {
                                let rel = e.rel_path();
                                (e.file_id, rel, e.rev, e.hash)
                            })
                            .collect();
                        self.emit(CloudEvent::LocalListed {
                            provider_id,
                            entries: list,
                        });
                    }
                    Err(e) => self.emit_error(&provider_id, "list_local", e),
                }
            }
            CloudRequest::Mkdir {
                provider_id,
                parent,
                name,
            } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                match engine.create_folder(&parent, &name) {
                    Ok(meta) => {
                        self.enqueue_replication(
                            &provider_id,
                            &meta.file_id,
                            "mkdir",
                            &meta.rel_path(),
                            "",
                            &meta.name,
                            &meta.hash,
                        );
                        self.emit(CloudEvent::Meta { provider_id, meta })
                    }
                    Err(e) => self.emit_error(&provider_id, "mkdir", e),
                }
            }
            CloudRequest::CreateFile {
                provider_id,
                parent,
                name,
            } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                let rel = crate::model::join_rel(&parent, &name);
                match engine.backend().find_by_rel(&rel) {
                    Ok(Some(m)) if !m.deleted => {
                        self.emit_error(
                            &provider_id,
                            "create_file",
                            CloudError::AlreadyExists(format!("已存在同名文件或文件夹：{name}")),
                        );
                    }
                    Ok(_) => match engine.save_or_update_file(&parent, &name, b"", None) {
                        Ok((meta, _)) => {
                            self.enqueue_replication(
                                &provider_id,
                                &meta.file_id,
                                "upsert",
                                &meta.rel_path(),
                                "",
                                &meta.name,
                                &meta.hash,
                            );
                            self.emit(CloudEvent::Meta { provider_id, meta })
                        }
                        Err(e) => self.emit_error(&provider_id, "create_file", e),
                    },
                    Err(e) => self.emit_error(&provider_id, "create_file", e),
                }
            }
            CloudRequest::CopyEntry {
                provider_id,
                file_id,
                dest_parent,
            } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                match engine.copy_entry(&file_id, &dest_parent) {
                    Ok(meta) => self.emit(CloudEvent::Meta { provider_id, meta }),
                    Err(e) => self.emit_error(&provider_id, "copy", e),
                }
            }
            CloudRequest::ListFolders { provider_id } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                match engine.list_remote("", true) {
                    Ok(list) => {
                        let mut folders: Vec<String> = list
                            .into_iter()
                            .filter(|m| m.is_dir() && !m.deleted)
                            .map(|m| m.rel_path())
                            .collect();
                        folders.sort();
                        folders.dedup();
                        self.emit(CloudEvent::Folders {
                            provider_id,
                            folders,
                        });
                    }
                    Err(e) => self.emit_error(&provider_id, "list_folders", e),
                }
            }
            CloudRequest::ListAll { provider_id } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                match engine.list_remote("", true) {
                    Ok(files) => self.emit(CloudEvent::AllListed { provider_id, files }),
                    Err(e) => self.emit_error(&provider_id, "list_all", e),
                }
            }
            CloudRequest::RefreshQuota { provider_id } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                match engine.backend().usage() {
                    Ok(quota) => self.emit(CloudEvent::QuotaUpdated { provider_id, quota }),
                    Err(e) => self.emit_error(&provider_id, "quota", e),
                }
            }
            CloudRequest::ListTrash { provider_id } => {
                let entries = trash::list_trash(&self.paths, &provider_id);
                self.emit(CloudEvent::TrashListed {
                    provider_id,
                    entries,
                });
            }
            CloudRequest::RestoreTrash {
                provider_id,
                file_id,
            } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                match trash::restore_entry(engine.backend().as_ref(), &self.paths, &provider_id, &file_id) {
                    Ok(metas) => {
                        if let Some(root) = metas.first() {
                            self.enqueue_replication(
                                &provider_id,
                                &root.file_id,
                                "upsert",
                                &root.rel_path(),
                                "",
                                &root.name,
                                &root.hash,
                            );
                        }
                        self.emit(CloudEvent::BatchDone {
                            provider_id: provider_id.clone(),
                            op: BatchOp::Restore,
                            succeeded: 1,
                            failed: Vec::new(),
                        });
                        let files = metas
                            .first()
                            .map(|m| SyncedFile {
                                file_id: m.file_id.clone(),
                                name: m.name.clone(),
                                rel_path: m.rel_path(),
                                action: SyncFileAction::Update,
                            })
                            .into_iter()
                            .collect();
                        self.emit(CloudEvent::Synced {
                            provider_id: provider_id.clone(),
                            uploaded: 0,
                            applied: 1,
                            conflicts: Vec::new(),
                            errors: Vec::new(),
                            files,
                        });
                    }
                    Err(e) => self.emit_error(&provider_id, "restore", e),
                }
                self.emit_trash_list(&provider_id);
                self.emit_quota(&provider_id);
            }
            CloudRequest::PurgeTrash {
                provider_id,
                file_id,
            } => {
                if let Err(e) = trash::purge_entry(&self.paths, &provider_id, &file_id) {
                    self.emit_error(&provider_id, "purge", e);
                }
                self.emit_trash_list(&provider_id);
            }
            CloudRequest::EmptyTrash { provider_id } => {
                if let Err(e) = trash::empty_trash(&self.paths, &provider_id) {
                    self.emit_error(&provider_id, "empty_trash", e);
                }
                self.emit_trash_list(&provider_id);
            }
            CloudRequest::BatchOperate {
                provider_id,
                op,
                file_ids,
                dest_parent,
            } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                let mut succeeded = 0usize;
                let mut failed: Vec<(String, String)> = Vec::new();
                for file_id in &file_ids {
                    let res: Result<()> = (|| {
                        let old = engine
                            .backend()
                            .stat(file_id)?
                            .filter(|m| !m.deleted)
                            .ok_or_else(|| CloudError::NotFound(file_id.clone()))?;
                        match op {
                            BatchOp::Move => {
                                if old.parent == dest_parent {
                                    return Ok(());
                                }
                                if old.is_dir()
                                    && trash::is_same_or_descendant(
                                        &dest_parent,
                                        &old.rel_path(),
                                    )
                                {
                                    return Err(CloudError::InvalidPath(
                                        "不能把文件夹移动到它自己或子文件夹里".into(),
                                    ));
                                }
                                let meta = engine.rename_entry(file_id, &dest_parent, &old.name)?;
                                self.enqueue_replication(
                                    &provider_id,
                                    &meta.file_id,
                                    "rename",
                                    &meta.rel_path(),
                                    &old.rel_path(),
                                    &meta.name,
                                    &meta.hash,
                                );
                            }
                            BatchOp::Copy => {
                                let meta = engine.copy_entry(file_id, &dest_parent)?;
                                self.enqueue_replication(
                                    &provider_id,
                                    &meta.file_id,
                                    "upsert",
                                    &meta.rel_path(),
                                    "",
                                    &meta.name,
                                    &meta.hash,
                                );
                            }
                            BatchOp::Restore => {
                                return Err(CloudError::Unsupported(
                                    "批量恢复请使用回收站恢复接口".into(),
                                ));
                            }
                            BatchOp::Delete => {
                                trash::backup_entry(
                                    engine.backend().as_ref(),
                                    &self.paths,
                                    &provider_id,
                                    &old,
                                    now_ms(),
                                )?;
                                engine.delete_entry(file_id)?;
                                self.enqueue_replication(
                                    &provider_id,
                                    file_id,
                                    "delete",
                                    &old.rel_path(),
                                    "",
                                    &old.name,
                                    &old.hash,
                                );
                            }
                        }
                        Ok(())
                    })();
                    match res {
                        Ok(()) => succeeded += 1,
                        Err(e) => failed.push((file_id.clone(), e.to_string())),
                    }
                }
                self.emit(CloudEvent::BatchDone {
                    provider_id: provider_id.clone(),
                    op,
                    succeeded,
                    failed,
                });
                if succeeded > 0 {
                    self.emit(CloudEvent::Synced {
                        provider_id: provider_id.clone(),
                        uploaded: 0,
                        applied: succeeded,
                        conflicts: Vec::new(),
                        errors: Vec::new(),
                        files: Vec::new(),
                    });
                }
                self.emit_trash_list(&provider_id);
                self.emit_quota(&provider_id);
            }
            CloudRequest::DownloadFolder {
                provider_id,
                file_id,
                dst_dir,
            } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                let result = (|| -> Result<(String, usize)> {
                    let meta = engine
                        .backend()
                        .stat(&file_id)?
                        .filter(|m| !m.deleted)
                        .ok_or_else(|| CloudError::NotFound(file_id.to_string()))?;
                    std::fs::create_dir_all(&dst_dir)?;
                    let root = dst_dir.join(&meta.name);
                    if !meta.is_dir() {
                        let data = engine.backend().read(&file_id)?;
                        std::fs::write(&root, data)?;
                        return Ok((meta.name.clone(), 1));
                    }
                    std::fs::create_dir_all(&root)?;
                    let prefix = format!("{}/", meta.rel_path());
                    let mut entries = engine.backend().list(&meta.rel_path(), true)?;
                    entries.sort_by_key(|m| m.rel_path().matches('/').count());
                    let mut files = 0usize;
                    for e in entries {
                        if e.deleted || e.file_id == file_id {
                            continue;
                        }
                        let Some(sub) = e.rel_path().strip_prefix(&prefix).map(|s| s.to_string())
                        else {
                            continue;
                        };
                        if sub.is_empty() {
                            continue;
                        }
                        let target = crate::paths::safe_local_join(&root, &sub)?;
                        if e.is_dir() {
                            std::fs::create_dir_all(&target)?;
                        } else {
                            if let Some(p) = target.parent() {
                                std::fs::create_dir_all(p)?;
                            }
                            let data = engine.backend().read(&e.file_id)?;
                            std::fs::write(&target, data)?;
                            files += 1;
                        }
                    }
                    Ok((meta.name.clone(), files))
                })();
                match result {
                    Ok((name, files)) => self.emit(CloudEvent::BatchDownloaded {
                        provider_id,
                        name,
                        dst: dst_dir,
                        files,
                        error: None,
                    }),
                    Err(e) => self.emit(CloudEvent::BatchDownloaded {
                        provider_id,
                        name: String::new(),
                        dst: dst_dir,
                        files: 0,
                        error: Some(e.to_string()),
                    }),
                }
            }
            CloudRequest::Rename {
                provider_id,
                file_id,
                parent,
                name,
            } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                let old_meta = engine.backend().stat(&file_id).ok().flatten();
                match engine.rename_entry(&file_id, &parent, &name) {
                    Ok(meta) => {
                        self.enqueue_replication(
                            &provider_id,
                            &meta.file_id,
                            "rename",
                            &meta.rel_path(),
                            old_meta
                                .as_ref()
                                .map(|m| m.rel_path())
                                .unwrap_or_default()
                                .as_str(),
                            &meta.name,
                            &meta.hash,
                        );
                        self.emit(CloudEvent::Meta { provider_id, meta })
                    }
                    Err(e) => self.emit_error(&provider_id, "rename", e),
                }
            }
            CloudRequest::Delete {
                provider_id,
                file_id,
            } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                match self.delete_with_trash(&provider_id, &engine, &file_id) {
                    Ok(()) => {
                        let files = engine
                            .index()
                            .get(&provider_id, &file_id)
                            .ok()
                            .flatten()
                            .map(|e| SyncedFile {
                                file_id: e.file_id.clone(),
                                name: e.name.clone(),
                                rel_path: e.rel_path(),
                                action: SyncFileAction::Delete,
                            })
                            .into_iter()
                            .collect();
                        self.emit(CloudEvent::Synced {
                            provider_id: provider_id.clone(),
                            uploaded: 0,
                            applied: 1,
                            conflicts: Vec::new(),
                            errors: Vec::new(),
                            files,
                        });
                        self.emit_trash_list(&provider_id);
                        self.emit_quota(&provider_id);
                    }
                    Err(e) => self.emit_error(&provider_id, "delete", e),
                }
            }
            CloudRequest::SaveNew {
                provider_id,
                parent,
                name,
                data,
            } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                // 上传入口统一走「同名即更新」：重复上传同名文件应覆盖为新内容而不是报已存在
                match engine.save_or_update_file(&parent, &name, &data, None) {
                    Ok((meta, _updated)) => {
                        self.enqueue_replication(
                            &provider_id,
                            &meta.file_id,
                            "upsert",
                            &meta.rel_path(),
                            "",
                            &meta.name,
                            &meta.hash,
                        );
                        self.emit(CloudEvent::Meta { provider_id, meta })
                    }
                    Err(e) => self.emit_error(&provider_id, "save_new", e),
                }
            }
            CloudRequest::ApiCall { provider_id, op, params } => {
                self.handle_api_call(&provider_id, &op, &params);
            }
            CloudRequest::Status { provider_id } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                match engine.status() {
                    Ok(state) => self.emit(CloudEvent::Status { provider_id, state }),
                    Err(e) => self.emit_error(&provider_id, "status", e),
                }
            }
            CloudRequest::ReadVersion {
                provider_id,
                file_id,
                rev,
            } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                match engine.backend().read_version(&file_id, rev) {
                    Ok(data) => self.emit(CloudEvent::Version {
                        provider_id,
                        file_id,
                        rev,
                        data,
                    }),
                    Err(e) => self.emit_error(&provider_id, "read_version", e),
                }
            }
            CloudRequest::ListVersions {
                provider_id,
                file_id,
            } => {
                let Some(engine) = self.engine(&provider_id) else {
                    return;
                };
                match engine.backend().list_versions(&file_id) {
                    Ok(versions) => self.emit(CloudEvent::Versions {
                        provider_id,
                        file_id,
                        versions,
                    }),
                    Err(e) => self.emit_error(&provider_id, "list_versions", e),
                }
            }
            CloudRequest::UploadDoc {
                provider_id,
                parent,
                name,
                data,
                tag,
                file_id,
                local_path,
            } => match self.engine(&provider_id) {
                Some(engine) => {
                    let mut upload_parent = parent.clone();
                    let mut upload_name = name.clone();
                    let mut preflight_err: Option<String> = None;
                    if file_id.is_none() {
                        // 新文档（或首次进入默认同步目录）：先确保目标文件夹存在。
                        let mut ensured = HashSet::new();
                        if let Err(e) = self.ensure_remote_dir(
                            &provider_id,
                            &engine,
                            &upload_parent,
                            &mut ensured,
                        ) {
                            preflight_err = Some(e.to_string());
                        } else if tag == 0 {
                            // 本地文档静默自动同步：云端已有同名文件时不要覆盖别人的文件，
                            // 自动生成 `名称(1).md` 新文件；映射会按回传的新名称保存。
                            let rel = crate::model::join_rel(&upload_parent, &upload_name);
                            match engine.backend().find_by_rel(&rel) {
                                Ok(Some(m)) if !m.deleted => {
                                    match Self::free_upload_name(&engine, &upload_parent, &upload_name) {
                                        Ok(n) => upload_name = n,
                                        Err(e) => preflight_err = Some(e.to_string()),
                                    }
                                }
                                Ok(_) => {}
                                Err(e) => preflight_err = Some(e.to_string()),
                            }
                        }
                    }
                    if let Some(e) = preflight_err {
                        self.emit(CloudEvent::DocUploaded {
                            provider_id,
                            tag,
                            name,
                            error: Some(e),
                            file_id: None,
                            local_path,
                        });
                        return;
                    }
                    let _ = &mut upload_parent;
                    match engine.save_or_update_file(
                        &upload_parent,
                        &upload_name,
                        &data,
                        file_id.as_deref(),
                    ) {
                        Ok((meta, _updated)) => {
                            self.enqueue_replication(
                                &provider_id,
                                &meta.file_id,
                                "upsert",
                                &meta.rel_path(),
                                "",
                                &meta.name,
                                &meta.hash,
                            );
                            self.emit(CloudEvent::DocUploaded {
                                provider_id,
                                tag,
                                name: meta.name,
                                error: None,
                                file_id: Some(meta.file_id),
                                local_path,
                            })
                        }
                        Err(e) => self.emit(CloudEvent::DocUploaded {
                            provider_id,
                            tag,
                            name: upload_name,
                            error: Some(e.to_string()),
                            file_id: None,
                            local_path,
                        }),
                    }
                }
                None => self.emit(CloudEvent::DocUploaded {
                    provider_id,
                    tag,
                    name,
                    error: Some("云盘尚未就绪，请稍后重试".into()),
                    file_id: None,
                    local_path,
                }),
            },
            CloudRequest::UploadLocal {
                provider_id,
                sources,
                target_parent,
                keep_root_folder,
                conflict,
            } => {
                let Some(engine) = self.engine(&provider_id) else {
                    self.emit(CloudEvent::UploadBatchDone {
                        provider_id,
                        uploaded: 0,
                        skipped: 0,
                        failed: vec!["云盘尚未就绪".into()],
                    });
                    return;
                };
                let (uploaded, skipped, failed) = self.upload_local_batch(
                    &provider_id,
                    &engine,
                    &sources,
                    &target_parent,
                    keep_root_folder,
                    conflict,
                );
                self.emit(CloudEvent::UploadBatchDone {
                    provider_id,
                    uploaded,
                    skipped,
                    failed,
                });
            }
            CloudRequest::FolderList => self.emit_folder_status(),
            CloudRequest::FolderAdd {
                provider_id,
                cloud_root,
                local_root,
            } => self.folder_add(provider_id, cloud_root, local_root),
            CloudRequest::FolderRemove { link_id } => {
                let before = self.folder_links.len();
                self.folder_links.retain(|l| l.id != link_id);
                if self.folder_links.len() != before {
                    self.persist_folder_links();
                    folder_sync::remove_snapshot(&self.paths, &link_id);
                    self.folder_meta.remove(&link_id);
                    self.persist_folder_meta();
                }
                self.emit_folder_status();
            }
            CloudRequest::FolderSetEnabled { link_id, enabled } => {
                let mut changed = false;
                if let Some(l) = self.folder_links.iter_mut().find(|l| l.id == link_id) {
                    if l.enabled != enabled {
                        l.enabled = enabled;
                        changed = true;
                    }
                }
                if changed {
                    self.persist_folder_links();
                    if enabled {
                        self.start_folder_sync(&link_id);
                    }
                }
                self.emit_folder_status();
            }
            CloudRequest::FolderSyncNow { link_id } => {
                self.start_folder_sync(&link_id);
            }
            CloudRequest::FolderSyncFinished { link_id, result } => {
                if let Ok(mut busy) = self.folder_busy.lock() {
                    busy.remove(&link_id);
                }
                let meta = match &result {
                    Ok(r) if r.errors.is_empty() => FolderMeta {
                        last_sync_ms: now_ms(),
                        summary: r.summary(),
                        ok: true,
                    },
                    Ok(r) => FolderMeta {
                        last_sync_ms: now_ms(),
                        summary: format!(
                            "{}（{} 项失败：{}）",
                            r.summary(),
                            r.errors.len(),
                            r.errors.first().cloned().unwrap_or_default()
                        ),
                        ok: false,
                    },
                    Err(e) => FolderMeta {
                        last_sync_ms: now_ms(),
                        summary: e.clone(),
                        ok: false,
                    },
                };
                self.folder_meta.insert(link_id, meta);
                self.persist_folder_meta();
                self.emit_folder_status();
            }
            CloudRequest::SetReplicationTargets { primary, backups } => {
                let old_backups = self.replication_backups.clone();
                self.replication_primary = if primary.is_empty() {
                    "official".into()
                } else {
                    primary
                };
                self.replication_backups = backups
                    .into_iter()
                    .filter(|b| !b.is_empty() && b != &self.replication_primary)
                    .collect();
                for old in old_backups {
                    if !self.replication_backups.contains(&old) {
                        let _ = self.index.rep_remove_for_target(&old);
                    }
                }
            }
            CloudRequest::RetryReplication => {
                let _ = self.index.rep_retry_all_failed(now_ms());
            }
            CloudRequest::BackfillReplication { target } => {
                self.backfill_replication(&target);
            }
            CloudRequest::SetSyncPrefs {
                sync_enabled,
                auto_sync,
                conflict_policy,
            } => {
                let was_auto = self.folder_prefs.auto_sync;
                self.folder_prefs = WorkerPrefs {
                    sync_enabled,
                    auto_sync,
                    conflict_policy,
                };
                if auto_sync && !was_auto {
                    self.folder_auto_tick();
                }
            }
        }
    }

    // ── 同步文件夹 ──────────────────────────────────────────────────

    fn load_folder_meta(paths: &CloudPaths) -> HashMap<String, FolderMeta> {
        let path = paths.root().join(FOLDER_META_FILE);
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn persist_folder_meta(&self) {
        let path = self.paths.root().join(FOLDER_META_FILE);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.folder_meta) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }

    fn persist_folder_links(&self) {
        if let Err(e) = folder_sync::save_links(&self.paths, &self.folder_links) {
            self.emit(CloudEvent::Error {
                provider_id: String::new(),
                op: "folder_add".into(),
                message: format!("保存同步文件夹配置失败：{e}"),
            });
        }
    }

    fn emit_trash_list(&self, provider_id: &str) {
        let entries = trash::list_trash(&self.paths, provider_id);
        self.emit(CloudEvent::TrashListed {
            provider_id: provider_id.to_string(),
            entries,
        });
    }

    fn emit_quota(&self, provider_id: &str) {
        if let Some(engine) = self.engine(provider_id)
            && let Ok(quota) = engine.backend().usage()
        {
            self.emit(CloudEvent::QuotaUpdated {
                provider_id: provider_id.to_string(),
                quota,
            });
        }
    }

    /// 删除前先写入本地回收站快照；快照失败时中止删除，避免不可恢复的数据丢失。
    fn delete_with_trash(
        &mut self,
        provider_id: &str,
        engine: &SyncEngine,
        file_id: &str,
    ) -> Result<()> {
        let meta = engine
            .backend()
            .stat(file_id)?
            .filter(|m| !m.deleted)
            .ok_or_else(|| CloudError::NotFound(file_id.to_string()))?;
        trash::backup_entry(
            engine.backend().as_ref(),
            &self.paths,
            provider_id,
            &meta,
            now_ms(),
        )?;
        engine.delete_entry(file_id)?;
        self.enqueue_replication(
            provider_id,
            file_id,
            "delete",
            &meta.rel_path(),
            "",
            &meta.name,
            &meta.hash,
        );
        Ok(())
    }

    fn emit_folder_status(&self) {
        let busy: HashSet<String> = self
            .folder_busy
            .lock()
            .map(|b| b.iter().cloned().collect())
            .unwrap_or_default();
        let links = self
            .folder_links
            .iter()
            .map(|l| {
                let m = self.folder_meta.get(&l.id).cloned().unwrap_or_default();
                FolderLinkStatus {
                    link: l.clone(),
                    syncing: busy.contains(&l.id),
                    last_sync_ms: m.last_sync_ms,
                    summary: m.summary,
                    ok: m.ok,
                }
            })
            .collect();
        self.emit(CloudEvent::FolderStatus { links });
    }

    fn folder_add(&mut self, provider_id: String, cloud_root: String, local_root: String) {
        let local = local_root.trim().to_string();
        if local.is_empty() || !std::path::Path::new(&local).is_dir() {
            self.emit(CloudEvent::Error {
                provider_id: String::new(),
                op: "folder_add".into(),
                message: format!("本地文件夹不存在或不是目录：{local}"),
            });
            return;
        }
        let local = std::fs::canonicalize(&local)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or(local);
        let cloud = cloud_root.trim().trim_matches('/').to_string();
        if cloud.split('/').any(|seg| seg == "." || seg == "..") {
            self.emit(CloudEvent::Error {
                provider_id: String::new(),
                op: "folder_add".into(),
                message: "云端目录不能包含 . 或 ..".into(),
            });
            return;
        }
        if self.engine(&provider_id).is_none() {
            self.emit(CloudEvent::Error {
                provider_id: String::new(),
                op: "folder_add".into(),
                message: "该云盘尚未就绪，请稍后重试".into(),
            });
            return;
        }
        if self
            .folder_links
            .iter()
            .any(|l| l.provider_id == provider_id && l.cloud_root == cloud && l.local_root == local)
        {
            self.emit(CloudEvent::Error {
                provider_id: String::new(),
                op: "folder_add".into(),
                message: "这个本地文件夹已经与同一云端目录关联过了".into(),
            });
            return;
        }
        let link = FolderLink::new(provider_id, cloud, local);
        let id = link.id.clone();
        self.folder_links.push(link);
        self.persist_folder_links();
        self.emit_folder_status();
        self.start_folder_sync(&id);
    }

    fn folder_auto_tick(&mut self) {
        if !self.folder_prefs.auto_sync {
            return;
        }
        let ids: Vec<String> = self
            .folder_links
            .iter()
            .filter(|l| l.enabled && self.engines.contains_key(&l.provider_id))
            .map(|l| l.id.clone())
            .collect();
        for id in ids {
            self.start_folder_sync(&id);
        }
    }

    /// 在独立线程里跑一轮文件夹同步（不阻塞秒开等主同步请求）。
    fn start_folder_sync(&mut self, link_id: &str) {
        let Some(link) = self.folder_links.iter().find(|l| l.id == link_id).cloned() else {
            return;
        };
        let Some(engine) = self.engine(&link.provider_id) else {
            self.folder_meta.insert(
                link.id.clone(),
                FolderMeta {
                    last_sync_ms: 0,
                    summary: "云盘尚未就绪".into(),
                    ok: false,
                },
            );
            self.emit_folder_status();
            return;
        };
        {
            let Ok(mut busy) = self.folder_busy.lock() else {
                return;
            };
            if busy.contains(&link.id) {
                return;
            }
            busy.insert(link.id.clone());
        }
        self.emit_folder_status();

        let backend: Arc<dyn CloudBackend> = engine.backend().clone();
        let paths = self.paths.clone();
        let opts = FolderSyncOptions {
            device_id: device_id_from_index(&self.index, &link.provider_id),
            device_name: DeviceInfo::platform_default_name().to_string(),
            conflict_policy: self.folder_prefs.conflict_policy,
        };
        let tx = self.tx_self.clone();
        let events = self.events.clone();
        let id = link.id.clone();
        let fallback_id = link.id.clone();
        let spawn = std::thread::Builder::new()
            .name("markd-folder-sync".into())
            .spawn(move || {
                let res = folder_sync::run_folder_sync(
                    backend.as_ref(),
                    &paths,
                    &link,
                    &opts,
                    &mut |_| {},
                )
                .map_err(|e| e.to_string());
                match tx {
                    Some(tx) => {
                        let _ = tx.send(CloudRequest::FolderSyncFinished {
                            link_id: id,
                            result: res,
                        });
                    }
                    None => {
                        let _ = events.send(CloudEvent::Error {
                            provider_id: String::new(),
                            op: "folder_sync".into(),
                            message: "同步文件夹后台通道不可用".into(),
                        });
                    }
                }
            });
        if let Err(e) = spawn {
            if let Ok(mut busy) = self.folder_busy.lock() {
                busy.remove(&fallback_id);
            }
            self.folder_meta.insert(
                fallback_id,
                FolderMeta {
                    last_sync_ms: now_ms(),
                    summary: format!("启动同步线程失败：{e}"),
                    ok: false,
                },
            );
            self.emit_folder_status();
        }
    }

    fn build_provider_engine(&self, config: &ProviderConfig, secret: &str) -> Result<SyncEngine> {
        let provider = build_provider(config, secret)?;
        let backend: Arc<dyn CloudBackend> = Arc::new(crate::backend::ProviderBackend::new(
            config.id.clone(),
            provider,
        ));
        let device = DeviceInfo::new(DeviceInfo::platform_default_name(), std::env::consts::OS);
        let _ = device;
        let cfg = SyncConfig::new(
            config.id.clone(),
            device_id_from_index(&self.index, &config.id),
            DeviceInfo::platform_default_name(),
        );
        Ok(SyncEngine::new(
            backend,
            self.index.clone(),
            self.paths.clone(),
            cfg,
        ))
    }

    fn open(&self, provider_id: &str, file_id: &str, require_markdown: bool) {
        let Some(engine) = self.engine(provider_id) else {
            return;
        };
        let ev_provider = provider_id.to_string();
        let ev_file = file_id.to_string();
        let ev_provider2 = provider_id.to_string();
        let ev_file2 = file_id.to_string();
        let mut on_event = |ev: OpenEvent| match ev {
            OpenEvent::Placeholder(meta) => self.emit(CloudEvent::Placeholder {
                provider_id: ev_provider.clone(),
                file_id: ev_file.clone(),
                meta,
            }),
            OpenEvent::Progress {
                downloaded, total, ..
            } => self.emit(CloudEvent::Progress {
                provider_id: ev_provider2.clone(),
                file_id: ev_file2.clone(),
                downloaded,
                total,
            }),
            OpenEvent::Ready { .. } => {}
        };
        let res = if require_markdown {
            engine.open(file_id, &mut on_event)
        } else {
            engine.open_for_download(file_id, &mut on_event)
        };
        match res {
            Ok(out) => self.emit(CloudEvent::Opened {
                provider_id: provider_id.to_string(),
                file_id: file_id.to_string(),
                path: out.path,
                from_cache: out.from_cache,
            }),
            Err(e) => self.emit_error(provider_id, "open", e),
        }
    }

    fn sync_cycle(&mut self, provider_id: &str) {
        let Some(engine) = self.engine(provider_id) else {
            return;
        };
        let dirty_ids: Vec<String> = engine
            .index()
            .dirty_files(provider_id)
            .map(|v| v.into_iter().map(|e| e.file_id).collect())
            .unwrap_or_default();
        let mut total = SyncReport::default();
        match engine.sync_pull(0) {
            Ok(r) => {
                total.changes_applied += r.changes_applied;
                total.conflicts.extend(r.conflicts);
                total.errors.extend(r.errors);
                total.files.extend(r.files);
            }
            Err(e) => total.errors.push(e.to_string()),
        }
        match engine.sync_push() {
            Ok(r) => {
                let push_ok = r.errors.is_empty();
                total.uploaded += r.uploaded;
                total.uploaded_bytes += r.uploaded_bytes;
                total.conflicts.extend(r.conflicts);
                total.errors.extend(r.errors);
                total.files.extend(r.files);
                if push_ok {
                    for fid in &dirty_ids {
                        self.enqueue_meta_replication(provider_id, fid, "upsert");
                    }
                }
            }
            Err(e) => total.errors.push(e.to_string()),
        }
        self.emit_synced(provider_id, total);
    }

    fn push_and_report(&self, provider_id: &str, engine: &SyncEngine) {
        let dirty: Vec<String> = engine
            .index()
            .dirty_files(provider_id)
            .map(|v| v.into_iter().map(|e| e.file_id).collect())
            .unwrap_or_default();
        match engine.sync_push() {
            Ok(r) => {
                if r.errors.is_empty() {
                    for fid in dirty {
                        self.enqueue_meta_replication(provider_id, &fid, "upsert");
                    }
                }
                self.emit_synced(provider_id, r)
            }
            Err(e) => self.emit_error(provider_id, "push", e),
        }
    }

    // ── 多服务器备份：复制任务 ─────────────────────────────────────

    #[allow(clippy::too_many_arguments)]
    fn enqueue_replication(
        &self,
        primary_provider: &str,
        primary_file_id: &str,
        op: &str,
        rel_path: &str,
        prev_rel_path: &str,
        name: &str,
        hash: &str,
    ) {
        if primary_provider != self.replication_primary {
            return;
        }
        for target in &self.replication_backups {
            if target == primary_provider {
                continue;
            }
            let _ = self.index.rep_enqueue(
                primary_provider,
                primary_file_id,
                target,
                op,
                rel_path,
                prev_rel_path,
                name,
                hash,
                now_ms(),
            );
        }
    }

    fn enqueue_meta_replication(&self, primary_provider: &str, file_id: &str, op: &str) {
        if primary_provider != self.replication_primary {
            return;
        }
        let Some(engine) = self.engine(primary_provider) else {
            return;
        };
        if let Ok(Some(meta)) = engine.backend().stat(file_id) {
            if !meta.deleted {
                self.enqueue_replication(
                    primary_provider,
                    &meta.file_id,
                    op,
                    &meta.rel_path(),
                    "",
                    &meta.name,
                    &meta.hash,
                );
            }
        }
    }

    fn backfill_replication(&mut self, target: &str) {
        let target = target.trim().to_string();
        if target.is_empty()
            || target == self.replication_primary
            || !self.replication_backups.contains(&target)
        {
            return;
        }
        if !self.engines.contains_key(&target) {
            return;
        }
        let Some(primary) = self.engine(&self.replication_primary) else {
            return;
        };
        let Ok(files) = primary.backend().list("", true) else {
            return;
        };
        let mut entries: Vec<CloudFileMeta> = files.into_iter().filter(|m| !m.deleted).collect();
        entries.sort_by_key(|m| (m.rel_path().matches('/').count(), m.is_dir()));
        for m in entries {
            let op = if m.is_dir() { "mkdir" } else { "upsert" };
            let _ = self.index.rep_enqueue(
                &self.replication_primary,
                &m.file_id,
                &target,
                op,
                &m.rel_path(),
                "",
                &m.name,
                &m.hash,
                now_ms(),
            );
        }
    }

    fn process_replication(&mut self, limit: usize) {
        let Ok(jobs) = self.index.rep_jobs_due(now_ms(), limit) else {
            return;
        };
        for job in jobs {
            self.run_replication_job(job);
        }
    }

    fn run_replication_job(&mut self, job: ReplicationJob) {
        let now = now_ms();
        let _ = self.index.rep_mark_running(&job.job_id, now);
        if job.primary_provider != self.replication_primary
            || job.target_provider == self.replication_primary
            || !self.replication_backups.contains(&job.target_provider)
        {
            let _ = self.index.rep_remove(&job.job_id);
            return;
        }
        let (Some(primary), Some(target)) = (
            self.engine(&job.primary_provider),
            self.engine(&job.target_provider),
        ) else {
            let err = "云盘尚未就绪，稍后重试".to_string();
            self.fail_replication(&job, &err, now);
            return;
        };
        // 官方云盘只支持 Markdown，非 Markdown 文件跳过官方备份目标。
        if job.target_provider == "official"
            && !job.rel_path.is_empty()
            && !is_markdown_name(&job.rel_path)
        {
            let _ = self.index.rep_remove(&job.job_id);
            self.emit(CloudEvent::Replication {
                primary_provider: job.primary_provider,
                primary_file_id: job.primary_file_id,
                target_provider: job.target_provider,
                target_file_id: None,
                op: job.op,
                rel_path: job.rel_path,
                hash: job.payload_hash,
                ok: false,
                skipped: true,
                error: Some("官方云盘只支持 Markdown，已跳过该文件".into()),
            });
            return;
        }
        match self.replicate_one(&primary, &target, &job) {
            Ok((target_file_id, hash, skipped)) => {
                let _ = self.index.rep_remove(&job.job_id);
                self.emit(CloudEvent::Replication {
                    primary_provider: job.primary_provider,
                    primary_file_id: job.primary_file_id,
                    target_provider: job.target_provider,
                    target_file_id,
                    op: job.op,
                    rel_path: job.rel_path,
                    hash,
                    ok: !skipped,
                    skipped,
                    error: if skipped {
                        Some("目标云盘不支持该操作，已跳过".into())
                    } else {
                        None
                    },
                });
            }
            Err(err) => self.fail_replication(&job, &err, now),
        }
    }

    fn fail_replication(&self, job: &ReplicationJob, err: &str, now: i64) {
        let attempts = job.attempts + 1;
        let backoff_ms = match attempts {
            0 | 1 => 30_000,
            2 => 120_000,
            3 => 600_000,
            _ => 1_800_000,
        };
        let _ = self
            .index
            .rep_mark_failed(&job.job_id, err, attempts, now + backoff_ms, now);
        self.emit(CloudEvent::Replication {
            primary_provider: job.primary_provider.clone(),
            primary_file_id: job.primary_file_id.clone(),
            target_provider: job.target_provider.clone(),
            target_file_id: None,
            op: job.op.clone(),
            rel_path: job.rel_path.clone(),
            hash: job.payload_hash.clone(),
            ok: false,
            skipped: false,
            error: Some(err.to_string()),
        });
    }

    /// 执行一条复制任务，返回 `(备份端 file_id, 内容哈希, 是否跳过)`。
    fn replicate_one(
        &self,
        primary: &SyncEngine,
        target: &SyncEngine,
        job: &ReplicationJob,
    ) -> std::result::Result<(Option<String>, String, bool), String> {
        let pbackend = primary.backend();
        let tbackend = target.backend();
        // 目标云目录尚未初始化时自动初始化，用户不用手动点「初始化」才能做备份。
        match tbackend.workspace().map_err(|e| e.to_string())? {
            WorkspaceState::Ready(_) => {}
            WorkspaceState::NotInitialized => {
                tbackend
                    .init_workspace("markd-backup", DeviceInfo::platform_default_name())
                    .map_err(|e| e.to_string())?;
            }
            WorkspaceState::OccupiedByOther { existing_account } => {
                return Err(format!("备份云盘已被其他用户初始化：{existing_account}"));
            }
            WorkspaceState::Corrupted(msg) => {
                return Err(format!("备份云盘工作区损坏：{msg}"));
            }
        }
        let pp = job.primary_provider.as_str();
        if job.op == "delete" {
            let target_id = match self
                .index
                .mirror_get(pp, &job.primary_file_id, &job.target_provider)
                .map_err(|e| e.to_string())?
            {
                Some(m) => m.target_file_id,
                None => tbackend
                    .find_by_rel(&job.rel_path)
                    .map_err(|e| e.to_string())?
                    .map(|m| m.file_id),
            };
            if let Some(id) = target_id {
                if let Some(meta) = tbackend.stat(&id).map_err(|e| e.to_string())? {
                    if !meta.deleted {
                        tbackend.delete(&id).map_err(|e| e.to_string())?;
                    }
                }
            }
            let _ = self.index.mirror_remove_tree(
                pp,
                &job.primary_file_id,
                &job.rel_path,
                &job.target_provider,
            );
            return Ok((None, String::new(), false));
        }

        let primary_meta = match pbackend
            .stat(&job.primary_file_id)
            .map_err(|e| e.to_string())?
        {
            Some(m) if !m.deleted => m,
            _ => {
                // 主云盘文件已被删除：当作删除处理，保证备份不残留。
                let target_id = self
                    .index
                    .mirror_get(pp, &job.primary_file_id, &job.target_provider)
                    .map_err(|e| e.to_string())?
                    .and_then(|m| m.target_file_id)
                    .or_else(|| {
                        tbackend
                            .find_by_rel(&job.rel_path)
                            .ok()
                            .flatten()
                            .map(|m| m.file_id)
                    });
                if let Some(id) = target_id {
                    if let Some(meta) = tbackend.stat(&id).map_err(|e| e.to_string())? {
                        if !meta.deleted {
                            tbackend.delete(&id).map_err(|e| e.to_string())?;
                        }
                    }
                }
                let _ = self.index.mirror_remove_tree(
                    pp,
                    &job.primary_file_id,
                    &job.rel_path,
                    &job.target_provider,
                );
                return Ok((None, String::new(), false));
            }
        };
        let rel = primary_meta.rel_path();
        let (parent, name) = split_rel(&rel);

        if job.target_provider == "official" && !primary_meta.is_dir() && !is_markdown_name(&name) {
            return Ok((None, String::new(), true));
        }

        if primary_meta.is_dir() {
            let existing = tbackend.find_by_rel(&rel).map_err(|e| e.to_string())?;
            let target_id = match existing {
                Some(m) if m.is_dir() => m.file_id,
                Some(_) => return Err(format!("备份目标存在同名文件，无法创建文件夹：{rel}")),
                None => match tbackend.mkdir(&parent, &name) {
                    Ok(m) => m.file_id,
                    Err(CloudError::AlreadyExists(_)) => tbackend
                        .find_by_rel(&rel)
                        .map_err(|e| e.to_string())?
                        .filter(|m| m.is_dir())
                        .map(|m| m.file_id)
                        .ok_or_else(|| format!("备份目标同名项不是文件夹：{rel}"))?,
                    Err(e) => return Err(e.to_string()),
                },
            };
            self.mirror_put(
                pp,
                job,
                &target_id,
                &rel,
                &primary_meta.hash,
                primary_meta.rev,
            );
            return Ok((Some(target_id), primary_meta.hash, false));
        }

        if job.op == "rename" {
            let old_rel = if job.prev_rel_path.is_empty() {
                rel.clone()
            } else {
                job.prev_rel_path.clone()
            };
            let mapping = self
                .index
                .mirror_get(pp, &job.primary_file_id, &job.target_provider)
                .map_err(|e| e.to_string())?;
            let target_id = match mapping.and_then(|m| m.target_file_id) {
                Some(id) => Some(id),
                None => tbackend
                    .find_by_rel(&old_rel)
                    .map_err(|e| e.to_string())?
                    .map(|m| m.file_id),
            };
            if let Some(id) = target_id {
                if let Some(meta) = tbackend.stat(&id).map_err(|e| e.to_string())? {
                    if !meta.deleted && meta.rel_path() != rel {
                        tbackend
                            .rename(&id, &parent, &name)
                            .map_err(|e| e.to_string())?;
                    }
                    self.mirror_put(pp, job, &id, &rel, &primary_meta.hash, primary_meta.rev);
                    let _ =
                        self.index
                            .mirror_rename_prefix(pp, &job.target_provider, &old_rel, &rel);
                    return Ok((Some(id), primary_meta.hash, false));
                }
            }
            // 备份端还没有对应文件：退化为正常新建/更新。
        }

        let data = pbackend
            .read(&job.primary_file_id)
            .map_err(|e| e.to_string())?;
        let data_hash = sha256_hex(&data);
        let mapping = self
            .index
            .mirror_get(pp, &job.primary_file_id, &job.target_provider)
            .map_err(|e| e.to_string())?;
        let mut known: Option<CloudFileMeta> = None;
        if let Some(tid) = mapping.as_ref().and_then(|m| m.target_file_id.clone()) {
            if let Some(m) = tbackend.stat(&tid).map_err(|e| e.to_string())? {
                if !m.deleted && !m.is_dir() {
                    known = Some(m);
                }
            }
        }
        if known.is_none() {
            if let Some(existing) = tbackend.find_by_rel(&rel).map_err(|e| e.to_string())? {
                if existing.is_dir() {
                    return Err(format!("备份目标存在同名文件夹，无法备份文件：{rel}"));
                }
                let same = if !existing.hash.is_empty() {
                    existing.hash == data_hash || existing.hash == primary_meta.hash
                } else {
                    tbackend
                        .read(&existing.file_id)
                        .map(|d| sha256_hex(&d) == data_hash)
                        .unwrap_or(false)
                };
                if same {
                    self.mirror_put(
                        pp,
                        job,
                        &existing.file_id,
                        &rel,
                        &data_hash,
                        primary_meta.rev,
                    );
                    return Ok((Some(existing.file_id), data_hash, false));
                }
                return Err(format!("备份目标已存在同名文件且内容不同，未覆盖：{rel}"));
            }
        }

        let meta = match known {
            Some(head) => {
                if head.hash == data_hash {
                    head
                } else {
                    let req =
                        UploadRequest::update(head.file_id.clone(), head.rev, data, "markd-backup");
                    tbackend.upload(req).map_err(|e| e.to_string())?.meta
                }
            }
            None => {
                let req =
                    UploadRequest::new_file(parent.clone(), name.clone(), data, "markd-backup");
                match tbackend.upload(req) {
                    Ok(out) => out.meta,
                    Err(CloudError::AlreadyExists(_)) => {
                        return Err(format!("备份目标已存在同名文件，未覆盖：{rel}"));
                    }
                    Err(e) => return Err(e.to_string()),
                }
            }
        };
        self.mirror_put(pp, job, &meta.file_id, &rel, &data_hash, meta.rev);
        Ok((Some(meta.file_id), data_hash, false))
    }

    fn mirror_put(
        &self,
        primary_provider: &str,
        job: &ReplicationJob,
        target_file_id: &str,
        rel: &str,
        hash: &str,
        rev: i64,
    ) {
        let _ = self.index.mirror_put(&MirrorEntry {
            primary_provider: primary_provider.to_string(),
            primary_file_id: job.primary_file_id.clone(),
            target_provider: job.target_provider.clone(),
            target_file_id: Some(target_file_id.to_string()),
            rel_path: rel.to_string(),
            hash: hash.to_string(),
            rev,
            updated_at_ms: now_ms(),
        });
    }

    fn auto_sync(&mut self) {
        let ids: Vec<String> = self.engines.keys().cloned().collect();
        for id in ids {
            let Some(engine) = self.engine(&id) else {
                continue;
            };
            let dirty = engine.status().map(|s| s.pending_uploads).unwrap_or(0);
            if dirty > 0 {
                self.sync_cycle(&id);
            } else {
                // 只拉变更（很轻，一个 changes 请求）
                match engine.sync_pull(0) {
                    Ok(r)
                        if r.changes_applied > 0
                            || !r.errors.is_empty()
                            || !r.conflicts.is_empty() =>
                    {
                        self.emit_synced(&id, r)
                    }
                    _ => {}
                }
            }
        }
    }

    fn emit_synced(&self, provider_id: &str, r: SyncReport) {
        self.emit(CloudEvent::Synced {
            provider_id: provider_id.to_string(),
            uploaded: r.uploaded,
            applied: r.changes_applied,
            conflicts: r.conflicts,
            errors: r.errors,
            files: r.files,
        });
    }

    fn emit_error(&self, provider_id: &str, op: &str, e: CloudError) {
        self.emit(CloudEvent::Error {
            provider_id: provider_id.to_string(),
            op: op.to_string(),
            message: e.to_string(),
        });
    }
}

fn device_id_from_index(index: &Index, provider_id: &str) -> String {
    let key = format!("device_id:{provider_id}");
    if let Ok(Some(v)) = index.meta_get(&key) {
        return v;
    }
    let id = uuid::Uuid::new_v4().to_string();
    let _ = index.meta_set(&key, &id);
    id
}
