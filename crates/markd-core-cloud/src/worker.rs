//! 后台同步线程：界面通过 [`CloudHandle`] 发请求，通过事件通道收结果（egui 每帧 `try_recv` 轮询）。
//!
//! 线程模型：一个专门的同步线程（min 1）按顺序处理请求 + 每 25 秒做一轮自动拉取/上传；
//! 所有网络 IO 都在这个线程上完成，界面线程永不阻塞。

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::backend::{CloudBackend, OfficialBackend};
use crate::client::{CloudClient, StaticToken};
use crate::error::{CloudError, Result};
use crate::folder_sync::{self, FolderLink, FolderSyncOptions, FolderSyncReport};
use crate::index::Index;
use crate::model::{CloudFileMeta, ConflictPolicy, DeviceInfo, ProviderConfig, SyncState, WorkspaceInfo};
use crate::paths::{now_ms, CloudPaths};
use crate::provider::build_provider;
use crate::sync::{ConflictCopy, OpenEvent, SyncConfig, SyncEngine, SyncReport};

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
    RegisterProvider { config: ProviderConfig, secret: String },
    /// 注册官方云盘（token 来自登录态）。
    RegisterOfficial { base_url: String, token: String, device_id: String, device_name: String },
    /// 初始化用户云目录（.markd/workspace.json）。
    InitWorkspace { provider_id: String, account_id: String, device_name: String },
    /// 打开文件（秒开）：完成后发 `CloudEvent::Opened`；只允许 Markdown 文件。
    Open { provider_id: String, file_id: String },
    /// 下载文件到本地工作副本（不限格式，不交给编辑器打开；用于「下载到…」）。
    Download { provider_id: String, file_id: String },
    /// 按逻辑路径打开（先查云端/索引找到 file_id 再秒开）。
    OpenByPath { provider_id: String, rel: String },
    /// 编辑器保存了云端文件：标记脏并立即尝试上传。
    NotifySaved { provider_id: String, file_id: String },
    /// 立即拉取 + 上传。
    SyncNow { provider_id: String },
    /// 只拉取。
    Pull { provider_id: String },
    /// 列云端文件。
    ListRemote { provider_id: String, prefix: String, recursive: bool },
    /// 列本地缓存条目（离线文件树）。
    ListLocal { provider_id: String },
    /// 新建目录。
    Mkdir { provider_id: String, parent: String, name: String },
    /// 新建一个空的云端 Markdown 文件（同名已存在时报错，不覆盖原内容）。
    CreateFile { provider_id: String, parent: String, name: String },
    /// 复制云端条目到目标目录（目录递归复制，重名自动生成副本）。
    CopyEntry { provider_id: String, file_id: String, dest_parent: String },
    /// 列出当前云盘所有目录（移动到 / 复制到 / 添加到同步文件夹时选择目标）。
    ListFolders { provider_id: String },
    /// 批量下载云端条目到本地目录（目录递归，保留相对结构）。
    DownloadFolder { provider_id: String, file_id: String, dst_dir: std::path::PathBuf },
    /// 重命名/移动。
    Rename { provider_id: String, file_id: String, parent: String, name: String },
    /// 删除。
    Delete { provider_id: String, file_id: String },
    /// 新建云端文件（上传内容）。
    SaveNew { provider_id: String, parent: String, name: String, data: Vec<u8> },
    /// 查询同步状态。
    Status { provider_id: String },
    /// 读取某历史版本内容。
    ReadVersion { provider_id: String, file_id: String, rev: i64 },
    /// 列出某文件的历史版本（按 rev 倒序）。
    ListVersions { provider_id: String, file_id: String },
    /// 列出全部「同步文件夹」链接及其状态。
    FolderList,
    /// 新增一条「同步文件夹」关联并立即尝试同步。
    FolderAdd { provider_id: String, cloud_root: String, local_root: String },
    /// 解除关联（不删除本地与云端文件）。
    FolderRemove { link_id: String },
    /// 暂停 / 恢复某条关联。
    FolderSetEnabled { link_id: String, enabled: bool },
    /// 立即同步某条关联。
    FolderSyncNow { link_id: String },
    /// 后台线程内部回调：一轮文件夹同步结束。
    FolderSyncFinished { link_id: String, result: std::result::Result<FolderSyncReport, String> },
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
    /// 界面同步过来的同步偏好（文档自动同步 / 文件夹自动同步 / 冲突策略）。
    SetSyncPrefs { sync_enabled: bool, auto_sync: bool, conflict_policy: ConflictPolicy },
    /// 停止线程。
    Shutdown,
}

