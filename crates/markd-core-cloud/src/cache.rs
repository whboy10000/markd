//! 本地工作副本缓存：统计占用、按上限清理（保留未上传修改）、一键清空。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{CloudError, Result};
use crate::index::Index;
use crate::paths::CloudPaths;

/// 缓存占用统计。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheStats {
    pub files: u64,
    pub bytes: u64,
    pub root: PathBuf,
}

/// 统计 `files/<provider_id>/` 下的文件数与字节数。
pub fn stats(paths: &CloudPaths) -> CacheStats {
    let root = paths.files_dir();
    let mut out = CacheStats {
        root: root.clone(),
        ..Default::default()
    };
    fn walk(dir: &std::path::Path, files: &mut u64, bytes: &mut u64) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(md) = e.metadata() else { continue };
            if md.is_dir() {
                walk(&p, files, bytes);
            } else if !p.extension().is_some_and(|x| x == "part") {
                *files += 1;
                *bytes += md.len();
            }
        }
    }
    walk(&root, &mut out.files, &mut out.bytes);
    out
}

/// 清理缓存。
///
/// - `keep_dirty=true`：保留 `index` 里标记为 `dirty` 的文件（未上传的本地修改不能删）；
/// - 其余工作副本、临时文件全部删除，并把索引里的本地哈希清空（下次打开会重新拉取）。
pub fn clear(paths: &CloudPaths, index: &Index, provider_id: &str, keep_dirty: bool) -> Result<(u64, u64)> {
    let dirty_ids: std::collections::HashSet<String> = if keep_dirty {
        index
            .dirty_files(provider_id)?
            .into_iter()
            .map(|e| e.file_id)
            .collect()
    } else {
        Default::default()
    };
    let mut removed_files = 0u64;
    let mut removed_bytes = 0u64;

    let provider_dir = paths.files_dir().join(provider_id);
    if provider_dir.exists() {
        for entry in std::fs::read_dir(&provider_dir)?.flatten() {
            let dir = entry.path();
            let file_id = entry.file_name().to_string_lossy().to_string();
            let keep = dirty_ids.contains(&file_id);
            if keep {
                continue;
            }
            let size: u64 = walk_size(&dir);
            let n = walk_count(&dir);
            if dir.is_dir() {
                std::fs::remove_dir_all(&dir)?;
            } else {
                std::fs::remove_file(&dir)?;
            }
            removed_files += n;
            removed_bytes += size;
        }
    }
    // 临时分片都属于可再生数据
    let tmp = paths.tmp_dir().join(format!("{provider_id}__"));
    if let Ok(rd) = std::fs::read_dir(paths.tmp_dir()) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with(&format!("{provider_id}__")) && name.ends_with(".part") {
                let md = e.metadata().ok();
                let _ = std::fs::remove_file(e.path());
                removed_bytes += md.map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    let _ = tmp;
    if keep_dirty {
        // 只清除没有被保留的那些条目的本地状态
        let all = index.all(provider_id)?;
        for e in all {
            if !dirty_ids.contains(&e.file_id) && !e.local_hash.is_empty() {
                index.set_local_state(provider_id, &e.file_id, "", 0, false)?;
            }
        }
    } else {
        index.clear_local(provider_id)?;
    }
    Ok((removed_files, removed_bytes))
}

fn walk_size(p: &std::path::Path) -> u64 {
    let Ok(md) = std::fs::metadata(p) else { return 0 };
    if md.is_file() {
        return md.len();
    }
    let mut sum = 0;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            sum += walk_size(&e.path());
        }
    }
    sum
}

fn walk_count(p: &std::path::Path) -> u64 {
    let Ok(md) = std::fs::metadata(p) else { return 0 };
    if md.is_file() {
        return 1;
    }
    let mut n = 0;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            n += walk_count(&e.path());
        }
    }
    n
}

/// 清理不存在于 `alive_ids` 的孤儿工作副本目录（云端已删或索引已移除）。
pub fn sweep_orphans(paths: &CloudPaths, provider_id: &str, alive_ids: &std::collections::HashSet<String>) -> Result<u64> {
    let mut removed = 0u64;
    let provider_dir = paths.files_dir().join(provider_id);
    let Ok(rd) = std::fs::read_dir(&provider_dir) else {
        return Ok(0);
    };
    for e in rd.flatten() {
        let id = e.file_name().to_string_lossy().to_string();
        if !alive_ids.contains(&id) {
            let p = e.path();
            if p.is_dir() {
                if std::fs::remove_dir_all(&p).is_err() {
                    return Err(CloudError::Io(format!("无法清理缓存目录 {}", p.display())));
                }
            } else {
                let _ = std::fs::remove_file(&p);
            }
            removed += 1;
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::CloudFileMeta;

    #[test]
    fn clear_keeps_dirty_files_when_asked() {
        let dir = tempfile::tempdir().unwrap();
        let paths = CloudPaths::new(dir.path());
        paths.ensure().unwrap();
        let index = Index::open_in_memory().unwrap();
        let mk = |id: &str| CloudFileMeta {
            file_id: id.into(),
            parent: String::new(),
            name: format!("{id}.md"),
            size: 3,
            hash: "h".into(),
            rev: 1,
            updated_at_ms: 0,
            deleted: false,
            kind: crate::model::FileKind::File,
        };
        for id in ["a", "b"] {
            let mut e = crate::index::IndexEntry::from_meta("p", &mk(id));
            e.local_hash = "h".into();
            index.put(&e).unwrap();
            let wd = paths.work_dir("p", id);
            std::fs::create_dir_all(&wd).unwrap();
            std::fs::write(wd.join(format!("{id}.md")), b"abc").unwrap();
        }
        index.mark_dirty("p", "b", 1).unwrap();
        let (n, bytes) = clear(&paths, &index, "p", true).unwrap();
        assert_eq!(n, 1);
        assert_eq!(bytes, 3);
        assert!(!paths.work_dir("p", "a").exists());
        assert!(paths.work_dir("p", "b").exists());
        assert!(index.get("p", "a").unwrap().unwrap().local_hash.is_empty());
        assert_eq!(index.get("p", "b").unwrap().unwrap().local_hash, "h");
        // 全部清空
        let (n2, _) = clear(&paths, &index, "p", false).unwrap();
        assert_eq!(n2, 1);
        assert!(!paths.work_dir("p", "b").exists());
        let s = stats(&paths);
        assert_eq!(s.files, 0);
    }
}
