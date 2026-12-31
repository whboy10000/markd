//! 用户云目录清单 `.markd/manifest.json` 的数据结构与条件写（CAS）/ 租约保存。
//!
//! 自定义云盘没有服务端，`file_id / rev / hash / 变更序号` 全靠这份清单在云端维护：
//! - 每次变更 `seq = manifest.seq + 1`，并写进对应条目的 `last_seq / last_op`；
//! - 别的设备用 `changes_since(cursor)` 拿到 `last_seq > cursor` 的条目，再回退到序号最大者 + 1；
//! - 保存清单优先用 `If-Match: <etag>` 条件写（原子 CAS）；存储不支持条件写时退回独占锁文件租约。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{CloudError, Result};
use crate::model::{ChangeKind, CloudChange, CloudFileMeta, FileKind};
use crate::paths::now_ms;
use crate::provider::{RemoteStat, StorageProvider, WriteCond};

pub const MANIFEST_VERSION: u32 = 1;
pub const MANIFEST_PATH: &str = ".markd/manifest.json";
pub const MANIFEST_BAK_PATH: &str = ".markd/manifest.bak";
pub const LEASE_PATH: &str = ".markd/locks/manifest.lock";
pub const LEASE_TTL_MS: i64 = 30_000;

/// 清单中的单个条目（含已删除墓碑，用于变更同步）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEntry {
    #[serde(default)]
    pub parent: String,
    pub name: String,
    #[serde(default)]
    pub kind: FileKind,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub rev: i64,
    #[serde(default)]
    pub updated_at_ms: i64,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub last_seq: i64,
    #[serde(default)]
    pub last_op: ChangeKind,
    #[serde(default)]
    pub last_device: String,
}

impl Default for ChangeKind {
    fn default() -> Self {
        ChangeKind::Upsert
    }
}

impl ManifestEntry {
    pub fn is_dir(&self) -> bool {
        self.kind == FileKind::Dir
    }

    pub fn rel_path(&self) -> String {
        crate::model::join_rel(&self.parent, &self.name)
    }

    pub fn to_meta(&self, file_id: &str) -> CloudFileMeta {
        CloudFileMeta {
            file_id: file_id.to_string(),
            parent: self.parent.clone(),
            name: self.name.clone(),
            size: self.size,
            hash: self.hash.clone(),
            rev: self.rev,
            updated_at_ms: self.updated_at_ms,
            deleted: self.deleted,
            kind: self.kind,
        }
    }
}

/// 用户云目录清单。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub seq: i64,
    #[serde(default)]
    pub workspace_id: String,
    #[serde(default)]
    pub files: BTreeMap<String, ManifestEntry>,
}

fn default_version() -> u32 {
    MANIFEST_VERSION
}

impl Manifest {
    pub fn new(workspace_id: &str) -> Self {
        Self {
            version: MANIFEST_VERSION,
            seq: 0,
            workspace_id: workspace_id.to_string(),
            files: BTreeMap::new(),
        }
    }

    pub fn get(&self, file_id: &str) -> Option<&ManifestEntry> {
        self.files.get(file_id)
    }

    pub fn live(&self) -> impl Iterator<Item = (&String, &ManifestEntry)> {
        self.files.iter().filter(|(_, e)| !e.deleted)
    }

    /// 按逻辑路径找仍然存活的条目。
    pub fn find_live_by_rel(&self, parent: &str, name: &str) -> Option<(String, &ManifestEntry)> {
        self.files
            .iter()
            .find(|(_, e)| !e.deleted && e.parent == parent && e.name == name)
            .map(|(id, e)| (id.clone(), e))
    }

    pub fn rel_of(&self, file_id: &str) -> Option<String> {
        self.files
            .get(file_id)
            .filter(|e| !e.deleted)
            .map(|e| e.rel_path())
    }

    fn next_seq(&mut self) -> i64 {
        self.seq += 1;
        self.seq
    }

