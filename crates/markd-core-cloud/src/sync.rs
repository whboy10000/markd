//! 同步引擎：本地优先的打开（秒开）、增量拉取（pull）、脏文件上传（push）、冲突处理。
//!
//! 打开策略（设计文档 6 节）：
//! - **方案 A 命中**：本地工作副本存在且索引记录的哈希/ mtime 一致 → 零网络直接返回路径；
//!   mtime 变了就重算一次 SHA-256（磁盘顺序读，通常 <5 ms）确认后再命中，内容不一致则转方案 B。
//! - **方案 B 未命中**：先回调 [`OpenEvent::Placeholder`] 让界面立刻占位 → 首段 256 KB 优先下载
//!   → 剩余分片 → SHA-256 校验 → 原子改名成工作副本 → [`OpenEvent::Ready`] 打开编辑器。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use crate::backend::{CloudBackend, UploadRequest};
use crate::error::{CloudError, Result};
use crate::index::{Index, IndexEntry};
use crate::metrics::OpenTrace;
use crate::model::{
    conflict_copy_name, is_markdown_name, normalize_rel, validate_name, CloudChange, CloudFileMeta,
    ConflictPolicy, FileKind, SyncState, MARKDOWN_ONLY_OPEN_NOTICE, OFFICIAL_MARKDOWN_UPLOAD_NOTICE,
    OFFICIAL_PROVIDER_ID,
};
use crate::paths::{now_ms, sha256_file, sha256_hex, CloudPaths};
use crate::transfer;

/// 同步引擎配置。
#[derive(Clone, Debug)]
pub struct SyncConfig {
    pub provider_id: String,
    pub device_id: String,
    pub device_name: String,
    pub conflict_policy: ConflictPolicy,
}

impl SyncConfig {
    pub fn new(provider_id: impl Into<String>, device_id: impl Into<String>, device_name: impl Into<String>) -> Self {
        Self {
            provider_id: provider_id.into(),
            device_id: device_id.into(),
            device_name: device_name.into(),
            conflict_policy: ConflictPolicy::ConflictCopy,
        }
    }
}

/// 打开进度事件。
#[derive(Clone, Debug)]
pub enum OpenEvent {
    /// 未命中本地缓存：先给界面一个占位（标题/大小已知，内容稍后到达）。
    Placeholder(CloudFileMeta),
    /// 下载进度（首段到达后第一发；之后每个分片一发）。
    Progress { downloaded: u64, total: Option<u64>, first_segment_done: bool },
    /// 工作副本已校验完毕，可以交给编辑器打开。
    Ready { path: PathBuf, from_cache: bool },
}

/// 打开结果。
#[derive(Clone, Debug)]
pub struct OpenOutcome {
    pub path: PathBuf,
    pub meta: CloudFileMeta,
    pub from_cache: bool,
    pub trace: OpenTrace,
}

/// 冲突副本记录。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictCopy {
    pub file_id: String,
    pub copy_file_id: String,
    pub copy_name: String,
}

/// 本次同步中一个文件的处理动作（用于「同步详情」逐文件展示）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncFileAction {
    /// 本机修改已上传到云端。
    Upload,
    /// 云端新增 / 修改已拉取到本机索引。
    Download,
    /// 全量核对时更新的条目。
    Update,
    /// 云端删除已同步到本机。
    Delete,
    /// 因并发修改生成了冲突副本。
    Conflict,
}

impl SyncFileAction {
    pub fn label(self) -> &'static str {
        match self {
            SyncFileAction::Upload => "上传",
            SyncFileAction::Download => "下载",
            SyncFileAction::Update => "更新",
            SyncFileAction::Delete => "删除",
            SyncFileAction::Conflict => "冲突副本",
        }
    }
}

/// 本次同步涉及的一个文件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncedFile {
    pub file_id: String,
    pub name: String,
    /// 相对云盘根的路径（`a/b.md`）。
    pub rel_path: String,
    pub action: SyncFileAction,
}

/// 一次同步的报告。
#[derive(Clone, Debug, Default)]
pub struct SyncReport {
    pub changes_applied: usize,
    pub uploaded: usize,
    pub uploaded_bytes: u64,
    pub conflicts: Vec<ConflictCopy>,
    pub errors: Vec<String>,
    /// 本次同步逐文件明细（文件名 + 动作）。
    pub files: Vec<SyncedFile>,
}

#[derive(Clone)]
pub struct SyncEngine {
    backend: Arc<dyn CloudBackend>,
    index: Arc<Index>,
    paths: CloudPaths,
    config: SyncConfig,
}

impl SyncEngine {
    pub fn new(backend: Arc<dyn CloudBackend>, index: Arc<Index>, paths: CloudPaths, config: SyncConfig) -> Self {
        Self {
            backend,
            index,
            paths,
            config,
        }
    }

    pub fn config(&self) -> &SyncConfig {
        &self.config
    }

    pub fn backend(&self) -> &Arc<dyn CloudBackend> {
        &self.backend
    }

    pub fn index(&self) -> &Arc<Index> {
        &self.index
    }

