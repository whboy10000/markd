//! 自定义云盘后端：在任意 [`StorageProvider`]（本地目录 / WebDAV / S3 / SFTP）之上实现
//! [`CloudBackend`] 语义。
//!
//! 存储布局（全部位于用户云目录内）：
//! - `notes/<逻辑路径>`：文档明文（用户在云盘网页/文件管理器里可以直接看到）；
//! - `.markd/manifest.json`：条目清单（`file_id / rev / hash / seq`），CAS 并发更新；
//! - `.markd/versions/<file_id>/<rev>.md`：历史版本（保留最近 [`VERSIONS_KEEP`] 个）；
//! - `.markd/trash/<ts>-<file_id>-<name>`：删除时留的回收副本（best-effort）。

use std::sync::Mutex;

use crate::backend::{ChangesPage, CloudBackend, UploadOutcome, UploadRequest};
use crate::error::{CloudError, Result};
use crate::manifest::{mutate_manifest, Manifest};
use crate::model::{
    join_rel, normalize_rel, split_rel, validate_name, CloudFileMeta, FileKind, Quota,
    WorkspaceInfo, WorkspaceState, NOTES_DIR,
};
use crate::paths::now_ms;
use crate::provider::{Caps, StorageProvider, WriteCond};
use crate::workspace;

/// 每个文件保留的历史版本数。
pub const VERSIONS_KEEP: usize = 10;

pub struct ProviderBackend {
    provider_id: String,
    kind_tag: &'static str,
    provider: Box<dyn StorageProvider>,
    ws_cache: Mutex<Option<WorkspaceInfo>>,
}

impl ProviderBackend {
    pub fn new(provider_id: impl Into<String>, provider: Box<dyn StorageProvider>) -> Self {
        let kind_tag = provider.kind_tag();
        Self {
            provider_id: provider_id.into(),
            kind_tag,
            provider,
            ws_cache: Mutex::new(None),
        }
    }

    /// 底层原始存储（连接测试、诊断用）。
    pub fn provider(&self) -> &dyn StorageProvider {
        &*self.provider
    }

    fn ws(&self) -> Result<WorkspaceInfo> {
        if let Ok(g) = self.ws_cache.lock() {
            if let Some(w) = g.as_ref() {
                return Ok(w.clone());
            }
        }
        match workspace::inspect_workspace(&*self.provider)? {
            WorkspaceState::Ready(info) => {
                if let Ok(mut g) = self.ws_cache.lock() {
                    *g = Some(info.clone());
                }
                Ok(info)
            }
            WorkspaceState::OccupiedByOther { existing_account } => Err(CloudError::WorkspaceOccupied {
                existing_account,
                current_account: String::new(),
            }),
            WorkspaceState::Corrupted(m) => Err(CloudError::Json(m)),
            WorkspaceState::NotInitialized => Err(CloudError::NotInitialized),
        }
    }

    fn load_manifest(&self) -> Result<Manifest> {
        self.ws()?;
        Ok(crate::manifest::load_manifest(&*self.provider)?
            .map(|rm| rm.manifest)
            .unwrap_or_else(|| Manifest::new("")))
    }

    fn with_manifest<T>(&self, mut f: impl FnMut(&mut Manifest) -> Result<T>) -> Result<T> {
        let wsid = self.ws().map(|w| w.workspace_id).unwrap_or_default();
        let (out, _) = mutate_manifest(&*self.provider, |m| {
            if m.workspace_id.is_empty() && !wsid.is_empty() {
                m.workspace_id = wsid.clone();
            }
            f(m)
        })?;
        Ok(out)
    }

    /// 文档明文在存储里的相对路径：`notes/<逻辑路径>`。
    fn notes_path(rel: &str) -> String {
        format!("{NOTES_DIR}/{rel}")
    }

    fn version_path(file_id: &str, rev: i64) -> String {
        format!(".markd/versions/{file_id}/{rev}.md")
    }

    fn trash_path(ts: i64, file_id: &str, name: &str) -> String {
        format!(".markd/trash/{ts}-{file_id}-{}", crate::model::sanitize_component(name))
    }

