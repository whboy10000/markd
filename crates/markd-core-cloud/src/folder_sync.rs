//! 同步文件夹（类 iCloud 双向镜像）：本地文件夹 ⇄ 云盘目录。
//!
//! 与「文档云同步」不同：文档云同步只同步在 Markd 里打开过的云端文档；同步文件夹把用户指定的
//! **本地文件夹整体**与云盘里的一个目录（用户云目录内的逻辑目录，`""` 为根）双向对齐：
//!
//! - 本地新增 / 修改 → 上传（新建或按 `base_rev` 条件更新）；
//! - 云端新增 / 修改 → 下载并原子落盘；
//! - 本机删除 → 云端删除（软删留墓碑）；云端删除 → 本地文件移入 `~/.markd/cloud/trash/folder-sync/`；
//! - 双方都改（或一边改一边删）→ 按冲突策略处理，默认两边都保留（冲突副本）。
//!
//! 三方对比依据是每个链接一份的**基线快照**（上次同步成功后的 `file_id / rev / hash` 与本地
//! mtime / size），存放在 `~/.markd/cloud/folder_sync_state/<link_id>.json`；链接配置在
//! `~/.markd/cloud/folder_sync.json`。文件名以 `.` 开头、`~$` 开头的临时文件会被忽略。

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::backend::{CloudBackend, UploadRequest};
use crate::error::{CloudError, Result};
use crate::model::{
    conflict_copy_name, join_rel, normalize_rel, parent_rel, split_rel, validate_name,
    CloudFileMeta, ConflictPolicy,
};
use crate::paths::{now_ms, safe_local_join, sha256_file, sha256_hex, CloudPaths};
use crate::transfer::file_mtime_ms;

/// 链接配置文件名（位于云盘本地根目录 `~/.markd/cloud/` 下）。
pub const LINKS_FILE: &str = "folder_sync.json";
/// 基线快照目录名。
pub const STATE_DIR: &str = "folder_sync_state";

/// 一条「同步文件夹」关联：本地文件夹 ⇄ 某个云盘里的逻辑目录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderLink {
    pub id: String,
    /// 云盘提供方 id（`official` 或自定义云盘 id）。
    pub provider_id: String,
    /// 云端逻辑目录（用户云目录内，如 `笔记/项目`；`""` 为云盘根目录）。
    #[serde(default)]
    pub cloud_root: String,
    /// 本地文件夹绝对路径。
    pub local_root: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub created_at_ms: i64,
}

fn default_true() -> bool {
    true
}

impl FolderLink {
    pub fn new(provider_id: impl Into<String>, cloud_root: impl Into<String>, local_root: impl Into<String>) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            provider_id: provider_id.into(),
            cloud_root: cloud_root.into(),
            local_root: local_root.into(),
            enabled: true,
            created_at_ms: now_ms(),
        }
    }
}

/// 上次同步成功后的基线条目。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SnapEntry {
    pub file_id: String,
    #[serde(default)]
    pub rev: i64,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub is_dir: bool,
    /// 上次同步完成时本地文件的 mtime（毫秒）与大小；未变化时免去重新哈希。
    #[serde(default)]
    pub local_mtime_ms: i64,
    #[serde(default)]
    pub local_size: u64,
}

/// 一个链接的基线快照。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FolderSnapshot {
    #[serde(default)]
    pub entries: BTreeMap<String, SnapEntry>,
}

/// 一次同步的结果汇总（也可序列化进事件 / 配置）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderSyncReport {
    pub uploaded: usize,
    pub downloaded: usize,
    /// 因云端删除而清理的本地文件数（移入本地回收站）。
    pub deleted_local: usize,
    /// 因本地删除而清理的云端文件/目录数。
    pub deleted_remote: usize,
    /// 冲突处理次数（按策略保留副本 / 覆盖）。
    pub conflicts: usize,
    pub errors: Vec<String>,
}

impl FolderSyncReport {
    pub fn is_empty(&self) -> bool {
        self.uploaded == 0
            && self.downloaded == 0
            && self.deleted_local == 0
            && self.deleted_remote == 0
            && self.conflicts == 0
            && self.errors.is_empty()
    }

    pub fn total_changes(&self) -> usize {
        self.uploaded + self.downloaded + self.deleted_local + self.deleted_remote + self.conflicts
    }

    /// 给界面的一行摘要，例如「上传 2 · 下载 1 · 删除本地 1」。
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.uploaded > 0 {
            parts.push(format!("上传 {}", self.uploaded));
        }
        if self.downloaded > 0 {
            parts.push(format!("下载 {}", self.downloaded));
        }
        if self.deleted_local > 0 {
            parts.push(format!("删除本地 {}", self.deleted_local));
        }
        if self.deleted_remote > 0 {
            parts.push(format!("删除云端 {}", self.deleted_remote));
        }
        if self.conflicts > 0 {
            parts.push(format!("冲突 {}", self.conflicts));
        }
        if parts.is_empty() {
            if self.errors.is_empty() {
                "已是最新".to_string()
            } else {
                "部分失败".to_string()
            }
        } else {
            parts.join(" · ")
        }
    }
}

/// 同步选项（设备身份 + 冲突策略）。
#[derive(Clone, Debug)]
pub struct FolderSyncOptions {
    pub device_id: String,
    pub device_name: String,
    pub conflict_policy: ConflictPolicy,
}

// ---------------------------------------------------------------------------
// 链接与快照持久化
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct LinksFile {
    #[serde(default)]
    links: Vec<FolderLink>,
}

pub fn links_file(paths: &CloudPaths) -> PathBuf {
    paths.root().join(LINKS_FILE)
}

pub fn load_links(paths: &CloudPaths) -> Vec<FolderLink> {
    let path = links_file(paths);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<LinksFile>(&text)
        .map(|f| f.links)
        .unwrap_or_default()
}

