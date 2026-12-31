//! 本地挂载目录提供方（SMB/NFS 挂载的 NAS、本机/移动硬盘目录）。
//!
//! 直接 `std::fs` 读写：速度等同于本地文件，也是 NAS 用户最推荐的方式。
//! `base` 即「用户云目录」`<根>/<root_prefix>/users/<user_dir>/`。

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::{Caps, RemoteEntry, RemoteStat, StorageProvider, WriteCond};
use crate::error::{CloudError, Result};
use crate::model::normalize_rel;
use crate::paths::{create_private_dir_all, now_ms, safe_local_join};

#[derive(Clone, Debug)]
pub struct LocalDirProvider {
    base: PathBuf,
    caps: Caps,
}

impl LocalDirProvider {
    pub fn new(base: impl Into<PathBuf>) -> Self {
        Self {
            base: base.into(),
            caps: Caps {
                range_read: true,
                conditional_write: true,
                server_move: true,
                presign: false,
                cdn: false,
                listing_etag: true,
                zstd: false,
            },
        }
    }

    pub fn base(&self) -> &Path {
        &self.base
    }

    fn path_of(&self, rel: &str) -> Result<PathBuf> {
        let rel = normalize_rel(rel)?;
        safe_local_join(&self.base, &rel)
    }
}

fn file_etag(meta: &std::fs::Metadata) -> String {
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("\"{:x}-{:x}\"", meta.len(), mtime_ns)
}

fn stat_of(path: &Path) -> Option<RemoteStat> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.is_dir() {
        return Some(RemoteStat {
            size: 0,
            etag: Some(file_etag(&meta)),
            modified_ms: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64),
        });
    }
    Some(RemoteStat {
        size: meta.len(),
        etag: Some(file_etag(&meta)),
        modified_ms: meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64),
    })
}

impl LocalDirProvider {
    fn walk(&self, dir: &Path, rel_prefix: &str, out: &mut Vec<RemoteEntry>) -> Result<()> {
        let rd = match std::fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(CloudError::Io(format!("列目录失败 {}：{e}", dir.display()))),
        };
        for entry in rd {
            let entry = entry.map_err(|e| CloudError::Io(e.to_string()))?;
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(".tmp-") {
                continue;
            }
            let path = entry.path();
            let meta = match std::fs::symlink_metadata(&path) {
                Ok(m) => m,
                Err(_) => continue,
            };
            let rel = if rel_prefix.is_empty() {
                name.clone()
            } else {
                format!("{rel_prefix}/{name}")
            };
            let modified_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64);
            if meta.is_dir() {
                out.push(RemoteEntry {
                    rel: rel.clone(),
                    size: 0,
                    etag: Some(file_etag(&meta)),
                    modified_ms,
                    is_dir: true,
                });
                self.walk(&path, &rel, out)?;
            } else if meta.is_file() {
                out.push(RemoteEntry {
                    rel,
                    size: meta.len(),
                    etag: Some(file_etag(&meta)),
                    modified_ms,
                    is_dir: false,
                });
            }
        }
        Ok(())
    }
}