/// 后台线程发给界面的事件。
#[derive(Clone, Debug)]
pub enum CloudEvent {
    Opened { provider_id: String, file_id: String, path: std::path::PathBuf, from_cache: bool },
    Placeholder { provider_id: String, file_id: String, meta: CloudFileMeta },
    Progress { provider_id: String, file_id: String, downloaded: u64, total: Option<u64> },
    Synced { provider_id: String, uploaded: usize, applied: usize, conflicts: Vec<ConflictCopy>, errors: Vec<String> },
    Listed { provider_id: String, files: Vec<CloudFileMeta> },
    LocalListed { provider_id: String, entries: Vec<(String, String, i64, String)> },
    Status { provider_id: String, state: SyncState },
    WorkspaceReady { provider_id: String, info: WorkspaceInfo },
    Meta { provider_id: String, meta: CloudFileMeta },
    Version { provider_id: String, file_id: String, rev: i64, data: Vec<u8> },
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
    Folders { provider_id: String, folders: Vec<String> },
    /// 批量下载结果。
    BatchDownloaded {
        provider_id: String,
        name: String,
        dst: std::path::PathBuf,
        files: usize,
        error: Option<String>,
    },
    Error { provider_id: String, op: String, message: String },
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
    pub fn wait_for(&self, timeout: Duration, mut pred: impl FnMut(&CloudEvent) -> bool) -> Option<CloudEvent> {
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
    tx_self: Option<Sender<CloudRequest>>,
}

impl CloudWorker {
    pub fn new(paths: CloudPaths, index: Arc<Index>, events: Sender<CloudEvent>) -> Self {
        let folder_links = folder_sync::load_links(&paths);
        let folder_meta = Self::load_folder_meta(&paths);
        Self {
            paths,
            index,
            events,
            engines: HashMap::new(),
            folder_links,
            folder_meta,
            folder_busy: Arc::new(Mutex::new(HashSet::new())),
            folder_prefs: WorkerPrefs::default(),
            tx_self: None,
        }
    }

    /// 注入请求发送端：文件夹同步在独立线程里跑，结束后通过它把结果投回本线程。
    pub fn with_requests(mut self, tx: Sender<CloudRequest>) -> Self {
        self.tx_self = Some(tx);
        self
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
        }
    }

    fn emit(&self, ev: CloudEvent) {
        let _ = self.events.send(ev);
    }