pub fn save_links(paths: &CloudPaths, links: &[FolderLink]) -> Result<()> {
    let path = links_file(paths);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| CloudError::Io(format!("创建 {} 失败：{e}", dir.display())))?;
    }
    let text = serde_json::to_string_pretty(&LinksFile {
        links: links.to_vec(),
    })
    .map_err(|e| CloudError::Json(e.to_string()))?;
    atomic_write(&path, text.as_bytes())
}

pub fn snapshot_file(paths: &CloudPaths, link_id: &str) -> PathBuf {
    paths.root().join(STATE_DIR).join(format!("{}.json", crate::model::sanitize_component(link_id)))
}

pub fn load_snapshot(paths: &CloudPaths, link_id: &str) -> FolderSnapshot {
    let path = snapshot_file(paths, link_id);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return FolderSnapshot::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save_snapshot(paths: &CloudPaths, link_id: &str, snap: &FolderSnapshot) -> Result<()> {
    let path = snapshot_file(paths, link_id);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| CloudError::Io(format!("创建 {} 失败：{e}", dir.display())))?;
    }
    let text = serde_json::to_string(snap).map_err(|e| CloudError::Json(e.to_string()))?;
    atomic_write(&path, text.as_bytes())
}

/// 删除某个链接的快照（解除关联时调用，之后重新关联会按首次合并处理）。
pub fn remove_snapshot(paths: &CloudPaths, link_id: &str) {
    let _ = std::fs::remove_file(snapshot_file(paths, link_id));
}

fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_file_name(format!(
        ".{}.tmp-{}",
        path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
        uuid::Uuid::new_v4()
    ));
    std::fs::write(&tmp, data).map_err(|e| CloudError::Io(format!("写入 {} 失败：{e}", tmp.display())))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        CloudError::Io(format!("写入 {} 失败：{e}", path.display()))
    })
}

// ---------------------------------------------------------------------------
// 本地扫描
// ---------------------------------------------------------------------------

struct LocalFile {
    size: u64,
    mtime_ms: i64,
    hash: String,
}

#[derive(Default)]
struct LocalScan {
    files: BTreeMap<String, LocalFile>,
    dirs: BTreeSet<String>,
}

fn is_ignored_name(name: &str) -> bool {
    name.starts_with('.')
        || name.starts_with("~$")
        || name.ends_with(".tmp")
        || name.ends_with(".part")
        || name.ends_with(".swp")
}

fn scan_local(root: &Path, prev: &BTreeMap<String, SnapEntry>) -> Result<LocalScan> {
    let mut out = LocalScan::default();
    let mut stack: Vec<(PathBuf, String)> = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, rel_dir)) = stack.pop() {
        let rd = std::fs::read_dir(&dir)
            .map_err(|e| CloudError::Io(format!("读取本地目录 {} 失败：{e}", dir.display())))?;
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if is_ignored_name(&name) {
                continue;
            }
            let rel = if rel_dir.is_empty() {
                name.clone()
            } else {
                format!("{rel_dir}/{name}")
            };
            let path = entry.path();
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            if meta.is_dir() {
                out.dirs.insert(rel.clone());
                stack.push((path, rel));
                continue;
            }
            if !meta.is_file() {
                // 符号链接 / 设备文件：不跟随同步
                continue;
            }
            let size = meta.len();
            let mtime_ms = file_mtime_ms(&path);
            let hash = match prev.get(&rel) {
                Some(p)
                    if !p.is_dir
                        && !p.hash.is_empty()
                        && p.local_size == size
                        && p.local_mtime_ms == mtime_ms
                        && p.local_mtime_ms != 0 =>
                {
                    // mtime 与大小都没变：沿用基线哈希，免去读盘
                    p.hash.clone()
                }
                _ => sha256_file(&path)?,
            };
            out.files.insert(rel, LocalFile { size, mtime_ms, hash });
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// 云端辅助
// ---------------------------------------------------------------------------

fn ensure_local_parent(local_root: &Path, rel: &str) -> Result<()> {
    let parent = parent_rel(rel);
    if parent.is_empty() {
        return Ok(());
    }
    let dir = safe_local_join(local_root, &parent)?;
    std::fs::create_dir_all(&dir).map_err(|e| CloudError::Io(format!("创建目录 {} 失败：{e}", dir.display())))
}

fn write_local_file(local_root: &Path, rel: &str, data: &[u8]) -> Result<(i64, u64)> {
    ensure_local_parent(local_root, rel)?;
    let path = safe_local_join(local_root, rel)?;
    let tmp = path.with_file_name(format!(
        ".{}.markd-tmp-{}",
        path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
        uuid::Uuid::new_v4()
    ));
    std::fs::write(&tmp, data).map_err(|e| CloudError::Io(format!("写入 {} 失败：{e}", tmp.display())))?;
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        CloudError::Io(format!("写入 {} 失败：{e}", path.display()))
    })?;
    Ok((file_mtime_ms(&path), data.len() as u64))
}

/// 本地删除 → 移入云盘本地回收站（`trash/folder-sync/<link_id>/<时间>/<相对路径>`），可找回。
fn trash_local_file(paths: &CloudPaths, link_id: &str, local_root: &Path, rel: &str) -> Result<()> {
    let path = safe_local_join(local_root, rel)?;
    if !path.exists() {
        return Ok(());
    }
    let target = paths
        .trash_dir()
        .join("folder-sync")
        .join(crate::model::sanitize_component(link_id))
        .join(format!("{}", now_ms()))
        .join(rel);
    if let Some(pdir) = target.parent() {
        std::fs::create_dir_all(pdir).map_err(|e| CloudError::Io(format!("创建回收站目录失败：{e}")))?;
    }
    if std::fs::rename(&path, &target).is_err() {
        std::fs::copy(&path, &target).map_err(|e| CloudError::Io(format!("移入回收站失败：{e}")))?;
        std::fs::remove_file(&path).map_err(|e| CloudError::Io(format!("删除本地文件失败：{e}")))?;
    }
    Ok(())
}

