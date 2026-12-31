//! 后台同步线程：界面通过 [`CloudHandle`] 发请求，通过事件通道收结果（egui 每帧 `try_recv` 轮询）。
//!
//! 线程模型：一个专门的同步线程（min 1）按顺序处理请求 + 每 25 秒做一轮自动拉取/上传；
//! 所有网络 IO 都在这个线程上完成，界面线程永不阻塞。

use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

use crate::backend::{CloudBackend, OfficialBackend};
use crate::client::{CloudClient, StaticToken};
use crate::error::{CloudError, Result};
use crate::index::Index;
use crate::model::{CloudFileMeta, DeviceInfo, ProviderConfig, SyncState, WorkspaceInfo};
use crate::paths::CloudPaths;
use crate::provider::build_provider;
use crate::sync::{ConflictCopy, OpenEvent, SyncConfig, SyncEngine, SyncReport};

/// 自动同步间隔。
pub const AUTO_SYNC_INTERVAL: Duration = Duration::from_secs(25);

/// 界面发给后台线程的请求。
#[derive(Debug)]
pub enum CloudRequest {
    /// 注册/更新一个自定义云盘配置（secret 为密码/密钥明文，仅保存在内存）。
    RegisterProvider { config: ProviderConfig, secret: String },
    /// 注册官方云盘（token 来自登录态）。
    RegisterOfficial { base_url: String, token: String, device_id: String, device_name: String },
    /// 初始化用户云目录（.markd/workspace.json）。
    InitWorkspace { provider_id: String, account_id: String, device_name: String },
    /// 打开文件（秒开）：完成后发 `CloudEvent::Opened`。
    Open { provider_id: String, file_id: String },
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
        let worker = CloudWorker::new(paths, index, tx_evt);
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
}

impl CloudWorker {
    pub fn new(paths: CloudPaths, index: Arc<Index>, events: Sender<CloudEvent>) -> Self {
        Self {
            paths,
            index,
            events,
            engines: HashMap::new(),
        }
    }

    pub fn run(mut self, rx: Receiver<CloudRequest>) {
        loop {
            match rx.recv_timeout(AUTO_SYNC_INTERVAL) {
                Ok(CloudRequest::Shutdown) => break,
                Ok(req) => self.handle(req),
                Err(RecvTimeoutError::Timeout) => self.auto_sync(),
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
            CloudRequest::Open { provider_id, file_id } => self.open(&provider_id, &file_id),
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
                    Ok(Some(meta)) => self.open(&provider_id, &meta.file_id),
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
                match engine.save_new_file(&parent, &name, &data) {
                    Ok(meta) => self.emit(CloudEvent::Meta { provider_id, meta }),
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

    fn open(&self, provider_id: &str, file_id: &str) {
        let Some(engine) = self.engine(provider_id) else { return };
        let ev_provider = provider_id.to_string();
        let ev_file = file_id.to_string();
        let ev_provider2 = provider_id.to_string();
        let ev_file2 = file_id.to_string();
        let res = engine.open(file_id, &mut |ev| match ev {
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
        });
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