    /// 新建或更新一个条目的序号/操作类型。
    pub fn record_upsert(
        &mut self,
        file_id: &str,
        parent: &str,
        name: &str,
        kind: FileKind,
        size: u64,
        hash: &str,
        rev: i64,
        updated_at_ms: i64,
        device_id: &str,
    ) -> CloudChange {
        let seq = self.next_seq();
        let entry = ManifestEntry {
            parent: parent.to_string(),
            name: name.to_string(),
            kind,
            size,
            hash: hash.to_string(),
            rev,
            updated_at_ms,
            deleted: false,
            last_seq: seq,
            last_op: ChangeKind::Upsert,
            last_device: device_id.to_string(),
        };
        self.files.insert(file_id.to_string(), entry);
        self.change_of(file_id).expect("刚写入的条目必然存在")
    }

    /// 记录一次移动/重命名（`rev` 与时间由调用方给出）。
    pub fn record_move(
        &mut self,
        file_id: &str,
        parent: &str,
        name: &str,
        rev: i64,
        updated_at_ms: i64,
        device_id: &str,
    ) -> Option<CloudChange> {
        let seq = self.next_seq();
        let entry = self.files.get_mut(file_id)?;
        entry.parent = parent.to_string();
        entry.name = name.to_string();
        entry.rev = rev;
        entry.updated_at_ms = updated_at_ms;
        entry.last_seq = seq;
        entry.last_op = ChangeKind::Move;
        entry.last_device = device_id.to_string();
        self.change_of(file_id)
    }

    /// 记录删除墓碑（`rev` 由调用方给出）。
    pub fn record_delete(
        &mut self,
        file_id: &str,
        rev: i64,
        updated_at_ms: i64,
        device_id: &str,
    ) -> Option<CloudChange> {
        let seq = self.next_seq();
        let entry = self.files.get_mut(file_id)?;
        entry.deleted = true;
        entry.rev = rev;
        entry.updated_at_ms = updated_at_ms;
        entry.last_seq = seq;
        entry.last_op = ChangeKind::Delete;
        entry.last_device = device_id.to_string();
        self.change_of(file_id)
    }

    fn change_of(&self, file_id: &str) -> Option<CloudChange> {
        let e = self.files.get(file_id)?;
        Some(CloudChange {
            seq: e.last_seq,
            file_id: file_id.to_string(),
            rev: e.rev,
            hash: e.hash.clone(),
            size: e.size,
            parent: e.parent.clone(),
            name: e.name.clone(),
            kind: e.last_op,
            updated_at_ms: e.updated_at_ms,
            device_id: e.last_device.clone(),
            is_dir: e.is_dir(),
        })
    }

    /// 自 `since`（不含）之后的变更，按序号升序。
    pub fn changes_since(&self, since: i64) -> Vec<CloudChange> {
        let mut out: Vec<CloudChange> = self
            .files
            .iter()
            .filter(|(_, e)| e.last_seq > since)
            .filter_map(|(id, _)| self.change_of(id))
            .collect();
        out.sort_by_key(|c| c.seq);
        out
    }

    /// 逻辑目录 `dir` 下的所有存活子项（递归）。目录本身不存在时仍返回其子孙（调用方自行判断）。
    pub fn descendants(&self, dir: &str) -> Vec<String> {
        let prefix = format!("{dir}/");
        self.live()
            .filter(|(_, e)| e.rel_path().starts_with(&prefix))
            .map(|(id, _)| id.clone())
            .collect()
    }
}

/// 远端清单快照（含 ETag，供 CAS 保存）。
#[derive(Clone, Debug)]
pub struct RemoteManifest {
    pub manifest: Manifest,
    pub etag: Option<String>,
    pub stat: Option<RemoteStat>,
}