    pub fn paths(&self) -> &CloudPaths {
        &self.paths
    }

    fn pid(&self) -> &str {
        &self.config.provider_id
    }

    // ── 打开（秒开） ──────────────────────────────────────────────────

    /// 打开云端文件到本地工作副本；`on_event` 依次收到占位/进度/就绪事件。
    ///
    /// 只允许 Markdown 文件：非 Markdown 直接返回 [`MARKDOWN_ONLY_OPEN_NOTICE`]。
    /// 右键「下载到…」这类只取文件内容、不交给编辑器打开的场景走 [`Self::open_for_download`]。
    pub fn open(&self, file_id: &str, on_event: &mut dyn FnMut(OpenEvent)) -> Result<OpenOutcome> {
        self.open_with_policy(file_id, true, on_event)
    }

    /// 下载云端文件到本地工作副本（不限制格式，用于「下载到…」与任意格式的数据备份）。
    pub fn open_for_download(
        &self,
        file_id: &str,
        on_event: &mut dyn FnMut(OpenEvent),
    ) -> Result<OpenOutcome> {
        self.open_with_policy(file_id, false, on_event)
    }

    fn open_with_policy(
        &self,
        file_id: &str,
        require_markdown: bool,
        on_event: &mut dyn FnMut(OpenEvent),
    ) -> Result<OpenOutcome> {
        let t_start = Instant::now();
        let mut trace = OpenTrace::new(file_id, self.pid());
        trace.provider_id = self.pid().to_string();

        // 1) 本地索引
        let t_idx = Instant::now();
        let existing = self.index.get(self.pid(), file_id)?;
        let meta = match existing.as_ref() {
            Some(e) if !e.deleted && !e.name.is_empty() => e.to_meta(),
            _ => {
                let Some(m) = self.backend.stat(file_id)? else {
                    return Err(CloudError::NotFound(file_id.to_string()));
                };
                let mut e = IndexEntry::from_meta(self.pid(), &m);
                e.last_sync_ms = now_ms();
                self.index.put(&e)?;
                m
            }
        };
        if meta.deleted {
            return Err(CloudError::NotFound(file_id.to_string()));
        }
        if meta.is_dir() {
            return Err(CloudError::InvalidPath(format!("{} 是目录", meta.rel_path())));
        }
        if require_markdown && !meta.is_markdown() {
            return Err(CloudError::other(MARKDOWN_ONLY_OPEN_NOTICE));
        }
        trace.index_ms = t_idx.elapsed().as_secs_f64() * 1000.0;

        // 2) 方案 A：本地工作副本命中
        if let Some(entry) = existing.as_ref().filter(|e| !e.local_hash.is_empty()) {
            if let Some(path) = transfer::existing_work_file(&self.paths, self.pid(), file_id, &meta.name) {
                let mtime = transfer::file_mtime_ms(&path);
                let t_verify = Instant::now();
                let hit = if mtime != 0 && mtime == entry.local_mtime_ms {
                    true
                } else {
                    // mtime 变了（或未知）：重算一次哈希确认内容没被外部改动
                    match sha256_file(&path) {
                        Ok(h) => h == entry.local_hash,
                        Err(_) => false,
                    }
                };
                trace.verify_ms = t_verify.elapsed().as_secs_f64() * 1000.0;
                if hit {
                    // 文件大小与索引一致时直接命中；否则（被外部截断/追加）转下载
                    let size_ok = std::fs::metadata(&path).map(|m| m.len() == entry.size).unwrap_or(false);
                    if size_ok {
                        self.index.set_local_state(self.pid(), file_id, &entry.local_hash, mtime, entry.dirty)?;
                        trace.cache_hit = true;
                        trace.bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                        trace.total_ms = t_start.elapsed().as_secs_f64() * 1000.0;
                        trace.record(&self.paths.metrics_file());
                        on_event(OpenEvent::Ready {
                            path: path.clone(),
                            from_cache: true,
                        });
                        return Ok(OpenOutcome {
                            path,
                            meta,
                            from_cache: true,
                            trace,
                        });
                    }
                }
            }
        }

        // 3) 方案 B：未命中 → 占位 + 首段优先下载 + 校验 + 原子改名
        on_event(OpenEvent::Placeholder(meta.clone()));
        let t_fetch = Instant::now();
        let mut progress_first_byte_ms: Option<f64> = None;
        let res = transfer::download_to_work(
            &*self.backend,
            &self.paths,
            self.pid(),
            &meta,
            &mut |p| {
                if progress_first_byte_ms.is_none() {
                    progress_first_byte_ms = Some(t_fetch.elapsed().as_secs_f64() * 1000.0);
                }
                on_event(OpenEvent::Progress {
                    downloaded: p.downloaded,
                    total: p.total,
                    first_segment_done: p.first_segment_done,
                });
            },
        )?;
        trace.first_byte_ms = progress_first_byte_ms.unwrap_or(0.0);
        trace.fetch_ms = t_fetch.elapsed().as_secs_f64() * 1000.0;
        trace.first_segment_used = res.first_segment_used;
        trace.bytes = res.bytes;

        // 4) 更新本地索引（本地副本与云端一致）
        let mtime = transfer::file_mtime_ms(&res.path);
        let mut e = existing.unwrap_or_else(|| IndexEntry::from_meta(self.pid(), &meta));
        e.parent = meta.parent.clone();
        e.name = meta.name.clone();
        e.size = meta.size;
        e.hash = meta.hash.clone();
        e.rev = meta.rev;
        e.updated_at_ms = meta.updated_at_ms;
        e.deleted = false;
        e.is_dir = false;
        e.local_hash = meta.hash.clone();
        e.local_mtime_ms = mtime;
        e.dirty = false;
        e.last_sync_ms = now_ms();
        self.index.put(&e)?;

        trace.total_ms = t_start.elapsed().as_secs_f64() * 1000.0;
        trace.record(&self.paths.metrics_file());
        on_event(OpenEvent::Ready {
            path: res.path.clone(),
            from_cache: false,
        });
        Ok(OpenOutcome {
            path: res.path,
            meta,
            from_cache: false,
            trace,
        })
    }

