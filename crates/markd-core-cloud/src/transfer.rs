//! 下载传输：首段优先（Range 首段 256 KB）→ 剩余分片 → SHA-256 校验 → 原子改名成工作副本。
//!
//! 设计文档 6 节「秒开」的下载侧实现：
//! - 首段用一次 `read_range(0, first_segment-1)` 拿到，首字节延迟只取决于一个 RTT；
//! - 小于首段的小文档（绝大多数 Markdown 笔记）一个请求就下载完毕；
//! - 大文件后续按 `CHUNK`（1 MB）分片追加，期间透传进度；
//! - 下载内容必须与云端元数据里的 `hash` 一致才会被改名成正式工作副本——**编辑器永远不会
//!   打开半截文件**。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::backend::CloudBackend;
use crate::error::{CloudError, Result};
use crate::model::CloudFileMeta;
use crate::paths::{sha256_file, CloudPaths};

/// 首段大小（256 KB）。
pub const FIRST_SEGMENT_BYTES: usize = 256 * 1024;
/// 后续分片大小（1 MB）。
pub const CHUNK_BYTES: usize = 1024 * 1024;

/// 下载进度回调参数。
#[derive(Clone, Debug)]
pub struct DownloadProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
    /// 首段是否已到达。
    pub first_segment_done: bool,
}

/// 下载结果。
#[derive(Clone, Debug)]
pub struct DownloadResult {
    pub path: PathBuf,
    pub bytes: u64,
    pub first_byte_ms: f64,
    pub total_ms: f64,
    pub first_segment_used: bool,
    /// 是否真的发起了网络请求（文件大小为 0 时也可能无请求）。
    pub fetched_from_network: bool,
}

/// 把 `meta` 对应的文件内容下载到本地工作副本；返回最终路径。
///
/// `on_progress` 在首段到达、每个分片、完成时都会被调用。下载到 `tmp/<provider>__<file_id>.part`，
/// 校验通过后原子改名到 `files/<provider_id>/<file_id>/<name>`。
pub fn download_to_work(
    backend: &dyn CloudBackend,
    paths: &CloudPaths,
    provider_id: &str,
    meta: &CloudFileMeta,
    on_progress: &mut dyn FnMut(DownloadProgress),
) -> Result<DownloadResult> {
    if meta.is_dir() {
        return Err(CloudError::InvalidPath(format!("{} 是目录", meta.rel_path())));
    }
    paths.ensure()?;
    let t0 = Instant::now();
    let part = paths.part_file(provider_id, &meta.file_id);
    if let Some(parent) = part.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::File::create(&part)?;
    let mut downloaded: u64 = 0;

    // 1) 首段
    let first_end = (FIRST_SEGMENT_BYTES as u64).saturating_sub(1);
    let (first, total_from_first) = backend.read_range(&meta.file_id, 0, Some(first_end))?;
    let first_byte_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let total: Option<u64> = total_from_first.or(if meta.size > 0 { Some(meta.size) } else { None });
    let first_segment_used = match total {
        Some(t) => (first.len() as u64) < t,
        None => false,
    };
    let first_segment_done = true;
    file.write_all(&first)?;
    downloaded += first.len() as u64;
    on_progress(DownloadProgress {
        downloaded,
        total,
        first_segment_done,
    });

    // 2) 剩余分片
    loop {
        let Some(t) = total else {
            // 不知道总大小：首段已读完（返回不足首段）就结束
            if (first.len() as u64) < FIRST_SEGMENT_BYTES as u64 {
                break;
            }
            // 否则继续按偏移读到 EOF（返回空）
            let (chunk, _) = backend.read_range(&meta.file_id, downloaded, Some(downloaded + CHUNK_BYTES as u64 - 1))?;
            if chunk.is_empty() {
                break;
            }
            file.write_all(&chunk)?;
            downloaded += chunk.len() as u64;
            on_progress(DownloadProgress {
                downloaded,
                total: None,
                first_segment_done,
            });
            continue;
        };
        if downloaded >= t {
            break;
        }
        let end = (downloaded + CHUNK_BYTES as u64 - 1).min(t - 1);
        let (chunk, _) = backend.read_range(&meta.file_id, downloaded, Some(end))?;
        if chunk.is_empty() {
            return Err(CloudError::Transport(format!(
                "下载中断：已下载 {downloaded} / {t} 字节"
            )));
        }
        file.write_all(&chunk)?;
        downloaded += chunk.len() as u64;
        on_progress(DownloadProgress {
            downloaded,
            total,
            first_segment_done,
        });
    }
    file.flush()?;
    drop(file);

    // 大小核对（元数据给了 size 时）
    if meta.size > 0 && downloaded != meta.size {
        let _ = std::fs::remove_file(&part);
        return Err(CloudError::Transport(format!(
            "下载大小不符：期望 {}，实际 {downloaded}",
            meta.size
        )));
    }

    // 3) SHA-256 校验（元数据给了 hash 时）
    if !meta.hash.is_empty() {
        let actual = sha256_file(&part)?;
        if actual != meta.hash {
            let _ = std::fs::remove_file(&part);
            return Err(CloudError::ChecksumMismatch {
                expected: meta.hash.clone(),
                actual,
            });
        }
    }

    // 4) 原子改名成工作副本
    let work_dir = paths.work_dir(provider_id, &meta.file_id);
    std::fs::create_dir_all(&work_dir)?;
    let final_path = paths.work_file(provider_id, &meta.file_id, &meta.name);
    // 改名后若工作目录里残留旧名字（重命名过），顺手清掉
    if let Ok(rd) = std::fs::read_dir(&work_dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p != final_path && p.is_file() {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
    std::fs::rename(&part, &final_path)?;
    on_progress(DownloadProgress {
        downloaded,
        total,
        first_segment_done,
    });
    Ok(DownloadResult {
        path: final_path,
        bytes: downloaded,
        first_byte_ms,
        total_ms: t0.elapsed().as_secs_f64() * 1000.0,
        first_segment_used,
        fetched_from_network: true,
    })
}

/// 本地写入工作副本（新建/保存后调用，保证「刚写的文件」下次打开直接命中）。
pub fn write_work_file(paths: &CloudPaths, provider_id: &str, file_id: &str, name: &str, data: &[u8]) -> Result<PathBuf> {
    paths.ensure()?;
    let dir = paths.work_dir(provider_id, file_id);
    std::fs::create_dir_all(&dir)?;
    let path = paths.work_file(provider_id, file_id, name);
    let tmp = dir.join(format!(".{name}.tmp-{}", uuid::Uuid::new_v4()));
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

/// 删除某文件的工作副本目录（换名/冲突/删除时调用）。
pub fn remove_work_copy(paths: &CloudPaths, provider_id: &str, file_id: &str) -> Result<()> {
    let dir = paths.work_dir(provider_id, file_id);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    Ok(())
}

/// 工作副本若存在则返回路径（取目录里第一个非隐藏文件）。
pub fn existing_work_file(paths: &CloudPaths, provider_id: &str, file_id: &str, name: &str) -> Option<PathBuf> {
    let direct = paths.work_file(provider_id, file_id, name);
    if direct.is_file() {
        return Some(direct);
    }
    let dir = paths.work_dir(provider_id, file_id);
    let rd = std::fs::read_dir(&dir).ok()?;
    for e in rd.flatten() {
        let p = e.path();
        let fname = e.file_name().to_string_lossy().to_string();
        if p.is_file() && !fname.starts_with('.') {
            return Some(p);
        }
    }
    None
}

/// 文件 mtime（毫秒），不存在返回 0。
pub fn file_mtime_ms(path: &Path) -> i64 {
    std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