    fn save_version(&self, file_id: &str, rev: i64, data: &[u8]) {
        let path = Self::version_path(file_id, rev);
        if self.provider.put(&path, data, WriteCond::None).is_err() {
            return;
        }
        // 只保留最近 VERSIONS_KEEP 个版本
        let dir = format!(".markd/versions/{file_id}");
        if let Ok(entries) = self.provider.list(&dir, false) {
            let mut revs: Vec<(i64, String)> = entries
                .iter()
                .filter(|e| !e.is_dir)
                .filter_map(|e| {
                    let name = e.rel.rsplit('/').next().unwrap_or("");
                    name.strip_suffix(".md")
                        .and_then(|s| s.parse::<i64>().ok())
                        .map(|r| (r, e.rel.clone()))
                })
                .collect();
            revs.sort_by(|a, b| b.0.cmp(&a.0));
            for (_, p) in revs.into_iter().skip(VERSIONS_KEEP) {
                let _ = self.provider.delete(&p);
            }
        }
    }

    fn set_cached_ws(&self, info: &WorkspaceInfo) {
        if let Ok(mut g) = self.ws_cache.lock() {
            *g = Some(info.clone());
        }
    }

    /// 校验 `parent` 目录存在（且是目录）；根目录 `""` 永远合法。
    fn ensure_parent_dir(&self, m: &Manifest, parent: &str) -> Result<()> {
        if parent.is_empty() {
            return Ok(());
        }
        for (_, e) in m.live() {
            if e.is_dir() && e.rel_path() == parent {
                return Ok(());
            }
        }
        Err(CloudError::NotFound(format!("父目录不存在：{parent}")))
    }
}

impl CloudBackend for ProviderBackend {
    fn provider_id(&self) -> &str {
        &self.provider_id
    }

