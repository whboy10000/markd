//! 本地云盘目录约定（`~/.markd/cloud/`）与路径工具。

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{CloudError, Result};
use crate::model::normalize_rel;

/// 云盘本地目录集合。测试里用 [`CloudPaths::new`] 指向临时目录。
#[derive(Clone, Debug)]
pub struct CloudPaths {
    root: PathBuf,
}

impl CloudPaths {
    /// 默认根目录：`$HOME/.markd/cloud`（与账号、图床等配置同一父目录）。
    pub fn default_root() -> PathBuf {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        home.join(".markd").join("cloud")
    }

    pub fn default_paths() -> Self {
        Self::new(Self::default_root())
    }

    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn index_db(&self) -> PathBuf {
        self.root.join("index.db")
    }

    pub fn providers_file(&self) -> PathBuf {
        self.root.join("providers.json")
    }

    pub fn key_file(&self) -> PathBuf {
        self.root.join(".key")
    }

    pub fn metrics_file(&self) -> PathBuf {
        self.root.join("metrics.log")
    }

    pub fn files_dir(&self) -> PathBuf {
        self.root.join("files")
    }

    /// 某个云盘配置下某个文件的工作副本目录：`files/<provider_id>/<file_id>/`。
    pub fn work_dir(&self, provider_id: &str, file_id: &str) -> PathBuf {
        self.files_dir().join(provider_id).join(file_id)
    }

    /// 工作副本路径：`files/<provider_id>/<file_id>/<name>`。
    pub fn work_file(&self, provider_id: &str, file_id: &str, name: &str) -> PathBuf {
        self.work_dir(provider_id, file_id).join(name)
    }

    pub fn tmp_dir(&self) -> PathBuf {
        self.root.join("tmp")
    }

    pub fn part_file(&self, provider_id: &str, file_id: &str) -> PathBuf {
        self.tmp_dir().join(format!("{provider_id}__{file_id}.part"))
    }

    pub fn trash_dir(&self) -> PathBuf {
        self.root.join("trash")
    }

    /// 创建根目录与常用子目录（0700）。
    pub fn ensure(&self) -> Result<()> {
        for d in [
            self.root.clone(),
            self.files_dir(),
            self.tmp_dir(),
            self.trash_dir(),
        ] {
            create_private_dir_all(&d)?;
        }
        Ok(())
    }
}

#[cfg(unix)]
pub fn create_private_dir_all(dir: &Path) -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    if dir.exists() {
        return Ok(());
    }
    if let Some(parent) = dir.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            create_private_dir_all(parent)?;
        }
    }
    let mut b = std::fs::DirBuilder::new();
    b.mode(0o700);
    b.create(dir)
        .or_else(|e| if dir.exists() { Ok(()) } else { Err(e) })
        .map_err(|e| CloudError::Io(format!("无法创建目录 {}：{e}", dir.display())))?;
    Ok(())
}

#[cfg(not(unix))]
pub fn create_private_dir_all(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).map_err(|e| CloudError::Io(format!("无法创建目录 {}：{e}", dir.display())))
}

/// 把本地相对路径（如 `notes/a/b.md`）安全地拼到 base 下，拒绝逃出 base。
pub fn safe_local_join(base: &Path, rel: &str) -> Result<PathBuf> {
    let rel = normalize_rel(rel)?;
    let mut out = base.to_path_buf();
    for seg in rel.split('/').filter(|s| !s.is_empty()) {
        out.push(seg);
    }
    // 逐段拼接已排除 `..`；再做一次前缀检查兜底。
    if !out.starts_with(base) {
        return Err(CloudError::InvalidPath(format!("路径逃出根目录：{rel}")));
    }
    Ok(out)
}

/// SHA-256 十六进制（小写）。
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex_encode(&Sha256::digest(bytes))
}

/// 流式 SHA-256（读大文件用）。
pub fn sha256_file(path: &Path) -> Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_encode(&hasher.finalize()))
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0xf) as usize] as char);
    }
    s
}

/// 当前毫秒时间戳。
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_join_blocks_traversal() {
        let base = Path::new("/tmp/cloud-base");
        assert_eq!(
            safe_local_join(base, "notes/周报.md").unwrap(),
            PathBuf::from("/tmp/cloud-base/notes/周报.md")
        );
        assert!(safe_local_join(base, "../x").is_err());
        assert!(safe_local_join(base, "notes/../../x").is_err());
        assert!(safe_local_join(base, "/etc/passwd").is_err());
    }

    #[test]
    fn sha256_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
