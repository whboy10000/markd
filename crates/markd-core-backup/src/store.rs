//! 内容寻址 blob 存储：zstd 压缩、SHA-256 哈希、原子写入与按哈希读取。

use crate::error::{BackupError, Result};
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// 原始字节的 SHA-256 十六进制小写串。
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

pub fn snapshot_blob_name(hash: &str) -> String {
    format!("{hash}.snap.zst")
}

pub fn diff_blob_name(hash: &str) -> String {
    format!("{hash}.diff.zst")
}

/// blob 文件名前缀里的内容 SHA-256（`<hash>.snap.zst` / `<hash>.diff.zst`）。
pub fn blob_content_hash(blob_name: &str) -> &str {
    blob_name.split('.').next().unwrap_or(blob_name)
}

pub fn compress(raw: &[u8], zstd_level: i32) -> Result<Vec<u8>> {
    Ok(zstd::stream::encode_all(raw, zstd_level)?)
}

pub fn decompress(compressed: &[u8]) -> Result<Vec<u8>> {
    Ok(zstd::stream::decode_all(compressed)?)
}

fn temp_path(target: &Path) -> Result<std::path::PathBuf> {
    let parent = target
        .parent()
        .ok_or_else(|| BackupError::Corrupt(format!("目标路径没有父目录: {}", target.display())))?;
    let file_name = target.file_name().and_then(|s| s.to_str()).unwrap_or("tmp");
    let nonce = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Ok(parent.join(format!(
        ".{file_name}.tmp-{}-{nanos}-{nonce}",
        std::process::id()
    )))
}

/// 原子写入：同目录临时文件 -> 写入并 fsync -> rename 替换目标。
pub fn write_atomic(target: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = temp_path(target)?;
    let write_result = (|| -> Result<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        file.write_all(bytes)?;
        file.flush()?;
        file.sync_all()?;
        drop(file);
        #[cfg(windows)]
        if target.exists() {
            // Windows 的 rename 不覆盖已存在文件；blob 目标在写入前已判重，这里只影响配置等小文件。
            fs::remove_file(target)?;
        }
        fs::rename(&tmp, target)?;
        Ok(())
    })();
    if write_result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    write_result
}

/// 写入一个已压缩的 blob。目标已存在（同哈希去重命中）时跳过写入，返回已有文件大小。
pub fn write_compressed_blob(blobs_dir: &Path, blob_name: &str, compressed: &[u8]) -> Result<u64> {
    fs::create_dir_all(blobs_dir)?;
    let target = blobs_dir.join(blob_name);
    if let Ok(meta) = fs::metadata(&target) {
        return Ok(meta.len());
    }
    write_atomic(&target, compressed)?;
    Ok(fs::metadata(&target)?.len())
}

/// 按大小写敏感的 blob 文件名读取并解压；解压失败统一报 `Corrupt`。
pub fn read_blob(blobs_dir: &Path, blob_name: &str) -> Result<Vec<u8>> {
    let path = blobs_dir.join(blob_name);
    let compressed = fs::read(&path)
        .map_err(|e| BackupError::Corrupt(format!("读取 blob {} 失败: {e}", path.display())))?;
    decompress(&compressed)
        .map_err(|e| BackupError::Corrupt(format!("解压 blob {} 失败: {e}", path.display())))
}

pub fn blob_exists(blobs_dir: &Path, blob_name: &str) -> bool {
    blobs_dir.join(blob_name).is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_root(tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "markd-backup-store-{tag}-{}-{}",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(snapshot_blob_name("abc"), "abc.snap.zst");
        assert_eq!(diff_blob_name("abc"), "abc.diff.zst");
        assert_eq!(blob_content_hash("abc.diff.zst"), "abc");
    }

    #[test]
    fn zstd_roundtrip_and_blob_dedup() {
        let root = tmp_root("roundtrip");
        let blobs = root.join("blobs");
        let raw = b"hello markdown backup hello markdown backup".repeat(20);
        let compressed = compress(&raw, 3).unwrap();
        assert!(compressed.len() < raw.len());
        let name = snapshot_blob_name(&sha256_hex(&raw));
        let first = write_compressed_blob(&blobs, &name, &compressed).unwrap();
        let second = write_compressed_blob(&blobs, &name, &compressed).unwrap();
        assert_eq!(first, second);
        assert_eq!(first, compressed.len() as u64);
        assert_eq!(read_blob(&blobs, &name).unwrap(), raw);
        // 同目录不残留临时文件。
        let names: Vec<_> = fs::read_dir(&blobs)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, vec![name]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupt_blob_reports_error() {
        let root = tmp_root("corrupt");
        let blobs = root.join("blobs");
        fs::create_dir_all(&blobs).unwrap();
        fs::write(blobs.join("bad.snap.zst"), b"not-zstd").unwrap();
        let err = read_blob(&blobs, "bad.snap.zst").unwrap_err();
        assert!(matches!(err, BackupError::Corrupt(_)), "{err:?}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn atomic_write_replaces_existing_content() {
        let root = tmp_root("atomic");
        let target = root.join("config.toml");
        write_atomic(&target, b"one").unwrap();
        write_atomic(&target, b"two").unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "two");
        let _ = fs::remove_dir_all(&root);
    }
}