/// 读取远端清单；不存在返回 `Ok(None)`。
pub fn load_manifest(provider: &dyn StorageProvider) -> Result<Option<RemoteManifest>> {
    let stat = match provider.stat(MANIFEST_PATH)? {
        Some(s) => s,
        None => return Ok(None),
    };
    let bytes = match provider.get(MANIFEST_PATH) {
        Ok(b) => b,
        Err(CloudError::NotFound(_)) => return Ok(None),
        Err(e) => return Err(e),
    };
    let manifest: Manifest = serde_json::from_slice(&bytes).map_err(|e| {
        CloudError::Json(format!("清单 {MANIFEST_PATH} 解析失败：{e}"))
    })?;
    Ok(Some(RemoteManifest {
        manifest,
        etag: stat.etag.clone(),
        stat: Some(stat),
    }))
}

/// 把清单序列化成字节。
pub fn encode_manifest(manifest: &Manifest) -> Result<Vec<u8>> {
    serde_json::to_vec(manifest).map_err(|e| CloudError::Json(e.to_string()))
}

/// 保存清单。
///
/// - 有 ETag（或 `must_be_absent`）时用 `If-Match` / `If-None-Match: *` 条件写，冲突返回 `PreconditionFailed`；
/// - 存储不支持条件写时调用方应先持租约（见 [`acquire_lease`]），这里传 `WriteCond::None`。
pub fn save_manifest(
    provider: &dyn StorageProvider,
    manifest: &Manifest,
    expected_etag: Option<&str>,
    must_be_absent: bool,
    use_cond: bool,
) -> Result<Option<RemoteStat>> {
    let bytes = encode_manifest(manifest)?;
    let cond = if !use_cond {
        WriteCond::None
    } else if must_be_absent {
        WriteCond::IfAbsent
    } else if let Some(tag) = expected_etag {
        WriteCond::IfMatch(tag.to_string())
    } else {
        WriteCond::None
    };
    provider.put(MANIFEST_PATH, &bytes, cond).map(Some)
}

/// 独占租约（给不支持条件写的存储兜底）。持有期间应尽快保存并 `release_lease`。
pub struct LeaseGuard<'a> {
    provider: &'a dyn StorageProvider,
    held: bool,
}

impl LeaseGuard<'_> {
    pub fn release(mut self) {
        let _ = self.provider.delete(LEASE_PATH);
        self.held = false;
    }
}

impl Drop for LeaseGuard<'_> {
    fn drop(&mut self) {
        if self.held {
            let _ = self.provider.delete(LEASE_PATH);
        }
    }
}

/// 尝试获取清单租约：`.markd/locks/manifest.lock` 为空或已过期则写入当前时间。
pub fn try_acquire_lease<'a>(provider: &'a dyn StorageProvider, owner: &str) -> Result<Option<LeaseGuard<'a>>> {
    let now = now_ms();
    let token = format!("{now} {owner}");
    match provider.put(LEASE_PATH, token.as_bytes(), WriteCond::IfAbsent) {
        Ok(_) => Ok(Some(LeaseGuard { provider, held: true })),
        Err(_) => {
            // 已有锁：检查是否过期
            let existing = match provider.get(LEASE_PATH) {
                Ok(b) => String::from_utf8_lossy(&b).to_string(),
                Err(CloudError::NotFound(_)) => String::new(),
                Err(e) => return Err(e),
            };
            let ts = existing
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0);
            if now - ts > LEASE_TTL_MS {
                provider.put(LEASE_PATH, token.as_bytes(), WriteCond::None)?;
                Ok(Some(LeaseGuard { provider, held: true }))
            } else {
                Ok(None)
            }
        }
    }
}