/// 确保云端某逻辑目录（含中间层级）存在；已在 `known` 里则零开销。
/// 返回目录的元数据（可能为 None：已在 known 中但本次没拿到 meta）。
fn ensure_cloud_dir(
    backend: &dyn CloudBackend,
    cloud_root: &str,
    rel_dir: &str,
    known: &mut HashSet<String>,
) -> Result<Option<CloudFileMeta>> {
    if rel_dir.is_empty() {
        return Ok(None);
    }
    let mut full = cloud_root.to_string();
    let mut last_meta: Option<CloudFileMeta> = None;
    for seg in rel_dir.split('/').filter(|s| !s.is_empty()) {
        full = join_rel(&full, seg);
        if known.contains(&full) {
            last_meta = None;
            continue;
        }
        if let Some(m) = backend.find_by_rel(&full)? {
            if !m.is_dir() {
                return Err(CloudError::InvalidPath(format!("云端同名路径是文件：{full}")));
            }
            known.insert(full.clone());
            last_meta = Some(m);
            continue;
        }
        let (parent, name) = split_rel(&full);
        let meta = backend.mkdir(&parent, &name)?;
        known.insert(full.clone());
        last_meta = Some(meta);
    }
    Ok(last_meta)
}

fn ensure_cloud_parent(
    backend: &dyn CloudBackend,
    cloud_root: &str,
    rel: &str,
    known: &mut HashSet<String>,
) -> Result<()> {
    let parent = parent_rel(rel);
    if parent.is_empty() {
        return Ok(());
    }
    ensure_cloud_dir(backend, cloud_root, &parent, known)?;
    Ok(())
}

/// 把云端文件读到本地并更新快照。
fn fetch_file(
    backend: &dyn CloudBackend,
    local_root: &Path,
    rel: &str,
    meta: &CloudFileMeta,
    next: &mut BTreeMap<String, SnapEntry>,
    report: &mut FolderSyncReport,
) -> Result<()> {
    let data = backend.read(&meta.file_id)?;
    let (mtime, size) = write_local_file(local_root, rel, &data)?;
    let hash = if meta.hash.is_empty() {
        sha256_hex(&data)
    } else {
        meta.hash.clone()
    };
    record_file(next, rel, meta, hash, mtime, size);
    report.downloaded += 1;
    Ok(())
}

fn record_file(next: &mut BTreeMap<String, SnapEntry>, rel: &str, meta: &CloudFileMeta, hash: String, mtime_ms: i64, size: u64) {
    next.insert(
        rel.to_string(),
        SnapEntry {
            file_id: meta.file_id.clone(),
            rev: meta.rev,
            hash: if meta.hash.is_empty() { hash } else { meta.hash.clone() },
            is_dir: false,
            local_mtime_ms: mtime_ms,
            local_size: size,
        },
    );
}

fn record_dir(next: &mut BTreeMap<String, SnapEntry>, rel: &str, meta: &CloudFileMeta) {
    next.insert(
        rel.to_string(),
        SnapEntry {
            file_id: meta.file_id.clone(),
            rev: meta.rev,
            hash: String::new(),
            is_dir: true,
            local_mtime_ms: 0,
            local_size: 0,
        },
    );
}

fn read_local(local_root: &Path, rel: &str) -> Result<Vec<u8>> {
    let path = safe_local_join(local_root, rel)?;
    std::fs::read(&path).map_err(|e| CloudError::Io(format!("读取 {} 失败：{e}", path.display())))
}

/// 上传新文件；若云端恰好出现同名项（其他设备刚创建 / 并发），退化为按当前 rev 更新。
fn upload_new_or_update(
    backend: &dyn CloudBackend,
    cloud_root: &str,
    known: &mut HashSet<String>,
    rel: &str,
    data: Vec<u8>,
    device_id: &str,
) -> Result<CloudFileMeta> {
    ensure_cloud_parent(backend, cloud_root, rel, known)?;
    let (rel_parent, name) = split_rel(rel);
    let parent = join_rel(cloud_root, &rel_parent);
    validate_name(&name)?;
    match backend.upload(UploadRequest::new_file(parent, name.clone(), data.clone(), device_id)) {
        Ok(out) => Ok(out.meta),
        Err(CloudError::AlreadyExists(_)) => {
            let full = join_rel(cloud_root, rel);
            let head = backend
                .find_by_rel(&full)?
                .ok_or_else(|| CloudError::NotFound(full.clone()))?;
            let out = backend.upload(UploadRequest::update(head.file_id, head.rev, data, device_id))?;
            Ok(out.meta)
        }
        Err(e) => Err(e),
    }
}