    fn kind_tag(&self) -> &'static str {
        self.kind_tag
    }

    fn caps(&self) -> Caps {
        self.provider.caps()
    }

    fn workspace(&self) -> Result<WorkspaceState> {
        workspace::inspect_workspace(&*self.provider)
    }

    fn init_workspace(&self, account_id: &str, device_name: &str) -> Result<WorkspaceInfo> {
        let info = workspace::init_workspace(&*self.provider, account_id, device_name)?;
        self.set_cached_ws(&info);
        Ok(info)
    }

    fn list(&self, prefix: &str, recursive: bool) -> Result<Vec<CloudFileMeta>> {
        let m = self.load_manifest()?;
        let prefix = normalize_rel(prefix)?;
        let mut out: Vec<CloudFileMeta> = m
            .live()
            .filter(|(_, e)| {
                let rel = e.rel_path();
                if prefix.is_empty() {
                    recursive || !rel.contains('/')
                } else if recursive {
                    rel == prefix || rel.starts_with(&format!("{prefix}/"))
                } else {
                    e.parent == prefix
                }
            })
            .map(|(id, e)| e.to_meta(id))
            .collect();
        out.sort_by(|a, b| a.rel_path().cmp(&b.rel_path()));
        Ok(out)
    }

    fn stat(&self, file_id: &str) -> Result<Option<CloudFileMeta>> {
        let m = self.load_manifest()?;
        Ok(m.files.get(file_id).filter(|e| !e.deleted).map(|e| e.to_meta(file_id)))
    }

    fn find_by_rel(&self, rel: &str) -> Result<Option<CloudFileMeta>> {
        let rel = normalize_rel(rel)?;
        if rel.is_empty() {
            return Ok(None);
        }
        let (parent, name) = split_rel(&rel);
        let m = self.load_manifest()?;
        Ok(m.find_live_by_rel(&parent, &name).map(|(id, e)| e.to_meta(&id)))
    }

    fn read(&self, file_id: &str) -> Result<Vec<u8>> {
        let meta = self.stat(file_id)?.ok_or_else(|| CloudError::NotFound(file_id.to_string()))?;
        if meta.is_dir() {
            return Err(CloudError::InvalidPath(format!("{} 是目录", meta.rel_path())));
        }
        self.provider.get(&Self::notes_path(&meta.rel_path()))
    }

    fn read_range(&self, file_id: &str, start: u64, end_inclusive: Option<u64>) -> Result<(Vec<u8>, Option<u64>)> {
        let meta = self.stat(file_id)?.ok_or_else(|| CloudError::NotFound(file_id.to_string()))?;
        if meta.is_dir() {
            return Err(CloudError::InvalidPath(format!("{} 是目录", meta.rel_path())));
        }
        self.provider.get_range(&Self::notes_path(&meta.rel_path()), start, end_inclusive)
    }

    fn upload(&self, req: UploadRequest) -> Result<UploadOutcome> {
        let _ws = self.ws()?;
        let hash = req.hash();
        let size = req.data.len() as u64;
        let m = self.load_manifest()?;

        let parent = normalize_rel(&req.parent)?;
        let (file_id, old_entry, creating) = match &req.file_id {
            Some(id) => {
                let e = m
                    .files
                    .get(id)
                    .filter(|e| !e.deleted)
                    .ok_or_else(|| CloudError::NotFound(id.clone()))?
                    .clone();
                if e.is_dir() {
                    return Err(CloudError::InvalidPath(format!("{} 是目录，不能写入内容", e.rel_path())));
                }
                if let Some(base) = req.base_rev {
                    if e.rev != base {
                        return Err(CloudError::Conflict {
                            head_rev: e.rev,
                            head_hash: e.hash.clone(),
                            updated_at_ms: e.updated_at_ms,
                        });
                    }
                }
                if e.hash == hash && e.size == size {
                    return Ok(UploadOutcome {
                        meta: e.to_meta(id),
                        deduplicated: true,
                    });
                }
                (id.clone(), Some(e), false)
            }
            None => {
                validate_name(&req.name)?;
                self.ensure_parent_dir(&m, &parent)?;
                let rel = join_rel(&parent, &req.name);
                if let Some((eid, _)) = m.find_live_by_rel(&parent, &req.name) {
                    return Err(CloudError::AlreadyExists(format!("{rel}（{eid}）")));
                }
                (uuid::Uuid::new_v4().to_string(), None, true)
            }
        };

        let rel = match &old_entry {
            Some(e) => e.rel_path(),
            None => join_rel(&parent, &req.name),
        };
        let target = Self::notes_path(&rel);

        // 先写临时对象再改名：避免写一半被别的设备读到截断内容
        let tmp = format!("notes/.tmp-{}-{}", file_id, crate::model::sanitize_component(&req.device_id));
        self.provider.put(&tmp, &req.data, WriteCond::None)?;
        if let Some((pdir, _)) = target.rsplit_once('/') {
            if let Err(e) = self.provider.mkdir(pdir) {
                let _ = self.provider.delete(&tmp);
                return Err(e);
            }
        }
        if let Err(e) = self.provider.rename(&tmp, &target) {
            let _ = self.provider.delete(&tmp);
            return Err(e);
        }

        let now = now_ms();
        let res: Result<CloudFileMeta> = self.with_manifest(|mm| {
            if creating {
                // 重新确认没有同名
                if let Some((eid, _)) = mm.find_live_by_rel(&parent, &req.name) {
                    return Err(CloudError::AlreadyExists(format!("{rel}（{eid}）")));
                }
                let meta = CloudFileMeta {
                    file_id: file_id.clone(),
                    parent: parent.clone(),
                    name: req.name.clone(),
                    size,
                    hash: hash.clone(),
                    rev: 1,
                    updated_at_ms: now,
                    deleted: false,
                    kind: FileKind::File,
                };
                mm.record_upsert(&file_id, &parent, &req.name, FileKind::File, size, &hash, 1, now, &req.device_id);
                Ok(meta)
            } else {
                let e = mm
                    .files
                    .get(&file_id)
                    .filter(|e| !e.deleted)
                    .cloned()
                    .ok_or_else(|| CloudError::NotFound(file_id.clone()))?;
                if let Some(base) = req.base_rev {
                    if e.rev != base && e.hash != hash {
                        return Err(CloudError::Conflict {
                            head_rev: e.rev,
                            head_hash: e.hash.clone(),
                            updated_at_ms: e.updated_at_ms,
                        });
                    }
                }
                if e.hash == hash && e.size == size {
                    return Ok(e.to_meta(&file_id));
                }
                let rev = e.rev + 1;
                mm.record_upsert(&file_id, &e.parent, &e.name, FileKind::File, size, &hash, rev, now, &req.device_id);
                Ok(CloudFileMeta {
                    file_id: file_id.clone(),
                    parent: e.parent,
                    name: e.name,
                    size,
                    hash: hash.clone(),
                    rev,
                    updated_at_ms: now,
                    deleted: false,
                    kind: FileKind::File,
                })
            }
        });
        let meta = res?;
        self.save_version(&file_id, meta.rev, &req.data);
        Ok(UploadOutcome {
            meta,
            deduplicated: false,
        })
    }

    fn mkdir(&self, parent: &str, name: &str) -> Result<CloudFileMeta> {
        let _ws = self.ws()?;
        let parent = normalize_rel(parent)?;
        validate_name(name)?;
        let rel = join_rel(&parent, name);
        let file_id = uuid::Uuid::new_v4().to_string();
        let now = now_ms();
        let meta = self.with_manifest(|m| {
            self.ensure_parent_dir(m, &parent)?;
            if let Some((eid, _)) = m.find_live_by_rel(&parent, name) {
                return Err(CloudError::AlreadyExists(format!("{rel}（{eid}）")));
            }
            m.record_upsert(&file_id, &parent, name, FileKind::Dir, 0, "", 1, now, "");
            Ok(CloudFileMeta {
                file_id: file_id.clone(),
                parent: parent.clone(),
                name: name.to_string(),
                size: 0,
                hash: String::new(),
                rev: 1,
                updated_at_ms: now,
                deleted: false,
                kind: FileKind::Dir,
            })
        })?;
        let _ = self.provider.mkdir(&Self::notes_path(&rel));
        Ok(meta)
    }

    fn rename(&self, file_id: &str, new_parent: &str, new_name: &str) -> Result<CloudFileMeta> {
        let _ws = self.ws()?;
        let new_parent = normalize_rel(new_parent)?;
        validate_name(new_name)?;
        let m = self.load_manifest()?;
        let entry = m
            .files
            .get(file_id)
            .filter(|e| !e.deleted)
            .cloned()
            .ok_or_else(|| CloudError::NotFound(file_id.to_string()))?;
        if entry.parent == new_parent && entry.name == new_name {
            return Ok(entry.to_meta(file_id));
        }
        self.ensure_parent_dir(&m, &new_parent)?;
        let old_rel = entry.rel_path();
        let new_rel = join_rel(&new_parent, new_name);
        if let Some((eid, _)) = m.find_live_by_rel(&new_parent, new_name) {
            if eid != file_id {
                return Err(CloudError::AlreadyExists(format!("{new_rel}（{eid}）")));
            }
        }

        // 需要搬家的条目：文件本身；目录则连同全部子孙
        let mut moves: Vec<(String, String, String, String)> = Vec::new(); // (id, old_rel, new_rel, new_parent)
        let mut ids: Vec<String> = Vec::new();
        if entry.is_dir() {
            ids.push(file_id.to_string());
            ids.extend(m.descendants(&old_rel));
        } else {
            ids.push(file_id.to_string());
        }
        for id in &ids {
            let e = match m.files.get(id) {
                Some(e) => e,
                None => continue,
            };
            let r = e.rel_path();
            let mapped = if *id == file_id {
                new_rel.clone()
            } else {
                let suffix = r.strip_prefix(&format!("{old_rel}/")).unwrap_or("");
                if suffix.is_empty() {
                    new_rel.clone()
                } else {
                    format!("{new_rel}/{suffix}")
                }
            };
            let (np, _nn) = split_rel(&mapped);
            moves.push((id.clone(), r, mapped, np));
        }

        // 物理搬家（先做；失败则把已搬的回滚）
        let mut moved: Vec<(String, String)> = Vec::new();
        for (_, old_p, new_p, _) in &moves {
            let from = Self::notes_path(old_p);
            let to = Self::notes_path(new_p);
            match self.provider.rename(&from, &to) {
                Ok(()) => moved.push((from, to)),
                Err(e) => {
                    // 目录本身可能在存储里没有物理对象：父目录存在且报 NotFound 时忽略
                    if !entry.is_dir() {
                        for (f, t) in moved.iter().rev() {
                            let _ = self.provider.rename(t, f);
                        }
                        return Err(e);
                    }
                }
            }
        }

        let now = now_ms();
        let res = self.with_manifest(|mm| {
            // 重新检查目标冲突
            if let Some((eid, _)) = mm.find_live_by_rel(&new_parent, new_name) {
                if eid != file_id {
                    return Err(CloudError::AlreadyExists(new_rel.clone()));
                }
            }
            let mut out_meta: Option<CloudFileMeta> = None;
            for (id, _, mapped, np) in &moves {
                let (_, nn) = split_rel(mapped);
                let cur = match mm.files.get(id) {
                    Some(e) if !e.deleted => e.clone(),
                    _ => continue,
                };
                let rev = cur.rev + 1;
                mm.record_move(id, np, &nn, rev, now, "");
                if *id == file_id {
                    out_meta = Some(CloudFileMeta {
                        file_id: id.clone(),
                        parent: np.clone(),
                        name: nn,
                        size: cur.size,
                        hash: cur.hash.clone(),
                        rev,
                        updated_at_ms: now,
                        deleted: false,
                        kind: cur.kind,
                    });
                }
            }
            out_meta.ok_or_else(|| CloudError::NotFound(file_id.to_string()))
        });
        match res {
            Ok(meta) => Ok(meta),
            Err(e) => {
                for (f, t) in moved.iter().rev() {
                    let _ = self.provider.rename(t, f);
                }
                Err(e)
            }
        }
    }

    fn delete(&self, file_id: &str) -> Result<()> {
        let _ws = self.ws()?;
        let m = self.load_manifest()?;
        let entry = match m.files.get(file_id).filter(|e| !e.deleted) {
            Some(e) => e.clone(),
            None => return Ok(()),
        };
        let rel = entry.rel_path();
        let mut ids = vec![file_id.to_string()];
        if entry.is_dir() {
            ids.extend(m.descendants(&rel));
        }
        // 先留回收副本再删物理文件（best-effort）
        let now = now_ms();
        for id in &ids {
            let e = match m.files.get(id) {
                Some(e) if !e.deleted => e,
                _ => continue,
            };
            let p = Self::notes_path(&e.rel_path());
            if !e.is_dir() {
                if let Ok(data) = self.provider.get(&p) {
                    let _ = self.provider.put(&Self::trash_path(now, id, &e.name), &data, WriteCond::None);
                }
            }
            let _ = self.provider.delete(&p);
        }
        self.with_manifest(|mm| {
            for id in ids.iter().rev() {
                if let Some(e) = mm.files.get(id).filter(|e| !e.deleted).cloned() {
                    mm.record_delete(id, e.rev + 1, now, "");
                }
            }
            Ok(())
        })?;
        Ok(())
    }

    fn changes(&self, since: i64, _wait_secs: u64) -> Result<ChangesPage> {
        let m = self.load_manifest()?;
        let changes = m.changes_since(since);
        let cursor = changes.last().map(|c| c.seq).unwrap_or(since);
        Ok(ChangesPage {
            changes,
            cursor,
            has_more: false,
        })
    }

    fn usage(&self) -> Result<Quota> {
        let m = self.load_manifest()?;
        let mut q = Quota::default();
        for (_, e) in m.live() {
            if !e.is_dir() {
                q.bytes_used += e.size;
                q.file_count += 1;
            }
        }
        Ok(q)
    }

    fn read_version(&self, file_id: &str, rev: i64) -> Result<Vec<u8>> {
        self.provider
            .get(&Self::version_path(file_id, rev))
            .map_err(|_| CloudError::NotFound(format!("{file_id}@{rev}")))
    }

    fn list_versions(&self, file_id: &str) -> Result<Vec<crate::model::VersionEntry>> {
        let dir = format!(".markd/versions/{file_id}");
        let entries = match self.provider.list(&dir, false) {
            Ok(e) => e,
            // 目录不存在 = 还没有任何历史版本
            Err(_) => return Ok(Vec::new()),
        };
        let mut out: Vec<crate::model::VersionEntry> = entries
            .into_iter()
            .filter(|e| !e.is_dir)
            .filter_map(|e| {
                let name = e.rel.rsplit('/').next().unwrap_or("");
                let rev = name.strip_suffix(".md")?.parse::<i64>().ok()?;
                Some(crate::model::VersionEntry {
                    rev,
                    size: e.size,
                    updated_at_ms: e.modified_ms.unwrap_or(0),
                })
            })
            .collect();
        out.sort_by(|a, b| b.rev.cmp(&a.rev));
        Ok(out)
    }
}