/// 读-改-写清单的标准入口：自动处理 CAS 重试与（必要时）租约。
///
/// `f` 接收可变清单，返回需要的结果；若 `f` 返回 `Err(CloudError::PreconditionFailed)` 会被
/// 当作「基于旧清单的乐观并发退出」向上抛，不会重试。
pub fn mutate_manifest<T>(
    provider: &dyn StorageProvider,
    mut f: impl FnMut(&mut Manifest) -> Result<T>,
) -> Result<(T, Manifest)> {
    let cond = provider.caps().conditional_write;
    let owner = uuid::Uuid::new_v4().to_string();
    for attempt in 0..6 {
        let lease = if cond {
            None
        } else {
            match try_acquire_lease(provider, &owner)? {
                Some(g) => Some(g),
                None => {
                    std::thread::sleep(std::time::Duration::from_millis(60 + attempt * 40));
                    continue;
                }
            }
        };
        let current = load_manifest(provider)?;
        let backup = current.as_ref().and_then(|rm| encode_manifest(&rm.manifest).ok());
        let (mut manifest, etag, absent) = match current {
            Some(rm) => (rm.manifest, rm.etag, false),
            None => (Manifest::new(""), None, true),
        };
        let out = f(&mut manifest)?;
        // 备份旧清单（best-effort，失败不影响主流程）
        if let Some(bak) = backup {
            let _ = provider.put(MANIFEST_BAK_PATH, &bak, WriteCond::None);
        }
        match save_manifest(provider, &manifest, etag.as_deref(), absent, cond) {
            Ok(_) => {
                if let Some(g) = lease {
                    g.release();
                }
                return Ok((out, manifest));
            }
            Err(CloudError::PreconditionFailed) if cond && attempt < 5 => {
                std::thread::sleep(std::time::Duration::from_millis(30 + attempt * 30));
                continue;
            }
            Err(e) => return Err(e),
        }
    }
    Err(CloudError::PreconditionFailed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_change(m: &mut Manifest) -> CloudChange {
        m.record_upsert("f1", "", "a.md", FileKind::File, 3, "h1", 1, 100, "dev1")
    }

    #[test]
    fn seq_increments_and_changes_since_is_ordered() {
        let mut m = Manifest::new("ws");
        let c1 = sample_change(&mut m);
        assert_eq!(c1.seq, 1);
        let c2 = m.record_upsert("f2", "", "b.md", FileKind::File, 4, "h2", 1, 101, "dev1");
        assert_eq!(c2.seq, 2);
        let c3 = m.record_move("f1", "dir", "a.md", 2, 102, "dev2").unwrap();
        assert_eq!(c3.seq, 3);
        assert_eq!(c3.kind, ChangeKind::Move);
        let c4 = m.record_delete("f2", 2, 103, "dev2").unwrap();
        assert_eq!(c4.kind, ChangeKind::Delete);
        // f2 的墓碑最终落在 seq 4：它更早的 Upsert(seq 2) 被覆盖，不再单独出现
        let since: Vec<i64> = m.changes_since(1).iter().map(|c| c.seq).collect();
        assert_eq!(since, vec![3, 4]);
        assert_eq!(m.changes_since(4).len(), 0);
        assert!(m.changes_since(0).iter().any(|c| c.file_id == "f2" && c.kind == ChangeKind::Delete));
        assert_eq!(m.rel_of("f1").as_deref(), Some("dir/a.md"));
        assert_eq!(m.rel_of("f2"), None);
        assert_eq!(m.live().count(), 1);
    }

    #[test]
    fn descendants_finds_only_children_of_dir() {
        let mut m = Manifest::new("ws");
        m.record_upsert("d1", "", "工作", FileKind::Dir, 0, "", 1, 1, "d");
        m.record_upsert("f1", "工作", "a.md", FileKind::File, 1, "h", 1, 1, "d");
        m.record_upsert("d2", "工作", "子", FileKind::Dir, 0, "", 1, 1, "d");
        m.record_upsert("f2", "工作/子", "b.md", FileKind::File, 1, "h", 1, 1, "d");
        m.record_upsert("f3", "工作2", "c.md", FileKind::File, 1, "h", 1, 1, "d");
        let mut d = m.descendants("工作");
        d.sort();
        assert_eq!(d, vec!["d2", "f1", "f2"]);
    }

    #[test]
    fn manifest_json_roundtrip() {
        let mut m = Manifest::new("ws-1");
        sample_change(&mut m);
        let bytes = encode_manifest(&m).unwrap();
        let back: Manifest = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(back, m);
    }
}