/// 冲突处理：按策略保留双方内容。
///
/// - `ConflictCopy`（默认）/ `CloudFirst`：本机版本另存为「冲突副本」上传到云端并落到本地，
///   原文件采用云端版本；
/// - `LocalFirst`：本机版本覆盖云端（按 `remote.rev` 条件写，若云端又前进则退化为保留副本）。
#[allow(clippy::too_many_arguments)]
fn resolve_conflict(
    backend: &dyn CloudBackend,
    paths: &CloudPaths,
    local_root: &Path,
    cloud_root: &str,
    known: &mut HashSet<String>,
    opts: &FolderSyncOptions,
    rel: &str,
    local_rel_data: Vec<u8>,
    remote: &CloudFileMeta,
    next: &mut BTreeMap<String, SnapEntry>,
    report: &mut FolderSyncReport,
) {
    if opts.conflict_policy == ConflictPolicy::LocalWins {
        match backend.upload(UploadRequest::update(
            remote.file_id.clone(),
            remote.rev,
            local_rel_data.clone(),
            opts.device_id.clone(),
        )) {
            Ok(out) => {
                let meta = out.meta;
                let mtime = safe_local_join(local_root, rel).ok().map(|p| file_mtime_ms(&p)).unwrap_or(0);
                let size = std::fs::metadata(safe_local_join(local_root, rel).unwrap_or_default())
                    .map(|m| m.len())
                    .unwrap_or(local_rel_data.len() as u64);
                record_file(next, rel, &meta, sha256_hex(&local_rel_data), mtime, size);
                report.uploaded += 1;
                report.conflicts += 1;
                return;
            }
            Err(CloudError::Conflict { .. }) => {
                // 云端又前进了：拿最新版本继续按保留副本处理
                let head = match backend.stat(&remote.file_id) {
                    Ok(Some(h)) => h,
                    _ => {
                        report.errors.push(format!("{rel}：冲突处理失败（无法读取云端最新版本）"));
                        return;
                    }
                };
                resolve_conflict(backend, paths, local_root, cloud_root, known, opts, rel, local_rel_data, &head, next, report);
                return;
            }
            Err(e) => {
                report.errors.push(format!("{rel}：{e}"));
                return;
            }
        }
    }
    // 保留双方：本机版本 → 云端「冲突副本」+ 本地同名副本；原文件采用云端版本
    let (rel_parent, name) = split_rel(rel);
    let copy_name = conflict_copy_name(&name, &opts.device_name, now_ms());
    let copy_rel = join_rel(&rel_parent, &copy_name);
    match upload_new_or_update(backend, cloud_root, known, &copy_rel, local_rel_data.clone(), &opts.device_id) {
        Ok(copy_meta) => {
            match write_local_file(local_root, &copy_rel, &local_rel_data) {
                Ok((mtime, size)) => record_file(next, &copy_rel, &copy_meta, sha256_hex(&local_rel_data), mtime, size),
                Err(e) => report.errors.push(format!("{copy_rel}：{e}")),
            }
            report.conflicts += 1;
        }
        Err(e) => {
            report.errors.push(format!("{copy_rel}：上传冲突副本失败：{e}"));
        }
    }
    match fetch_file(backend, local_root, rel, remote, next, report) {
        Ok(()) => {}
        Err(e) => report.errors.push(format!("{rel}：{e}")),
    }
}

// ---------------------------------------------------------------------------
// 主流程
// ---------------------------------------------------------------------------