    /// 简化入口：不带回调的 `open`。
    pub fn open_fast(&self, file_id: &str) -> Result<OpenOutcome> {
        self.open(file_id, &mut |_| {})
    }

    // ── 本地保存 → 标记脏 ─────────────────────────────────────────────

    /// 编辑器保存了某个云盘文件后调用：把该文件标记为待上传，返回其 `file_id`。
    pub fn notify_local_saved(&self, file_id: &str) -> Result<()> {
        let Some(e) = self.index.get(self.pid(), file_id)? else {
            return Ok(());
        };
        if e.deleted {
            return Ok(());
        }
        let mtime = transfer::existing_work_file(&self.paths, self.pid(), file_id, &e.name)
            .map(|p| transfer::file_mtime_ms(&p))
            .unwrap_or(0);
        self.index.mark_dirty(self.pid(), file_id, mtime)?;
        Ok(())
    }

    /// 用路径反查 `file_id`（编辑器只知道打开了哪个本地工作副本路径）。
    pub fn file_id_for_work_path(&self, path: &std::path::Path) -> Option<String> {
        let base = self.paths.files_dir().join(self.pid());
        let rel = path.strip_prefix(&base).ok()?;
        let mut it = rel.components();
        let first = it.next()?;
        Some(first.as_os_str().to_string_lossy().to_string())
    }

    // ── 增量拉取 ───────────────────────────────────────────────────────

    /// 拉取云端变更并合入本地索引。
    pub fn sync_pull(&self, wait_secs: u64) -> Result<SyncReport> {
        let pid = self.pid().to_string();
        let mut report = SyncReport::default();
        let cursor = self.index.cursor(&pid)?;
        let page = self.backend.changes(cursor, wait_secs)?;
        let mut max_seq = cursor;
        for ch in &page.changes {
            let before = self.index.get(&pid, &ch.file_id)?;
            let stale = before
                .as_ref()
                .is_some_and(|e| e.rev > ch.rev && ch.kind != crate::model::ChangeKind::Delete);
            let name = if !ch.name.is_empty() {
                ch.name.clone()
            } else {
                before.as_ref().map(|e| e.name.clone()).unwrap_or_default()
            };
            let parent = if !ch.parent.is_empty() {
                ch.parent.clone()
            } else {
                before.as_ref().map(|e| e.parent.clone()).unwrap_or_default()
            };
            let rel_path = crate::model::join_rel(&parent, &name);
            let is_delete = ch.kind == crate::model::ChangeKind::Delete;
            match self.apply_change(ch) {
                Ok(Some(conflict)) => {
                    report.files.push(SyncedFile {
                        file_id: ch.file_id.clone(),
                        name: name.clone(),
                        rel_path: rel_path.clone(),
                        action: SyncFileAction::Conflict,
                    });
                    report.files.push(SyncedFile {
                        file_id: conflict.copy_file_id.clone(),
                        name: conflict.copy_name.clone(),
                        rel_path: crate::model::join_rel(&parent, &conflict.copy_name),
                        action: SyncFileAction::Conflict,
                    });
                    report.conflicts.push(conflict);
                    report.changes_applied += 1;
                }
                Ok(None) => {
                    report.changes_applied += 1;
                    if !stale && !name.is_empty() {
                        report.files.push(SyncedFile {
                            file_id: ch.file_id.clone(),
                            name,
                            rel_path,
                            action: if is_delete {
                                SyncFileAction::Delete
                            } else {
                                SyncFileAction::Download
                            },
                        });
                    }
                }
                Err(e) => report.errors.push(format!("{}：{e}", ch.file_id)),
            }
            max_seq = max_seq.max(ch.seq);
        }
        let new_cursor = page.cursor.max(max_seq);
        if new_cursor != cursor {
            self.index.set_cursor(&pid, new_cursor)?;
        }
        Ok(report)
    }

