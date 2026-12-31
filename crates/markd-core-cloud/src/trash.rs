//! 云盘回收站：删除前把条目（含目录树）快照到本地 `~/.markd/cloud/trash/`，
//! 支持列表、恢复（冲突时自动改名）与彻底删除。
//!
//! 回收站独立于具体 provider，因此官方云盘与自定义云盘都能使用；自定义云盘在
//! `ProviderBackend::delete` 里还会额外保留一份远端 `.markd/trash` 备份。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::backend::{CloudBackend, UploadRequest};
use crate::error::{CloudError, Result};
use crate::model::{join_rel, parent_rel, split_rel, CloudFileMeta};
use crate::paths::{now_ms, safe_local_join, CloudPaths};

/// 默认保留天数。
pub const TRASH_RETENTION_DAYS: i64 = 30;
pub const MS_PER_DAY: i64 = 24 * 60 * 60 * 1000;

/// 回收站列表展示条目。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashEntry {
    pub provider_id: String,
    pub file_id: String,
    pub parent: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub deleted_at_ms: i64,
    pub expires_at_ms: i64,
    /// 目录删除时包含的文件数量（单文件为 1）。
    pub item_count: usize,
}

impl TrashEntry {
    pub fn rel_path(&self) -> String {
        join_rel(&self.parent, &self.name)
    }