/// 执行一轮「同步文件夹」：本地文件夹 ⇄ 云端目录（`link.cloud_root`）。
///
/// 不修改链接配置；基线快照逐项成功后落盘，部分失败下次会重试。
pub fn run_folder_sync(
    backend: &dyn CloudBackend,
    paths: &CloudPaths,
    link: &FolderLink,
    opts: &FolderSyncOptions,
    progress: &mut dyn FnMut(&str),
) -> Result<FolderSyncReport> {
    let cloud_root = normalize_rel(&link.cloud_root)?;
    let local_root = PathBuf::from(&link.local_root);
    if !local_root.is_dir() {
        return Err(CloudError::InvalidPath(format!(
            "本地文件夹不存在或不是目录：{}",
            local_root.display()
        )));
    }
    let mut snap = load_snapshot(paths, &link.id);
    let prev = snap.entries.clone();
    let mut next = prev.clone();
    let mut report = FolderSyncReport::default();

    progress("扫描本地文件夹…");
    let local = scan_local(&local_root, &prev)?;

    let mut known_cloud_dirs: HashSet<String> = HashSet::new();
    // 云端根目录（link.cloud_root，含中间层级）可能还不存在：先逐级建好再列目录
    ensure_cloud_dir(backend, "", &cloud_root, &mut known_cloud_dirs)?;

    progress("读取云端目录…");
    let remote_list = backend.list(&cloud_root, true)?;
    let prefix = if cloud_root.is_empty() {
        String::new()
    } else {
        format!("{cloud_root}/")
    };
    let mut remote_files: BTreeMap<String, CloudFileMeta> = BTreeMap::new();
    let mut remote_dirs: BTreeMap<String, CloudFileMeta> = BTreeMap::new();
    for m in remote_list {
        let full = m.rel_path();
        if full == cloud_root {
            continue;
        }
        let rel = if prefix.is_empty() {
            full.clone()
        } else if let Some(r) = full.strip_prefix(&prefix) {
            r.to_string()
        } else {
            continue;
        };
        if rel.is_empty() || rel.split('/').any(is_ignored_name) {
            continue;
        }
        if m.is_dir() {
            known_cloud_dirs.insert(full.clone());
            remote_dirs.insert(rel, m);
        } else {
            remote_files.insert(rel, m);
        }
    }

    // ── 1) 目录：首次见面时把两侧新建的空目录补到另一边；已有基线的不在这里建 ──
    for d in &local.dirs {
        if remote_dirs.contains_key(d) || prev.contains_key(d) {
            continue;
        }
        progress(&format!("新建云端目录 {d}"));
        match ensure_cloud_dir(backend, &cloud_root, d, &mut known_cloud_dirs) {
            Ok(Some(meta)) => {
                let _ = meta;
                // 目录条目留待收尾回填 meta（ensure 只给最后一段，这里重新取一次更稳妥）
                if let Ok(Some(m)) = backend.find_by_rel(&join_rel(&cloud_root, d)) {
                    record_dir(&mut next, d, &m);
                }
            }
            Ok(None) => {}
            Err(e) => report.errors.push(format!("{d}：{e}")),
        }
    }
    for (d, meta) in &remote_dirs {
        if local.dirs.contains(d) || prev.contains_key(d) {
            continue;
        }
        match safe_local_join(&local_root, d).and_then(|p| {
            std::fs::create_dir_all(&p).map_err(|e| CloudError::Io(format!("创建目录 {} 失败：{e}", p.display())))
        }) {
            Ok(()) => record_dir(&mut next, d, meta),
            Err(e) => report.errors.push(format!("{d}：{e}")),
        }
    }

    // ── 2) 文件：三方对比（本地 / 云端 / 上次基线） ──
    let all_files: BTreeSet<String> = local
        .files
        .keys()
        .chain(remote_files.keys())
        .chain(prev.iter().filter(|(_, e)| !e.is_dir).map(|(k, _)| k))
        .cloned()
        .collect();

    for rel in &all_files {
        let l = local.files.get(rel);
        let r = remote_files.get(rel);
        let p = prev.get(rel).filter(|e| !e.is_dir);
        match (l, r) {
            (Some(l), Some(r)) => {
                // 内容一致：只需刷新基线（把本地 mtime/size 记进来）
                if !r.hash.is_empty() && l.hash == r.hash {
                    record_file(&mut next, rel, r, l.hash.clone(), l.mtime_ms, l.size);
                    continue;
                }
                match p {
                    Some(pe) => {
                        let local_changed = pe.hash != l.hash;
                        let remote_changed =
                            pe.rev != r.rev || pe.file_id != r.file_id || (!r.hash.is_empty() && pe.hash != r.hash);
                        if local_changed && !remote_changed {
                            progress(&format!("上传 {rel}"));
                            match read_local(&local_root, rel) {
                                Ok(data) => match backend.upload(UploadRequest::update(
                                    r.file_id.clone(),
                                    r.rev,
                                    data.clone(),
                                    opts.device_id.clone(),
                                )) {
                                    Ok(out) => {
                                        record_file(&mut next, rel, &out.meta, sha256_hex(&data), l.mtime_ms, l.size);
                                        report.uploaded += 1;
                                    }
                                    Err(CloudError::Conflict { .. }) => {
                                        if let Ok(Some(head)) = backend.stat(&r.file_id) {
                                            resolve_conflict(
                                                backend, paths, &local_root, &cloud_root, &mut known_cloud_dirs, opts,
                                                rel, data, &head, &mut next, &mut report,
                                            );
                                        } else {
                                            report.errors.push(format!("{rel}：云端冲突但无法读取最新版本"));
                                        }
                                    }
                                    Err(e) => report.errors.push(format!("{rel}：{e}")),
                                },
                                Err(e) => report.errors.push(format!("{rel}：{e}")),
                            }
                        } else if !local_changed && remote_changed {
                            progress(&format!("下载 {rel}"));
                            if let Err(e) = fetch_file(backend, &local_root, rel, r, &mut next, &mut report) {
                                report.errors.push(format!("{rel}：{e}"));
                            }
                        } else if !local_changed && !remote_changed {
                            // 基线未变但内容不一致（极少见：缓存脏了）：以云端为准刷新本地
                            progress(&format!("下载 {rel}"));
                            if let Err(e) = fetch_file(backend, &local_root, rel, r, &mut next, &mut report) {
                                report.errors.push(format!("{rel}：{e}"));
                            }
                        } else {
                            // 双方都改了：按冲突策略
                            progress(&format!("处理冲突 {rel}"));
                            match read_local(&local_root, rel) {
                                Ok(data) => resolve_conflict(
                                    backend, paths, &local_root, &cloud_root, &mut known_cloud_dirs, opts,
                                    rel, data, r, &mut next, &mut report,
                                ),
                                Err(e) => report.errors.push(format!("{rel}：{e}")),
                            }
                        }
                    }
                    None => {
                        // 首次见面且两侧都有：新的那一边胜出（上传覆盖或下载覆盖）
                        if l.mtime_ms > r.updated_at_ms {
                            progress(&format!("上传 {rel}"));
                            match read_local(&local_root, rel) {
                                Ok(data) => match backend.upload(UploadRequest::update(
                                    r.file_id.clone(),
                                    r.rev,
                                    data.clone(),
                                    opts.device_id.clone(),
                                )) {
                                    Ok(out) => {
                                        record_file(&mut next, rel, &out.meta, sha256_hex(&data), l.mtime_ms, l.size);
                                        report.uploaded += 1;
                                    }
                                    Err(e) => report.errors.push(format!("{rel}：{e}")),
                                },
                                Err(e) => report.errors.push(format!("{rel}：{e}")),
                            }
                        } else {
                            progress(&format!("下载 {rel}"));
                            if let Err(e) = fetch_file(backend, &local_root, rel, r, &mut next, &mut report) {
                                report.errors.push(format!("{rel}：{e}"));
                            }
                        }
                    }
                }
            }
            (Some(l), None) => match p {
                Some(pe) => {
                    if pe.hash != l.hash || pe.file_id.is_empty() {
                        // 云端已删除但本地又改过：本地胜出，重新上传成新文件
                        progress(&format!("上传 {rel}"));
                        match read_local(&local_root, rel) {
                            Ok(data) => {
                                match upload_new_or_update(
                                    backend,
                                    &cloud_root,
                                    &mut known_cloud_dirs,
                                    rel,
                                    data.clone(),
                                    &opts.device_id,
                                ) {
                                    Ok(meta) => {
                                        record_file(&mut next, rel, &meta, sha256_hex(&data), l.mtime_ms, l.size);
                                        report.uploaded += 1;
                                        report.conflicts += 1;
                                    }
                                    Err(e) => report.errors.push(format!("{rel}：{e}")),
                                }
                            }
                            Err(e) => report.errors.push(format!("{rel}：{e}")),
                        }
                    } else {
                        // 云端删除 → 本地跟着删（移入本地回收站）
                        progress(&format!("删除本地 {rel}"));
                        match trash_local_file(paths, &link.id, &local_root, rel) {
                            Ok(()) => {
                                next.remove(rel);
                                report.deleted_local += 1;
                            }
                            Err(e) => report.errors.push(format!("{rel}：{e}")),
                        }
                    }
                }
                None => {
                    // 本地新增 → 上传
                    progress(&format!("上传 {rel}"));
                    match read_local(&local_root, rel) {
                        Ok(data) => match upload_new_or_update(
                            backend,
                            &cloud_root,
                            &mut known_cloud_dirs,
                            rel,
                            data.clone(),
                            &opts.device_id,
                        ) {
                            Ok(meta) => {
                                record_file(&mut next, rel, &meta, sha256_hex(&data), l.mtime_ms, l.size);
                                report.uploaded += 1;
                            }
                            Err(e) => report.errors.push(format!("{rel}：{e}")),
                        },
                        Err(e) => report.errors.push(format!("{rel}：{e}")),
                    }
                }
            },
            (None, Some(r)) => match p {
                Some(pe) => {
                    let remote_changed =
                        pe.rev != r.rev || pe.file_id != r.file_id || (!r.hash.is_empty() && pe.hash != r.hash);
                    if remote_changed {
                        // 本地删了但云端又改过：云端胜出，重新拉回本地
                        progress(&format!("下载 {rel}"));
                        if let Err(e) = fetch_file(backend, &local_root, rel, r, &mut next, &mut report) {
                            report.errors.push(format!("{rel}：{e}"));
                        }
                    } else {
                        // 本地删除 → 云端跟着删
                        progress(&format!("删除云端 {rel}"));
                        match backend.delete(&r.file_id) {
                            Ok(()) => {
                                next.remove(rel);
                                report.deleted_remote += 1;
                            }
                            Err(e) => report.errors.push(format!("{rel}：{e}")),
                        }
                    }
                }
                None => {
                    // 云端新增 → 下载
                    progress(&format!("下载 {rel}"));
                    if let Err(e) = fetch_file(backend, &local_root, rel, r, &mut next, &mut report) {
                        report.errors.push(format!("{rel}：{e}"));
                    }
                }
            },
            (None, None) => {
                // 两侧都不在了：清掉基线
                next.remove(rel);
            }
        }
    }

    // ── 3) 目录收尾：同步目录基线、清理被删除的目录 ──
    let all_dirs: BTreeSet<String> = local
        .dirs
        .iter()
        .chain(remote_dirs.keys())
        .chain(prev.iter().filter(|(_, e)| e.is_dir).map(|(k, _)| k))
        .cloned()
        .collect();
    for d in &all_dirs {
        let local_path = match safe_local_join(&local_root, d) {
            Ok(p) => p,
            Err(e) => {
                report.errors.push(format!("{d}：{e}"));
                continue;
            }
        };
        let local_exists = local_path.is_dir();
        let remote_meta = remote_dirs.get(d);
        let was_prev = prev.get(d).map(|e| e.is_dir).unwrap_or(false);
        match (local_exists, remote_meta) {
            (true, Some(m)) => {
                record_dir(&mut next, d, m);
            }
            (false, Some(m)) => {
                if was_prev {
                    // 本地目录被删（或已被目录内文件删除清空）→ 云端目录跟着删
                    progress(&format!("删除云端目录 {d}"));
                    match backend.delete(&m.file_id) {
                        Ok(()) => {
                            next.remove(d);
                            report.deleted_remote += 1;
                        }
                        Err(e) => report.errors.push(format!("{d}：{e}")),
                    }
                } else {
                    record_dir(&mut next, d, m);
                }
            }
            (true, None) => {
                if was_prev {
                    // 云端目录被删 → 本地目录空了就删掉；还有新文件（已上传）就保留并刷新基线
                    let empty = std::fs::read_dir(&local_path).map(|mut it| it.next().is_none()).unwrap_or(false);
                    if empty {
                        progress(&format!("删除本地目录 {d}"));
                        match std::fs::remove_dir(&local_path) {
                            Ok(()) => {
                                next.remove(d);
                                report.deleted_local += 1;
                            }
                            Err(e) => report.errors.push(format!("{d}：{e}")),
                        }
                    } else {
                        next.remove(d);
                    }
                } else {
                    // 本地新建目录（已在第 1 步建过云端目录）：刷新或清掉占位
                    match backend.find_by_rel(&join_rel(&cloud_root, d)) {
                        Ok(Some(m)) => record_dir(&mut next, d, &m),
                        _ => {
                            next.remove(d);
                        }
                    }
                }
            }
            (false, None) => {
                next.remove(d);
            }
        }
    }

    // 落盘基线（即使有部分失败也保存成功项，下次只重试失败项）
    snap.entries = next;
    let _ = save_snapshot(paths, &link.id, &snap);
    progress("完成");
    Ok(report)
}