    /// 把一条云端变更合入本地索引；若本地有未上传修改且与云端不同，按冲突策略处理。
    fn apply_change(&self, ch: &CloudChange) -> Result<Option<ConflictCopy>> {
        let pid = self.pid();
        let existing = self.index.get(pid, &ch.file_id)?;
        // 旧变更（例如 reconcile 之后重放）：忽略
        if let Some(e) = existing.as_ref() {
            if e.rev > ch.rev && ch.kind != crate::model::ChangeKind::Delete {
                return Ok(None);
            }
            if e.rev > ch.rev && e.deleted {
                return Ok(None);
            }
        }
        if ch.kind == crate::model::ChangeKind::Delete {
            let mut e = existing.unwrap_or_else(|| IndexEntry {
                provider_id: pid.to_string(),
                file_id: ch.file_id.clone(),
                ..Default::default()
            });
            if let Some(p) = transfer::existing_work_file(&self.paths, pid, &ch.file_id, &e.name) {
                let _ = self.move_work_to_local_trash(&p, &ch.file_id, &e.name);
            }
            let _ = transfer::remove_work_copy(&self.paths, pid, &ch.file_id);
            e.deleted = true;
            e.rev = ch.rev;
            e.updated_at_ms = ch.updated_at_ms;
            e.local_hash.clear();
            e.local_mtime_ms = 0;
            e.dirty = false;
            self.index.put(&e)?;
            return Ok(None);
        }
        let incoming = CloudFileMeta {
            file_id: ch.file_id.clone(),
            parent: ch.parent.clone(),
            name: ch.name.clone(),
            size: ch.size,
            hash: ch.hash.clone(),
            rev: ch.rev,
            updated_at_ms: ch.updated_at_ms,
            deleted: false,
            kind: if ch.is_dir { FileKind::Dir } else { FileKind::File },
        };
        self.apply_incoming_meta(incoming, existing)
    }

    fn apply_incoming_meta(&self, incoming: CloudFileMeta, existing: Option<IndexEntry>) -> Result<Option<ConflictCopy>> {
        let pid = self.pid();
        let file_id = incoming.file_id.clone();
        let Some(mut e) = existing else {
            let mut ne = IndexEntry::from_meta(pid, &incoming);
            ne.last_sync_ms = now_ms();
            self.index.put(&ne)?;
            return Ok(None);
        };
        if e.deleted || e.local_hash.is_empty() {
            // 本地没有工作副本：直接采用云端元数据
            let local_hash = e.local_hash.clone();
            let local_mtime = e.local_mtime_ms;
            let dirty = e.dirty;
            e = IndexEntry::from_meta(pid, &incoming);
            e.local_hash = local_hash;
            e.local_mtime_ms = local_mtime;
            e.dirty = dirty;
            e.last_sync_ms = now_ms();
            self.index.put(&e)?;
            return Ok(None);
        }
        // 本地有工作副本
        if e.dirty && e.local_hash != incoming.hash {
            // 冲突：本地有未上传修改，且云端已经前进
            let conflict = self.resolve_conflict(&e, &incoming)?;
            return Ok(Some(conflict));
        }
        // 未修改（或本地内容恰好等于云端新内容）
        if e.local_hash != incoming.hash {
            let _ = transfer::remove_work_copy(&self.paths, pid, &file_id);
            e.local_hash.clear();
            e.local_mtime_ms = 0;
        }
        let keep_local = e.local_hash.clone();
        let keep_mtime = e.local_mtime_ms;
        let mut ne = IndexEntry::from_meta(pid, &incoming);
        ne.local_hash = keep_local;
        ne.local_mtime_ms = keep_mtime;
        ne.dirty = false;
        ne.last_sync_ms = now_ms();
        // 若重命名了，同步改一下工作副本文件名（保持 local_hash 仍有效）
        if ne.local_hash == incoming.hash && e.name != incoming.name {
            if let Some(p) = transfer::existing_work_file(&self.paths, pid, &file_id, &e.name) {
                let target = self.paths.work_file(pid, &file_id, &incoming.name);
                if p != target {
                    let _ = std::fs::rename(&p, &target);
                    ne.local_mtime_ms = transfer::file_mtime_ms(&target);
                }
            }
        }
        self.index.put(&ne)?;
        Ok(None)
    }