    fn engine(&self, provider_id: &str) -> Option<SyncEngine> {
        self.engines.get(provider_id).cloned()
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
                let Some(engine) = self.engine(&provider_id) else { return };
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
            CloudRequest::Open { provider_id, file_id } => self.open(&provider_id, &file_id, true),
            CloudRequest::Download { provider_id, file_id } => self.open(&provider_id, &file_id, false),
            CloudRequest::OpenByPath { provider_id, rel } => {
                let Some(engine) = self.engine(&provider_id) else { return };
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
            CloudRequest::NotifySaved { provider_id, file_id } => {
                let Some(engine) = self.engine(&provider_id) else { return };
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
                let Some(engine) = self.engine(&provider_id) else { return };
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
                let Some(engine) = self.engine(&provider_id) else { return };
                match engine.list_remote(&prefix, recursive) {
                    Ok(files) => self.emit(CloudEvent::Listed { provider_id, files }),
                    Err(e) => self.emit_error(&provider_id, "list", e),
                }
            }
            CloudRequest::ListLocal { provider_id } => {
                let Some(engine) = self.engine(&provider_id) else { return };
                match engine.list_local() {
                    Ok(entries) => {
                        let list = entries
                            .into_iter()
                            .map(|e| { let rel = e.rel_path(); (e.file_id, rel, e.rev, e.hash) })
                            .collect();
                        self.emit(CloudEvent::LocalListed {
                            provider_id,
                            entries: list,
                        });
                    }
                    Err(e) => self.emit_error(&provider_id, "list_local", e),
                }
            }
            CloudRequest::Mkdir { provider_id, parent, name } => {
                let Some(engine) = self.engine(&provider_id) else { return };
                match engine.create_folder(&parent, &name) {
                    Ok(meta) => self.emit(CloudEvent::Meta { provider_id, meta }),
                    Err(e) => self.emit_error(&provider_id, "mkdir", e),
                }
            }
            CloudRequest::CreateFile { provider_id, parent, name } => {
                let Some(engine) = self.engine(&provider_id) else { return };
                let rel = crate::model::join_rel(&parent, &name);
                match engine.backend().find_by_rel(&rel) {
                    Ok(Some(m)) if !m.deleted => {
                        self.emit_error(&provider_id, "create_file", CloudError::AlreadyExists(format!("已存在同名文件或文件夹：{name}")));
                    }
                    Ok(_) => match engine.save_or_update_file(&parent, &name, b"", None) {
                        Ok((meta, _)) => self.emit(CloudEvent::Meta { provider_id, meta }),
                        Err(e) => self.emit_error(&provider_id, "create_file", e),
                    },
                    Err(e) => self.emit_error(&provider_id, "create_file", e),
                }
            }
            CloudRequest::CopyEntry { provider_id, file_id, dest_parent } => {
                let Some(engine) = self.engine(&provider_id) else { return };
                match engine.copy_entry(&file_id, &dest_parent) {
                    Ok(meta) => self.emit(CloudEvent::Meta { provider_id, meta }),
                    Err(e) => self.emit_error(&provider_id, "copy", e),
                }
            }
            CloudRequest::ListFolders { provider_id } => {
                let Some(engine) = self.engine(&provider_id) else { return };
                match engine.list_remote("", true) {
                    Ok(list) => {
                        let mut folders: Vec<String> = list
                            .into_iter()
                            .filter(|m| m.is_dir() && !m.deleted)
                            .map(|m| m.rel_path())
                            .collect();
                        folders.sort();
                        folders.dedup();
                        self.emit(CloudEvent::Folders { provider_id, folders });
                    }
                    Err(e) => self.emit_error(&provider_id, "list_folders", e),
                }
            }
            CloudRequest::DownloadFolder { provider_id, file_id, dst_dir } => {
                let Some(engine) = self.engine(&provider_id) else { return };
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
                        let Some(sub) = e.rel_path().strip_prefix(&prefix).map(|s| s.to_string()) else {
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
                let Some(engine) = self.engine(&provider_id) else { return };
                match engine.rename_entry(&file_id, &parent, &name) {
                    Ok(meta) => self.emit(CloudEvent::Meta { provider_id, meta }),
                    Err(e) => self.emit_error(&provider_id, "rename", e),
                }
            }
            CloudRequest::Delete { provider_id, file_id } => {
                let Some(engine) = self.engine(&provider_id) else { return };
                match engine.delete_entry(&file_id) {
                    Ok(()) => self.emit(CloudEvent::Synced {
                        provider_id,
                        uploaded: 0,
                        applied: 1,
                        conflicts: Vec::new(),
                        errors: Vec::new(),
                    }),
                    Err(e) => self.emit_error(&provider_id, "delete", e),
                }
            }
            CloudRequest::SaveNew {
                provider_id,
                parent,
                name,
                data,
            } => {
                let Some(engine) = self.engine(&provider_id) else { return };
                // 上传入口统一走「同名即更新」：重复上传同名文件应覆盖为新内容而不是报已存在
                match engine.save_or_update_file(&parent, &name, &data, None) {
                    Ok((meta, _updated)) => self.emit(CloudEvent::Meta { provider_id, meta }),
                    Err(e) => self.emit_error(&provider_id, "save_new", e),
                }
            }
            CloudRequest::Status { provider_id } => {
                let Some(engine) = self.engine(&provider_id) else { return };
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
                let Some(engine) = self.engine(&provider_id) else { return };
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
            CloudRequest::ListVersions { provider_id, file_id } => {
                let Some(engine) = self.engine(&provider_id) else { return };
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
                Some(engine) => match engine.save_or_update_file(&parent, &name, &data, file_id.as_deref()) {
                    Ok((meta, _updated)) => self.emit(CloudEvent::DocUploaded {
                        provider_id,
                        tag,
                        name: meta.name,
                        error: None,
                        file_id: Some(meta.file_id),
                        local_path,
                    }),
                    Err(e) => self.emit(CloudEvent::DocUploaded {
                        provider_id,
                        tag,
                        name,
                        error: Some(e.to_string()),
                        file_id: None,
                        local_path,
                    }),
                },
                None => self.emit(CloudEvent::DocUploaded {
                    provider_id,
                    tag,
                    name,
                    error: Some("云盘尚未就绪，请稍后重试".into()),
                    file_id: None,
                    local_path,
                }),
            },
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
                        summary: format!("{}（{} 项失败：{}）", r.summary(), r.errors.len(), r.errors.first().cloned().unwrap_or_default()),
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
            let Ok(mut busy) = self.folder_busy.lock() else { return };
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
                let res = folder_sync::run_folder_sync(backend.as_ref(), &paths, &link, &opts, &mut |_| {})
                    .map_err(|e| e.to_string());
                match tx {
                    Some(tx) => {
                        let _ = tx.send(CloudRequest::FolderSyncFinished { link_id: id, result: res });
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
        Ok(SyncEngine::new(backend, self.index.clone(), self.paths.clone(), cfg))
    }

    fn open(&self, provider_id: &str, file_id: &str, require_markdown: bool) {
        let Some(engine) = self.engine(provider_id) else { return };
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
                downloaded,
                total,
                ..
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
        let Some(engine) = self.engine(provider_id) else { return };
        let mut total = SyncReport::default();
        match engine.sync_pull(0) {
            Ok(r) => {
                total.changes_applied += r.changes_applied;
                total.conflicts.extend(r.conflicts);
                total.errors.extend(r.errors);
            }
            Err(e) => total.errors.push(e.to_string()),
        }
        match engine.sync_push() {
            Ok(r) => {
                total.uploaded += r.uploaded;
                total.uploaded_bytes += r.uploaded_bytes;
                total.conflicts.extend(r.conflicts);
                total.errors.extend(r.errors);
            }
            Err(e) => total.errors.push(e.to_string()),
        }
        self.emit_synced(provider_id, total);
    }

    fn push_and_report(&self, provider_id: &str, engine: &SyncEngine) {
        match engine.sync_push() {
            Ok(r) => self.emit_synced(provider_id, r),
            Err(e) => self.emit_error(provider_id, "push", e),
        }
    }

    fn auto_sync(&mut self) {
        let ids: Vec<String> = self.engines.keys().cloned().collect();
        for id in ids {
            let Some(engine) = self.engine(&id) else { continue };
            let dirty = engine.status().map(|s| s.pending_uploads).unwrap_or(0);
            if dirty > 0 {
                self.sync_cycle(&id);
            } else {
                // 只拉变更（很轻，一个 changes 请求）
                match engine.sync_pull(0) {
                    Ok(r) if r.changes_applied > 0 || !r.errors.is_empty() || !r.conflicts.is_empty() => {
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