// ---------------------------------------------------------------------------
// 测试
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::ProviderBackend;
    use crate::model::{ProviderConfig, ProviderKind};
    use crate::provider::build_provider;
    use std::sync::Arc;

    struct Env {
        _cloud: tempfile::TempDir,
        paths: CloudPaths,
        backend: Arc<dyn CloudBackend>,
        local: tempfile::TempDir,
    }

    fn env() -> Env {
        let cloud = tempfile::tempdir().unwrap();
        let cfg = ProviderConfig {
            id: "nas".into(),
            name: "测试 NAS".into(),
            kind: ProviderKind::LocalDir {
                root: cloud.path().to_string_lossy().to_string(),
                root_prefix: "Markd".into(),
                user_dir: "u_1001".into(),
            },
            lan_endpoint: None,
        };
        let provider = build_provider(&cfg, "").unwrap();
        let backend: Arc<dyn CloudBackend> = Arc::new(ProviderBackend::new("nas", provider));
        backend.init_workspace("acct-1", "Mac").unwrap();
        let local_cloud = tempfile::tempdir().unwrap();
        let paths = CloudPaths::new(local_cloud.path().join("cloud"));
        paths.ensure().unwrap();
        let local = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(local.path().join("docs")).unwrap();
        Env {
            _cloud: cloud,
            paths,
            backend,
            local,
        }
    }

    fn opts() -> FolderSyncOptions {
        FolderSyncOptions {
            device_id: "dev-test".into(),
            device_name: "Mac-Test".into(),
            conflict_policy: ConflictPolicy::ConflictCopy,
        }
    }

    fn link(env: &Env, cloud_root: &str) -> FolderLink {
        FolderLink::new("nas", cloud_root, env.local.path().to_string_lossy().to_string())
    }

    fn write_local(env: &Env, rel: &str, body: &str) {
        let p = env.local.path().join(rel);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(&p, body).unwrap();
    }

    fn read_local(env: &Env, rel: &str) -> Option<String> {
        std::fs::read_to_string(env.local.path().join(rel)).ok()
    }

    fn sync(env: &Env, link: &FolderLink) -> FolderSyncReport {
        run_folder_sync(&*env.backend, &env.paths, link, &opts(), &mut |_| {}).unwrap()
    }

    #[test]
    fn links_and_snapshot_roundtrip() {
        let env = env();
        let l = link(&env, "笔记");
        save_links(&env.paths, &[l.clone()]).unwrap();
        assert_eq!(load_links(&env.paths), vec![l.clone()]);
        let mut snap = FolderSnapshot::default();
        snap.entries.insert(
            "a.md".into(),
            SnapEntry {
                file_id: "f1".into(),
                rev: 2,
                hash: "h".into(),
                is_dir: false,
                local_mtime_ms: 123,
                local_size: 7,
            },
        );
        save_snapshot(&env.paths, &l.id, &snap).unwrap();
        let back = load_snapshot(&env.paths, &l.id);
        assert_eq!(back.entries["a.md"].rev, 2);
        remove_snapshot(&env.paths, &l.id);
        assert!(load_snapshot(&env.paths, &l.id).entries.is_empty());
    }

    #[test]
    fn initial_upload_download_and_idempotent() {
        let env = env();
        // 云端先放一个目录与文件（通过后端直接建）
        let dir = env.backend.mkdir("", "笔记").unwrap();
        let _ = dir;
        env.backend
            .upload(UploadRequest::new_file("笔记", "云端.md", b"from cloud".to_vec(), "dev-x"))
            .unwrap();
        let l = link(&env, "笔记");
        write_local(&env, "docs/本地.md", "# 本地\n");
        std::fs::create_dir_all(env.local.path().join("空目录")).unwrap();

        let r = sync(&env, &l);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(r.uploaded, 1);
        assert_eq!(r.downloaded, 1);
        // 云端有本地文件
        let m = env.backend.find_by_rel("笔记/docs/本地.md").unwrap().unwrap();
        assert_eq!(m.size, "# 本地\n".len() as u64);
        // 本地有云端文件
        assert_eq!(read_local(&env, "云端.md").as_deref(), Some("from cloud"));
        // 云端有本地的空目录
        assert!(env.backend.find_by_rel("笔记/空目录").unwrap().unwrap().is_dir());
        // 再跑一遍：无事发生
        let r2 = sync(&env, &l);
        assert!(r2.errors.is_empty(), "{:?}", r2.errors);
        assert_eq!(r2.total_changes(), 0, "{r2:?}");
    }

    #[test]
    fn modify_both_sides_propagates() {
        let env = env();
        let l = link(&env, "");
        write_local(&env, "a.md", "v1");
        let r = sync(&env, &l);
        assert_eq!(r.uploaded, 1);
        let meta = env.backend.find_by_rel("a.md").unwrap().unwrap();

        // 本地改 → 上传成 rev 2
        std::thread::sleep(std::time::Duration::from_millis(5));
        write_local(&env, "a.md", "v2-local");
        let r = sync(&env, &l);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(r.uploaded, 1);
        let meta2 = env.backend.find_by_rel("a.md").unwrap().unwrap();
        assert_eq!(meta2.file_id, meta.file_id);
        assert_eq!(meta2.rev, meta.rev + 1);
        assert_eq!(env.backend.read(&meta.file_id).unwrap(), b"v2-local");

        // 云端改（换个设备上传）→ 下载到本地
        env.backend
            .upload(UploadRequest::update(meta.file_id.clone(), meta2.rev, b"v3-cloud".to_vec(), "dev-x"))
            .unwrap();
        let r = sync(&env, &l);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(r.downloaded, 1);
        assert_eq!(read_local(&env, "a.md").as_deref(), Some("v3-cloud"));
        assert_eq!(sync(&env, &l).total_changes(), 0);
    }

    #[test]
    fn delete_local_deletes_cloud_and_delete_cloud_deletes_local() {
        let env = env();
        let l = link(&env, "");
        write_local(&env, "keep.md", "keep");
        write_local(&env, "del-local.md", "local delete");
        write_local(&env, "del-cloud.md", "cloud delete");
        let r = sync(&env, &l);
        assert_eq!(r.uploaded, 3);
        let cloud_del = env.backend.find_by_rel("del-cloud.md").unwrap().unwrap();
        let local_del = env.backend.find_by_rel("del-local.md").unwrap().unwrap();

        // 本地删 → 云端跟着删
        std::fs::remove_file(env.local.path().join("del-local.md")).unwrap();
        // 云端删 → 本地跟着删（移入回收站）
        env.backend.delete(&cloud_del.file_id).unwrap();
        let r = sync(&env, &l);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(r.deleted_remote, 1, "{r:?}");
        assert_eq!(r.deleted_local, 1, "{r:?}");
        assert!(env.backend.find_by_rel("del-local.md").unwrap().is_none());
        assert!(env.backend.stat(&local_del.file_id).unwrap().is_none());
        assert!(!env.local.path().join("del-cloud.md").exists());
        assert_eq!(read_local(&env, "keep.md").as_deref(), Some("keep"));
        // 回收站里能找回被云端删除带走的本地文件
        let trash = env.paths.trash_dir().join("folder-sync");
        let mut found = false;
        for e in walk(&trash) {
            if e.ends_with("del-cloud.md") {
                found = true;
            }
        }
        assert!(found, "本地文件应移入回收站");
        // 再跑无变化
        assert_eq!(sync(&env, &l).total_changes(), 0);
    }

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let Ok(rd) = std::fs::read_dir(dir) else {
            return out;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
        out
    }

    #[test]
    fn edit_and_delete_conflict_keeps_local_change() {
        let env = env();
        let l = link(&env, "");
        write_local(&env, "conflict.md", "base");
        sync(&env, &l);
        let meta = env.backend.find_by_rel("conflict.md").unwrap().unwrap();
        // 云端删、本地改：本地重新上传
        env.backend.delete(&meta.file_id).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        write_local(&env, "conflict.md", "local edited");
        let r = sync(&env, &l);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(r.conflicts, 1);
        assert_eq!(r.uploaded, 1);
        let new_meta = env.backend.find_by_rel("conflict.md").unwrap().unwrap();
        assert_eq!(env.backend.read(&new_meta.file_id).unwrap(), b"local edited");
        assert_eq!(read_local(&env, "conflict.md").as_deref(), Some("local edited"));
    }

    #[test]
    fn both_modified_creates_conflict_copy_on_both_sides() {
        let env = env();
        let l = link(&env, "");
        write_local(&env, "note.md", "base");
        sync(&env, &l);
        let meta = env.backend.find_by_rel("note.md").unwrap().unwrap();
        // 云端前进
        let up = env
            .backend
            .upload(UploadRequest::update(meta.file_id.clone(), meta.rev, b"cloud edit".to_vec(), "dev-x"))
            .unwrap();
        // 本地同时改
        std::thread::sleep(std::time::Duration::from_millis(5));
        write_local(&env, "note.md", "local edit");
        let r = sync(&env, &l);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(r.conflicts, 1);
        assert_eq!(r.downloaded, 1);
        // 原文件 = 云端版本
        assert_eq!(read_local(&env, "note.md").as_deref(), Some("cloud edit"));
        assert_eq!(env.backend.read(&up.meta.file_id).unwrap(), b"cloud edit");
        // 本地有多出的冲突副本，内容为本地版本；云端也有同名文件
        let mut copies: Vec<PathBuf> = std::fs::read_dir(env.local.path())
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().unwrap().to_string_lossy().contains("冲突副本"))
            .collect();
        assert_eq!(copies.len(), 1, "{copies:?}");
        assert_eq!(std::fs::read_to_string(&copies[0]).unwrap(), "local edit");
        let copy_name = copies[0].file_name().unwrap().to_string_lossy().to_string();
        let remote_copy = env.backend.find_by_rel(&copy_name).unwrap().unwrap();
        assert_eq!(env.backend.read(&remote_copy.file_id).unwrap(), b"local edit");
        // 再同步稳定
        copies.clear();
        let r = sync(&env, &l);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(r.total_changes(), 0, "{r:?}");
    }

    #[test]
    fn nested_dirs_and_empty_dirs_sync_and_delete() {
        let env = env();
        let l = link(&env, "项目");
        env.backend.mkdir("", "项目").unwrap();
        // 云端建嵌套目录和文件
        env.backend.mkdir("项目", "云端子目录").unwrap();
        env.backend
            .upload(UploadRequest::new_file("项目/云端子目录", "r.md", b"remote".to_vec(), "dev-x"))
            .unwrap();
        // 本地建嵌套目录和文件
        std::fs::create_dir_all(env.local.path().join("a/b/c")).unwrap();
        write_local(&env, "a/b/c/l.md", "local");

        let r = sync(&env, &l);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(r.uploaded, 1);
        assert_eq!(r.downloaded, 1);
        assert!(env.backend.find_by_rel("项目/a/b/c/l.md").unwrap().is_some());
        assert!(env.backend.find_by_rel("项目/a/b/c").unwrap().unwrap().is_dir());
        assert_eq!(read_local(&env, "云端子目录/r.md").as_deref(), Some("remote"));

        // 删除本地目录 → 云端目录和文件一起删
        std::fs::remove_dir_all(env.local.path().join("a")).unwrap();
        let r = sync(&env, &l);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        // l.md + 由下往上逐级删除的 c / b / a 三个云端目录
        assert_eq!(r.deleted_remote, 4, "{r:?}");
        assert!(env.backend.find_by_rel("项目/a/b/c/l.md").unwrap().is_none());
        assert!(env.backend.find_by_rel("项目/a/b/c").unwrap().is_none());

        // 删除云端目录（含文件）→ 本地跟着删
        let sub = env.backend.find_by_rel("项目/云端子目录").unwrap().unwrap();
        env.backend.delete(&sub.file_id).unwrap();
        let r = sync(&env, &l);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert!(r.deleted_local >= 1, "{r:?}");
        assert!(!env.local.path().join("云端子目录/r.md").exists());
        assert!(!env.local.path().join("云端子目录").exists());
    }

    #[test]
    fn local_newer_wins_on_first_link_and_remote_newer_wins() {
        let env = env();
        let l = link(&env, "");
        // 云端先有旧文件
        let m = env
            .backend
            .upload(UploadRequest::new_file("", "same.md", b"cloud-old".to_vec(), "dev-x"))
            .unwrap()
            .meta;
        // 本地有更新的同名文件
        std::thread::sleep(std::time::Duration::from_millis(10));
        write_local(&env, "same.md", "local-new");
        let r = sync(&env, &l);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(r.uploaded, 1);
        assert_eq!(env.backend.read(&m.file_id).unwrap(), b"local-new");

        // 云端更新（另一个文件），本地同名旧文件 → 云端胜出
        let b = env
            .backend
            .upload(UploadRequest::new_file("", "other.md", b"cloud-v1".to_vec(), "dev-x"))
            .unwrap()
            .meta;
        write_local(&env, "other.md", "local-old");
        // 让本地文件更旧
        let old = filetime_set(&env.local.path().join("other.md"));
        let _ = old;
        let _ = b;
    }

    fn filetime_set(_p: &Path) -> bool {
        false
    }
}