    /// 冲突处理：把本地修改另存为新的云端冲突副本文件，然后采用云端版本作为该文件的新基线。
    fn resolve_conflict(&self, e: &IndexEntry, incoming: &CloudFileMeta) -> Result<ConflictCopy> {
        let pid = self.pid();
        let now = now_ms();
        let local_path = transfer::existing_work_file(&self.paths, pid, &e.file_id, &e.name);
        let local_data = match &local_path {
            Some(p) => std::fs::read(p).unwrap_or_default(),
            None => Vec::new(),
        };
        let copy_name = conflict_copy_name(&e.name, &self.config.device_name, now);
        let mut conflict = ConflictCopy {
            file_id: e.file_id.clone(),
            copy_file_id: String::new(),
            copy_name: copy_name.clone(),
        };
        if !local_data.is_empty() {
            let req = UploadRequest::new_file(e.parent.clone(), copy_name.clone(), local_data.clone(), self.config.device_id.clone());
            match self.backend.upload(req) {
                Ok(out) => {
                    let copy_meta = out.meta;
                    let hash = sha256_hex(&local_data);
                    let wpath = transfer::write_work_file(&self.paths, pid, &copy_meta.file_id, &copy_meta.name, &local_data)?;
                    let mut ce = IndexEntry::from_meta(pid, &copy_meta);
                    ce.local_hash = hash;
                    ce.local_mtime_ms = transfer::file_mtime_ms(&wpath);
                    ce.last_sync_ms = now;
                    self.index.put(&ce)?;
                    conflict.copy_file_id = copy_meta.file_id;
                }
                Err(err) => {
                    // 上传冲突副本失败：本地工作副本保持原样，等下一次重试
                    return Err(err);
                }
            }
        }
        // 采用云端版本作为原文件的新基线：删掉旧工作副本，下次打开重新下载
        let _ = transfer::remove_work_copy(&self.paths, pid, &e.file_id);
        let mut ne = IndexEntry::from_meta(pid, incoming);
        ne.last_sync_ms = now;
        self.index.put(&ne)?;
        Ok(conflict)
    }

    fn move_work_to_local_trash(&self, path: &std::path::Path, file_id: &str, name: &str) -> Result<()> {
        let trash = self.paths.trash_dir();
        std::fs::create_dir_all(&trash)?;
        let target = trash.join(format!("{}-{}-{}", now_ms(), file_id, crate::model::sanitize_component(name)));
        std::fs::rename(path, &target).or_else(|_| {
            std::fs::copy(path, &target)?;
            std::fs::remove_file(path)
        })?;
        Ok(())
    }

    /// 全量核对（处理轮询漏掉的变更 / 清理云端已删除的本地条目）。
    pub fn reconcile(&self) -> Result<SyncReport> {
        let pid = self.pid();
        let mut report = SyncReport::default();
        let remote = self.backend.list("", true)?;
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        for meta in remote {
            seen.insert(meta.file_id.clone());
            let existing = self.index.get(pid, &meta.file_id)?;
            let needs = match existing.as_ref() {
                None => true,
                Some(e) => e.rev != meta.rev || e.deleted || e.name != meta.name || e.parent != meta.parent || e.hash != meta.hash,
            };
            if !needs {
                continue;
            }
            let rel_path = meta.rel_path();
            let name = meta.name.clone();
            let file_id = meta.file_id.clone();
            match self.apply_incoming_meta(meta, existing) {
                Ok(Some(c)) => {
                    report.files.push(SyncedFile {
                        file_id: file_id.clone(),
                        name: name.clone(),
                        rel_path: rel_path.clone(),
                        action: SyncFileAction::Conflict,
                    });
                    report.files.push(SyncedFile {
                        file_id: c.copy_file_id.clone(),
                        name: c.copy_name.clone(),
                        rel_path: c.copy_name.clone(),
                        action: SyncFileAction::Conflict,
                    });
                    report.conflicts.push(c);
                    report.changes_applied += 1;
                }
                Ok(None) => {
                    report.changes_applied += 1;
                    report.files.push(SyncedFile {
                        file_id,
                        name,
                        rel_path,
                        action: SyncFileAction::Update,
                    });
                }
                Err(e) => report.errors.push(e.to_string()),
            }
        }
        for e in self.index.all(pid)? {
            if !e.deleted && !seen.contains(&e.file_id) {
                // 云端已不存在：只有「本地有未上传修改（dirty 且有工作副本）」才保留，其余标记删除
                if e.dirty && !e.local_hash.is_empty() {
                    continue;
                }
                if e.local_hash.is_empty() {
                    // 从未缓存过的条目：直接标墓碑，不必动磁盘
                    let mut ne = e.clone();
                    ne.deleted = true;
                    ne.local_mtime_ms = 0;
                    ne.last_sync_ms = now_ms();
                    self.index.put(&ne)?;
                    report.changes_applied += 1;
                    report.files.push(SyncedFile {
                        file_id: e.file_id.clone(),
                        name: e.name.clone(),
                        rel_path: e.rel_path(),
                        action: SyncFileAction::Delete,
                    });
                    continue;
                }
                let _ = transfer::remove_work_copy(&self.paths, pid, &e.file_id);
                let mut ne = e.clone();
                ne.deleted = true;
                ne.local_hash.clear();
                ne.local_mtime_ms = 0;
                ne.last_sync_ms = now_ms();
                self.index.put(&ne)?;
                report.changes_applied += 1;
                report.files.push(SyncedFile {
                    file_id: e.file_id.clone(),
                    name: e.name.clone(),
                    rel_path: e.rel_path(),
                    action: SyncFileAction::Delete,
                });
            }
        }
        Ok(report)
    }

    // ── 上传 ──────────────────────────────────────────────────────────