    pub fn remaining_days(&self, now: i64) -> i64 {
        let ms = self.expires_at_ms - now;
        if ms <= 0 {
            0
        } else {
            (ms + MS_PER_DAY - 1) / MS_PER_DAY
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct TrashManifest {
    entry: TrashEntry,
    /// 根条目 + 目录删除时的全部子孙元数据，按逻辑路径保存。
    items: Vec<CloudFileMeta>,
}

fn safe_seg(s: &str) -> String {
    crate::model::sanitize_component(s)
}

fn trash_root(paths: &CloudPaths) -> PathBuf {
    paths.root().join("trash")
}

pub fn entry_dir(paths: &CloudPaths, provider_id: &str, file_id: &str) -> PathBuf {
    trash_root(paths)
        .join(safe_seg(provider_id))
        .join(safe_seg(file_id))
}

fn read_manifest(dir: &Path) -> Result<Option<TrashManifest>> {
    let path = dir.join("meta.json");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let m = serde_json::from_str(&text)?;
    Ok(Some(m))
}

/// 把即将删除的条目（目录递归）备份到本地回收站。
pub fn backup_entry(
    backend: &dyn CloudBackend,
    paths: &CloudPaths,
    provider_id: &str,
    meta: &CloudFileMeta,
    deleted_at_ms: i64,
) -> Result<TrashEntry> {
    let dir = entry_dir(paths, provider_id, &meta.file_id);
    if dir.exists() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    std::fs::create_dir_all(dir.join("data"))?;

    let mut items: Vec<CloudFileMeta> = vec![meta.clone()];
    if meta.is_dir() {
        let prefix = format!("{}/", meta.rel_path());
        let list = backend.list(&meta.rel_path(), true)?;
        for e in list {
            if e.deleted || e.file_id == meta.file_id {
                continue;
            }
            if e.rel_path().starts_with(&prefix) {
                items.push(e);
            }
        }
    }
    items.sort_by_key(|m| m.rel_path().matches('/').count());

    let mut file_count = 0usize;
    for item in &items {
        if item.is_dir() {
            continue;
        }
        let data = backend.read(&item.file_id)?;
        let target = safe_local_join(&dir.join("data"), &item.rel_path())?;
        if let Some(p) = target.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(&target, data)?;
        file_count += 1;
    }

    let entry = TrashEntry {
        provider_id: provider_id.to_string(),
        file_id: meta.file_id.clone(),
        parent: meta.parent.clone(),
        name: meta.name.clone(),
        is_dir: meta.is_dir(),
        size: if meta.is_dir() { 0 } else { meta.size },
        deleted_at_ms,
        expires_at_ms: deleted_at_ms + TRASH_RETENTION_DAYS * MS_PER_DAY,
        item_count: if meta.is_dir() { file_count } else { 1 },
    };
    let manifest = TrashManifest {
        entry: entry.clone(),
        items,
    };
    let tmp = dir.join("meta.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&manifest)?)?;
    std::fs::rename(tmp, dir.join("meta.json"))?;
    Ok(entry)
}

/// 扫描某个 provider 的回收站条目（不自动清理过期条目）。
pub fn list_trash(paths: &CloudPaths, provider_id: &str) -> Vec<TrashEntry> {
    let root = trash_root(paths).join(safe_seg(provider_id));
    let Ok(rd) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in rd.flatten() {
        if !e.path().is_dir() {
            continue;
        }
        if let Ok(Some(m)) = read_manifest(&e.path()) {
            if m.entry.provider_id == provider_id {
                out.push(m.entry);
            }
        }
    }
    out.sort_by(|a, b| b.deleted_at_ms.cmp(&a.deleted_at_ms));
    out
}

/// 彻底删除某个回收站条目（删除本地快照）。
pub fn purge_entry(paths: &CloudPaths, provider_id: &str, file_id: &str) -> Result<()> {
    let dir = entry_dir(paths, provider_id, file_id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    Ok(())
}

/// 清空某个 provider 的回收站。
pub fn empty_trash(paths: &CloudPaths, provider_id: &str) -> Result<usize> {
    let entries = list_trash(paths, provider_id);
    let mut n = 0;
    for e in entries {
        if purge_entry(paths, provider_id, &e.file_id).is_ok() {
            n += 1;
        }
    }
    Ok(n)
}

/// 清理过期条目，返回清理数量。
pub fn expire_trash(paths: &CloudPaths, provider_id: &str, now: i64) -> usize {
    let entries = list_trash(paths, provider_id);
    let mut n = 0;
    for e in entries {
        if e.expires_at_ms <= now && purge_entry(paths, provider_id, &e.file_id).is_ok() {
            n += 1;
        }
    }
    n
}

/// 确保 `parent` 目录链存在；返回实际存在的父目录路径。
fn ensure_dir_chain(backend: &dyn CloudBackend, parent: &str) -> Result<()> {
    let parent = parent.trim_matches('/');
    if parent.is_empty() {
        return Ok(());
    }
    let mut cur = String::new();
    for seg in parent.split('/') {
        if seg.is_empty() {
            continue;
        }
        let next = join_rel(&cur, seg);
        match backend.find_by_rel(&next)? {
            Some(m) if m.is_dir() && !m.deleted => {}
            Some(_) => {
                return Err(CloudError::AlreadyExists(format!(
                    "恢复路径上的「{next}」不是文件夹"
                )));
            }
            None => {
                backend.mkdir(&cur, seg)?;
            }
        }
        cur = next;
    }
    Ok(())
}

fn unique_name(backend: &dyn CloudBackend, parent: &str, name: &str) -> Result<String> {
    if backend
        .find_by_rel(&join_rel(parent, name))?
        .is_none_or(|m| m.deleted)
    {
        return Ok(name.to_string());
    }
    let (stem, ext) = split_extension(name);
    for i in 1..=9999 {
        let cand = if ext.is_empty() {
            format!("{stem} (已恢复 {i})")
        } else {
            format!("{stem} (已恢复 {i}){ext}")
        };
        if backend
            .find_by_rel(&join_rel(parent, &cand))?
            .is_none_or(|m| m.deleted)
        {
            return Ok(cand);
        }
    }
    Err(CloudError::AlreadyExists(format!(
        "无法为 {name} 生成不冲突的恢复文件名"
    )))
}

fn split_extension(name: &str) -> (&str, &str) {
    match name.rsplit_once('.') {
        Some((s, _e)) if !s.is_empty() => (s, &name[s.len()..]),
        _ => (name, ""),
    }
}

/// 从本地回收站恢复条目。返回本次恢复创建/写入的云端元数据（根条目在前）。
pub fn restore_entry(
    backend: &dyn CloudBackend,
    paths: &CloudPaths,
    provider_id: &str,
    file_id: &str,
) -> Result<Vec<CloudFileMeta>> {
    let dir = entry_dir(paths, provider_id, file_id);
    let manifest = read_manifest(&dir)?
        .ok_or_else(|| CloudError::NotFound(format!("回收站中找不到条目 {file_id}")))?;
    let entry = &manifest.entry;
    ensure_dir_chain(backend, &entry.parent)?;
    let restored = if entry.is_dir {
        restore_directory(backend, &dir, &manifest)?
    } else {
        restore_single_file(backend, &dir, &manifest)?
    };
    let _ = std::fs::remove_dir_all(&dir);
    Ok(restored)
}

fn restore_single_file(
    backend: &dyn CloudBackend,
    dir: &Path,
    manifest: &TrashManifest,
) -> Result<Vec<CloudFileMeta>> {
    let entry = &manifest.entry;
    let src = safe_local_join(&dir.join("data"), &entry.rel_path())?;
    let data = std::fs::read(&src)
        .map_err(|e| CloudError::Io(format!("读取回收站文件失败：{e}")))?;
    let name = unique_name(backend, &entry.parent, &entry.name)?;
    let outcome = backend.upload(UploadRequest::new_file(
        &entry.parent,
        &name,
        data,
        "restore",
    ))?;
    Ok(vec![outcome.meta])
}

fn restore_directory(
    backend: &dyn CloudBackend,
    dir: &Path,
    manifest: &TrashManifest,
) -> Result<Vec<CloudFileMeta>> {
    let entry = &manifest.entry;
    let old_root = entry.rel_path();
    let old_prefix = format!("{old_root}/");
    let root_name = unique_name(backend, &entry.parent, &entry.name)?;
    let root_meta = backend.mkdir(&entry.parent, &root_name)?;
    let new_root = join_rel(&entry.parent, &root_name);
    let mut out = vec![root_meta];

    // 先按层级重建目录，再恢复文件。
    let mut dirs: Vec<&CloudFileMeta> = manifest
        .items
        .iter()
        .filter(|m| m.is_dir() && m.file_id != entry.file_id)
        .collect();
    dirs.sort_by_key(|m| m.rel_path().matches('/').count());
    for d in dirs {
        let rel = d.rel_path();
        let Some(sub) = rel.strip_prefix(&old_prefix) else {
            continue;
        };
        if sub.is_empty() {
            continue;
        }
        let (sub_parent, sub_name) = split_rel(sub);
        let target_parent = join_rel(&new_root, &sub_parent);
        ensure_dir_chain(backend, &target_parent)?;
        if backend
            .find_by_rel(&join_rel(&target_parent, &sub_name))?
            .is_none_or(|m| m.deleted)
        {
            out.push(backend.mkdir(&target_parent, &sub_name)?);
        }
    }

    let mut files: Vec<&CloudFileMeta> = manifest
        .items
        .iter()
        .filter(|m| !m.is_dir())
        .collect();
    files.sort_by_key(|m| m.rel_path().matches('/').count());
    for f in files {
        let old_rel = f.rel_path();
        let Some(sub) = old_rel.strip_prefix(&old_prefix) else {
            continue;
        };
        let src = safe_local_join(&dir.join("data"), &old_rel)?;
        let data = std::fs::read(&src)
            .map_err(|e| CloudError::Io(format!("读取回收站文件失败：{e}")))?;
        let (sub_parent, sub_name) = split_rel(sub);
        let target_parent = if sub_parent.is_empty() {
            new_root.clone()
        } else {
            join_rel(&new_root, &sub_parent)
        };
        ensure_dir_chain(backend, &target_parent)?;
        let name = unique_name(backend, &target_parent, &sub_name)?;
        let outcome = backend.upload(UploadRequest::new_file(
            &target_parent,
            &name,
            data,
            "restore",
        ))?;
        out.push(outcome.meta);
    }
    Ok(out)
}

/// 供后台线程调用：自动清理所有已知 provider 的过期条目。
pub fn expire_all(paths: &CloudPaths) -> usize {
    let root = trash_root(paths);
    let Ok(rd) = std::fs::read_dir(&root) else {
        return 0;
    };
    let now = now_ms();
    let mut n = 0;
    for e in rd.flatten() {
        if !e.path().is_dir() {
            continue;
        }
        if let Ok(rd2) = std::fs::read_dir(e.path()) {
            for sub in rd2.flatten() {
                if let Ok(Some(m)) = read_manifest(&sub.path()) {
                    if m.entry.expires_at_ms <= now {
                        if std::fs::remove_dir_all(sub.path()).is_ok() {
                            n += 1;
                        }
                    }
                }
            }
        }
    }
    n
}

/// 删除条目的逻辑路径是否位于另一个目录内（防止目录移动到自身）。
pub fn is_same_or_descendant(rel: &str, ancestor: &str) -> bool {
    let rel = rel.trim_matches('/');
    let ancestor = ancestor.trim_matches('/');
    if ancestor.is_empty() {
        return false;
    }
    rel == ancestor || rel.starts_with(&format!("{ancestor}/"))
}

pub fn restored_parent_or_original(meta: &CloudFileMeta) -> String {
    parent_rel(&meta.rel_path())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trash_entry_expiry_and_remaining_days() {
        let e = TrashEntry {
            provider_id: "official".into(),
            file_id: "f1".into(),
            parent: "文档".into(),
            name: "周报.md".into(),
            is_dir: false,
            size: 12,
            deleted_at_ms: 1_000,
            expires_at_ms: 1_000 + 30 * MS_PER_DAY,
            item_count: 1,
        };
        assert_eq!(e.rel_path(), "文档/周报.md");
        assert_eq!(e.remaining_days(1_000), 30);
        assert_eq!(e.remaining_days(e.expires_at_ms), 0);
    }

    #[test]
    fn descendant_guard() {
        assert!(is_same_or_descendant("a/b/c", "a/b"));
        assert!(is_same_or_descendant("a/b", "a/b"));
        assert!(!is_same_or_descendant("a/bc", "a/b"));
    }

    #[test]
    fn split_extension_keeps_dot() {
        assert_eq!(split_extension("周报.md"), ("周报", ".md"));
        assert_eq!(split_extension("README"), ("README", ""));
    }
}