impl StorageProvider for LocalDirProvider {
    fn kind_tag(&self) -> &'static str {
        "local_dir"
    }

    fn caps(&self) -> Caps {
        self.caps
    }

    fn stat(&self, rel: &str) -> Result<Option<RemoteStat>> {
        let p = self.path_of(rel)?;
        Ok(stat_of(&p))
    }

    fn list(&self, prefix: &str, recursive: bool) -> Result<Vec<RemoteEntry>> {
        let prefix = normalize_rel(prefix)?;
        let dir = self.path_of(&prefix)?;
        let mut out = Vec::new();
        if !dir.exists() {
            return Ok(out);
        }
        if recursive {
            self.walk(&dir, &prefix, &mut out)?;
        } else {
            let rd = std::fs::read_dir(&dir).map_err(|e| CloudError::Io(e.to_string()))?;
            for entry in rd {
                let entry = entry.map_err(|e| CloudError::Io(e.to_string()))?;
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with(".tmp-") {
                    continue;
                }
                let path = entry.path();
                let Ok(meta) = std::fs::symlink_metadata(&path) else {
                    continue;
                };
                let rel = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}/{name}")
                };
                let modified_ms = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64);
                out.push(RemoteEntry {
                    rel,
                    size: if meta.is_dir() { 0 } else { meta.len() },
                    etag: Some(file_etag(&meta)),
                    modified_ms,
                    is_dir: meta.is_dir(),
                });
            }
        }
        Ok(out)
    }

    fn get_range(&self, rel: &str, start: u64, end_inclusive: Option<u64>) -> Result<(Vec<u8>, Option<u64>)> {
        let p = self.path_of(rel)?;
        let mut f = std::fs::File::open(&p).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                CloudError::NotFound(rel.to_string())
            } else {
                CloudError::Io(format!("打开失败 {rel}：{e}"))
            }
        })?;
        let total = f.metadata().map_err(|e| CloudError::Io(e.to_string()))?.len();
        if start >= total {
            return Ok((Vec::new(), Some(total)));
        }
        f.seek(SeekFrom::Start(start))
            .map_err(|e| CloudError::Io(e.to_string()))?;
        let want = match end_inclusive {
            Some(end) => end.saturating_sub(start).saturating_add(1).min(total - start),
            None => total - start,
        };
        let mut buf = vec![0u8; want as usize];
        f.read_exact(&mut buf)
            .map_err(|e| CloudError::Io(format!("读取失败 {rel}：{e}")))?;
        Ok((buf, Some(total)))
    }

    fn put(&self, rel: &str, data: &[u8], cond: WriteCond) -> Result<RemoteStat> {
        let rel_norm = normalize_rel(rel)?;
        if rel_norm.is_empty() {
            return Err(CloudError::InvalidPath("不能写入根目录".into()));
        }
        let target = self.path_of(&rel_norm)?;
        if let Some(parent) = target.parent() {
            create_private_dir_all(parent)?;
        }
        let cur = stat_of(&target);
        match &cond {
            WriteCond::None => {}
            WriteCond::IfAbsent => {
                if cur.is_some() {
                    return Err(CloudError::PreconditionFailed);
                }
            }
            WriteCond::IfMatch(tag) => match cur.as_ref().and_then(|s| s.etag.as_deref()) {
                Some(t) if t == tag => {}
                _ => return Err(CloudError::PreconditionFailed),
            },
        }
        // 写同目录临时文件再原子替换，避免用户/其它设备读到半截文件。
        let tmp = target.with_file_name(format!(
            ".tmp-{}-{}",
            target.file_name().and_then(|n| n.to_str()).unwrap_or("obj"),
            uuid::Uuid::new_v4()
        ));
        std::fs::write(&tmp, data).map_err(|e| CloudError::Io(format!("写临时文件失败：{e}")))?;
        std::fs::rename(&tmp, &target).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            CloudError::Io(format!("替换目标文件失败：{e}"))
        })?;
        Ok(stat_of(&target).unwrap_or_else(|| RemoteStat {
            size: data.len() as u64,
            etag: None,
            modified_ms: Some(now_ms()),
        }))
    }

    fn delete(&self, rel: &str) -> Result<()> {
        let p = self.path_of(rel)?;
        match std::fs::remove_file(&p) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(CloudError::Io(format!("删除失败 {rel}：{e}"))),
        }
    }

    fn rename(&self, from: &str, to: &str) -> Result<()> {
        let src = self.path_of(from)?;
        let dst = self.path_of(to)?;
        if let Some(parent) = dst.parent() {
            create_private_dir_all(parent)?;
        }
        if !src.exists() {
            return Err(CloudError::NotFound(from.to_string()));
        }
        if dst.is_dir() {
            let _ = std::fs::remove_dir(&dst);
        }
        std::fs::rename(&src, &dst).map_err(|e| CloudError::Io(format!("移动失败：{e}")))
    }

    fn mkdir(&self, rel: &str) -> Result<()> {
        let p = self.path_of(rel)?;
        create_private_dir_all(&p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::{run_probe, WriteCond};

    fn temp_provider() -> (tempfile::TempDir, LocalDirProvider) {
        let dir = tempfile::tempdir().unwrap();
        let p = LocalDirProvider::new(dir.path().join("Markd/users/u_1"));
        (dir, p)
    }

    #[test]
    fn put_get_range_list_delete() {
        let (_g, p) = temp_provider();
        p.mkdir("notes").unwrap();
        p.put("notes/a.md", b"hello world", WriteCond::None).unwrap();
        assert_eq!(p.get("notes/a.md").unwrap(), b"hello world");
        let (part, total) = p.get_range("notes/a.md", 6, Some(10)).unwrap();
        assert_eq!(part, b"world");
        assert_eq!(total, Some(11));
        let list = p.list("", true).unwrap();
        assert!(list.iter().any(|e| e.rel == "notes/a.md" && e.size == 11));
        p.rename("notes/a.md", "notes/b.md").unwrap();
        assert!(p.stat("notes/a.md").unwrap().is_none());
        assert!(p.stat("notes/b.md").unwrap().is_some());
        p.delete("notes/b.md").unwrap();
        assert!(p.stat("notes/b.md").unwrap().is_none());
        // 删除不存在对象视为成功
        p.delete("notes/b.md").unwrap();
    }

    #[test]
    fn conditional_write_is_enforced() {
        let (_g, p) = temp_provider();
        assert_eq!(
            p.put("a.md", b"x", WriteCond::IfAbsent).unwrap().size,
            1
        );
        assert_eq!(
            p.put("a.md", b"y", WriteCond::IfAbsent),
            Err(CloudError::PreconditionFailed)
        );
        let st = p.stat("a.md").unwrap().unwrap();
        let etag = st.etag.unwrap();
        p.put("a.md", b"z", WriteCond::IfMatch(etag.clone())).unwrap();
        assert_eq!(p.get("a.md").unwrap(), b"z");
        assert_eq!(
            p.put("a.md", b"w", WriteCond::IfMatch(etag.clone())),
            Err(CloudError::PreconditionFailed)
        );
    }

    #[test]
    fn rejects_traversal() {
        let (_g, p) = temp_provider();
        assert!(p.put("../evil.md", b"x", WriteCond::None).is_err());
        assert!(p.get("/etc/passwd").is_err());
        assert!(p.stat("a/../../b").is_err());
    }

    #[test]
    fn probe_passes_on_local_dir() {
        let (_g, p) = temp_provider();
        let report = run_probe(&p);
        assert!(report.all_ok(), "{:?}", report.steps);
        assert!(report.caps.range_read);
        assert!(report.caps.conditional_write);
    }
}