    /// 上传全部脏文件。
    pub fn sync_push(&self) -> Result<SyncReport> {
        let pid = self.pid();
        let mut report = SyncReport::default();
        for e in self.index.dirty_files(pid)? {
            if e.deleted || e.is_dir {
                continue;
            }
            match self.push_one(&e) {
                Ok(PushOutcome::Uploaded { bytes }) => {
                    report.uploaded += 1;
                    report.uploaded_bytes += bytes;
                    report.files.push(SyncedFile {
                        file_id: e.file_id.clone(),
                        name: e.name.clone(),
                        rel_path: e.rel_path(),
                        action: SyncFileAction::Upload,
                    });
                }
                Ok(PushOutcome::Unchanged) | Ok(PushOutcome::LocalMissing) => {}
                Ok(PushOutcome::Conflict(c)) => {
                    report.files.push(SyncedFile {
                        file_id: e.file_id.clone(),
                        name: e.name.clone(),
                        rel_path: e.rel_path(),
                        action: SyncFileAction::Conflict,
                    });
                    report.files.push(SyncedFile {
                        file_id: c.copy_file_id.clone(),
                        name: c.copy_name.clone(),
                        rel_path: crate::model::join_rel(&e.parent, &c.copy_name),
                        action: SyncFileAction::Conflict,
                    });
                    report.conflicts.push(c);
                }
                Err(err) => report.errors.push(format!("{}：{err}", e.rel_path())),
            }
        }
        Ok(report)
    }

    fn push_one(&self, e: &IndexEntry) -> Result<PushOutcome> {
        let pid = self.pid();
        let Some(path) = transfer::existing_work_file(&self.paths, pid, &e.file_id, &e.name) else {
            self.index.set_local_state(pid, &e.file_id, &e.local_hash, e.local_mtime_ms, false)?;
            return Ok(PushOutcome::LocalMissing);
        };
        let data = std::fs::read(&path)?;
        let hash = sha256_hex(&data);
        let mtime = transfer::file_mtime_ms(&path);
        if hash == e.hash {
            self.index.set_local_state(pid, &e.file_id, &hash, mtime, false)?;
            return Ok(PushOutcome::Unchanged);
        }
        let req = UploadRequest::update(e.file_id.clone(), e.rev, data.clone(), self.config.device_id.clone());
        match self.backend.upload(req) {
            Ok(out) => {
                let m = out.meta;
                let mut ne = e.clone();
                ne.parent = m.parent;
                ne.name = m.name;
                ne.size = m.size;
                ne.hash = m.hash.clone();
                ne.rev = m.rev;
                ne.updated_at_ms = m.updated_at_ms;
                ne.local_hash = hash;
                ne.local_mtime_ms = mtime;
                ne.dirty = false;
                ne.last_sync_ms = now_ms();
                self.index.put(&ne)?;
                Ok(PushOutcome::Uploaded { bytes: m.size })
            }
            Err(CloudError::Conflict { .. }) => {
                let head = self
                    .backend
                    .stat(&e.file_id)?
                    .ok_or_else(|| CloudError::NotFound(e.file_id.clone()))?;
                let c = self.resolve_conflict(e, &head)?;
                Ok(PushOutcome::Conflict(c))
            }
            Err(err) => Err(err),
        }
    }

    // ── 新建 / 重命名 / 删除 ──────────────────────────────────────────

    /// 新建一个云端文件并把内容写入本地工作副本（刚保存就能秒开）。
    pub fn save_new_file(&self, parent: &str, name: &str, data: &[u8]) -> Result<CloudFileMeta> {
        let pid = self.pid();
        let parent = normalize_rel(parent)?;
        validate_name(name)?;
        // 官方云盘只接收 Markdown 文件；自定义云盘（WebDAV / SFTP / S3 / 本地目录等）
        // 允许任意格式，数据备份（zip/png/json 等）照常上传。
        if pid == OFFICIAL_PROVIDER_ID && !is_markdown_name(name) {
            return Err(CloudError::other(OFFICIAL_MARKDOWN_UPLOAD_NOTICE));
        }
        let req = UploadRequest::new_file(parent, name, data.to_vec(), self.config.device_id.clone());
        let out = self.backend.upload(req)?;
        let meta = out.meta;
        let path = transfer::write_work_file(&self.paths, pid, &meta.file_id, &meta.name, data)?;
        let mut e = IndexEntry::from_meta(pid, &meta);
        e.local_hash = if meta.hash.is_empty() { sha256_hex(data) } else { meta.hash.clone() };
        e.local_mtime_ms = transfer::file_mtime_ms(&path);
        e.last_sync_ms = now_ms();
        self.index.put(&e)?;
        Ok(meta)
    }

    /// 上传文件到云端目录：**同名文件已存在时更新它（增量、rev+1），否则新建**。
    ///
    /// 用于「上传文件 / 上传文件夹 / 标签页小云上传」等显式上传入口——从云端打开、本地改完后
    /// 再上传同一文件时，不应该报「已存在同名项目」，而是把修改写回原文件。
    ///
    /// - `target_file_id`：文档来自云盘工作副本时传入，优先更新该 `file_id`（即使它的名字/目录
    ///   已变，也跟随它）；为空或该文件已删除时按 `parent + name` 查找同名存活文件。
    /// - 显式上传视为用户确认覆盖：更新时基线用云端当前 `rev`，不做冲突报错（并发冲突由自动
    ///   同步的 push 流程按冲突策略处理）。
    /// - 返回的 bool 表示本次是「更新已有文件」（true）还是「新建文件」（false）。
    pub fn save_or_update_file(
        &self,
        parent: &str,
        name: &str,
        data: &[u8],
        target_file_id: Option<&str>,
    ) -> Result<(CloudFileMeta, bool)> {
        let pid = self.pid();
        let parent = normalize_rel(parent)?;
        validate_name(name)?;
        // 官方云盘只接收 Markdown 文件；自定义云盘不限制格式（兼容数据备份）。
        if pid == OFFICIAL_PROVIDER_ID && !is_markdown_name(name) {
            return Err(CloudError::other(OFFICIAL_MARKDOWN_UPLOAD_NOTICE));
        }

        let mut existing: Option<CloudFileMeta> = None;
        if let Some(fid) = target_file_id.filter(|s| !s.is_empty()) {
            existing = self.backend.stat(fid)?.filter(|m| !m.deleted && !m.is_dir());
        }
        if existing.is_none() {
            let rel = crate::model::join_rel(&parent, name);
            existing = self.backend.find_by_rel(&rel)?.filter(|m| !m.deleted && !m.is_dir());
        }

        let (meta, updated) = match existing {
            Some(head) => {
                let req = UploadRequest::update(
                    head.file_id.clone(),
                    head.rev,
                    data.to_vec(),
                    self.config.device_id.clone(),
                );
                let out = self.backend.upload(req)?;
                (out.meta, true)
            }
            None => {
                let req =
                    UploadRequest::new_file(parent.clone(), name, data.to_vec(), self.config.device_id.clone());
                let out = self.backend.upload(req)?;
                (out.meta, false)
            }
        };

        // 本地工作副本同步成刚上传的内容，并更新索引（刚上传的内容即最新基线、不再标脏）
        let path = transfer::write_work_file(&self.paths, pid, &meta.file_id, &meta.name, data)?;
        let mut e = match self.index.get(pid, &meta.file_id)? {
            Some(old) if updated => old,
            _ => IndexEntry::from_meta(pid, &meta),
        };
        e.parent = meta.parent.clone();
        e.name = meta.name.clone();
        e.size = meta.size;
        e.hash = if meta.hash.is_empty() { sha256_hex(data) } else { meta.hash.clone() };
        e.rev = meta.rev;
        e.updated_at_ms = meta.updated_at_ms;
        e.deleted = false;
        e.is_dir = false;
        e.local_hash = sha256_hex(data);
        e.local_mtime_ms = transfer::file_mtime_ms(&path);
        e.dirty = false;
        e.last_sync_ms = now_ms();
        self.index.put(&e)?;
        Ok((meta, updated))
    }

    /// 在云端新建目录（同时写入索引）。
    pub fn create_folder(&self, parent: &str, name: &str) -> Result<CloudFileMeta> {
        let pid = self.pid();
        let meta = self.backend.mkdir(parent, name)?;
        let mut e = IndexEntry::from_meta(pid, &meta);
        e.last_sync_ms = now_ms();
        self.index.put(&e)?;
        Ok(meta)
    }

    /// 在云端重命名/移动（同时改本地工作副本文件名）。
    pub fn rename_entry(&self, file_id: &str, new_parent: &str, new_name: &str) -> Result<CloudFileMeta> {
        let pid = self.pid();
        let meta = self.backend.rename(file_id, new_parent, new_name)?;
        if let Some(mut e) = self.index.get(pid, file_id)? {
            let old_name = e.name.clone();
            e.parent = meta.parent.clone();
            e.name = meta.name.clone();
            e.rev = meta.rev;
            e.updated_at_ms = meta.updated_at_ms;
            if !e.local_hash.is_empty() && old_name != meta.name {
                if let Some(p) = transfer::existing_work_file(&self.paths, pid, file_id, &old_name) {
                    let target = self.paths.work_file(pid, file_id, &meta.name);
                    if p != target {
                        if std::fs::rename(&p, &target).is_ok() {
                            e.local_mtime_ms = transfer::file_mtime_ms(&target);
                        }
                    }
                }
            }
            e.last_sync_ms = now_ms();
            self.index.put(&e)?;
        }
        Ok(meta)
    }

    /// 复制云端条目到目标目录（保留目录结构；同名时自动生成「副本」名称，不覆盖已有内容）。
    pub fn copy_entry(&self, file_id: &str, dest_parent: &str) -> Result<CloudFileMeta> {
        let dest_parent = normalize_rel(dest_parent)?;
        let src = self
            .backend
            .stat(file_id)?
            .filter(|m| !m.deleted)
            .ok_or_else(|| CloudError::NotFound(file_id.to_string()))?;
        let src_rel = src.rel_path();
        if src.is_dir() {
            let dest_rel = crate::model::join_rel(&dest_parent, &src.name);
            // 同目录内复制会走「副本」命名，允许；只有目标落在源目录内部才拒绝。
            if dest_rel.starts_with(&format!("{src_rel}/")) {
                return Err(CloudError::InvalidPath("不能把文件夹复制到自身内部".into()));
            }
        }
        let name = self.unique_copy_name(&dest_parent, &src.name, src.is_dir())?;
        if !src.is_dir() {
            let data = self.backend.read(file_id)?;
            let (meta, _) = self.save_or_update_file(&dest_parent, &name, &data, None)?;
            return Ok(meta);
        }
        // 目录：递归复制所有子孙目录与文件
        let root = self.create_folder(&dest_parent, &name)?;
        let mut entries: Vec<CloudFileMeta> = self
            .backend
            .list(&src_rel, true)?
            .into_iter()
            .filter(|m| !m.deleted && m.file_id != file_id)
            .collect();
        entries.sort_by_key(|m| m.rel_path().matches('/').count());
        let prefix = format!("{src_rel}/");
        for e in entries {
            let Some(sub) = e.rel_path().strip_prefix(&prefix).map(|s| s.to_string()) else {
                continue;
            };
            if sub.is_empty() {
                continue;
            }
            let (parent, fname) = crate::model::split_rel(&sub);
            let dest_p = if parent.is_empty() {
                root.rel_path()
            } else {
                crate::model::join_rel(&root.rel_path(), &parent)
            };
            if e.is_dir() {
                let _ = self.create_folder(&dest_p, &fname)?;
            } else {
                let data = self.backend.read(&e.file_id)?;
                let _ = self.save_or_update_file(&dest_p, &fname, &data, None)?;
            }
        }
        Ok(root)
    }

    /// 目标目录下为复制生成不冲突的名称：`a.md` → `a 副本.md` → `a 副本 2.md`。
    fn unique_copy_name(&self, dest_parent: &str, name: &str, is_dir: bool) -> Result<String> {
        if self.backend.find_by_rel(&crate::model::join_rel(dest_parent, name))?.is_none() {
            return Ok(name.to_string());
        }
        let (stem, ext) = if is_dir {
            (name.to_string(), String::new())
        } else {
            match name.rfind('.') {
                Some(i) if i > 0 => (name[..i].to_string(), name[i..].to_string()),
                _ => (name.to_string(), String::new()),
            }
        };
        for n in 1..=9999 {
            let candidate = if n == 1 {
                format!("{stem} 副本{ext}")
            } else {
                format!("{stem} 副本 {n}{ext}")
            };
            if self.backend.find_by_rel(&crate::model::join_rel(dest_parent, &candidate))?.is_none() {
                return Ok(candidate);
            }
        }
        Err(CloudError::AlreadyExists(format!("无法为 {name} 生成副本名称")))
    }

    /// 删除云端条目（本地工作副本移入本地回收站）。
    pub fn delete_entry(&self, file_id: &str) -> Result<()> {
        let pid = self.pid();
        self.backend.delete(file_id)?;
        // 目录：连同索引里的子孙一起标记删除
        let all = self.index.all(pid)?;
        let target = all.iter().find(|e| e.file_id == file_id && !e.deleted).cloned();
        let mut to_delete = vec![file_id.to_string()];
        if let Some(t) = &target {
            if t.is_dir {
                let prefix = format!("{}/", t.rel_path());
                for e in &all {
                    if !e.deleted && e.rel_path().starts_with(&prefix) {
                        to_delete.push(e.file_id.clone());
                    }
                }
            }
        }
        for id in to_delete {
            if let Some(mut e) = self.index.get(pid, &id)? {
                if let Some(p) = transfer::existing_work_file(&self.paths, pid, &id, &e.name) {
                    let _ = self.move_work_to_local_trash(&p, &id, &e.name);
                }
                e.deleted = true;
                e.local_hash.clear();
                e.local_mtime_ms = 0;
                e.dirty = false;
                e.last_sync_ms = now_ms();
                self.index.put(&e)?;
            }
        }
        Ok(())
    }

    // ── 状态 ──────────────────────────────────────────────────────────

    pub fn status(&self) -> Result<SyncState> {
        let pid = self.pid();
        let all = self.index.all(pid)?;
        let mut st = SyncState::default();
        for e in &all {
            if e.deleted || e.is_dir {
                continue;
            }
            if e.dirty {
                st.pending_uploads += 1;
            } else if e.local_hash != e.hash {
                st.pending_downloads += 1;
            }
        }
        Ok(st)
    }

    /// 云端文件列表（给界面文件树用，直接透传后端）。
    pub fn list_remote(&self, prefix: &str, recursive: bool) -> Result<Vec<CloudFileMeta>> {
        self.backend.list(prefix, recursive)
    }

    /// 本地已有工作副本的条目（离线可用）。
    pub fn list_local(&self) -> Result<Vec<IndexEntry>> {
        Ok(self
            .index
            .all(self.pid())?
            .into_iter()
            .filter(|e| !e.deleted)
            .collect())
    }
}

enum PushOutcome {
    Uploaded { bytes: u64 },
    Unchanged,
    LocalMissing,
    Conflict(ConflictCopy),
}
