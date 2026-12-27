//! 崩溃恢复草稿：独立于版本库与 `doc.path` 的旁路影子。
//!
//! 断电 / 进程崩溃时，内存里「还没保存」的编辑是唯一不可挽回的损失：
//! 版本库只在定时点或保存成功后记版本，自动保存又只覆盖已命名文档。
//! 本模块每隔几秒把**所有有修改的标签**（含未命名文档）的源码原子落盘到
//! `~/.markd/recovery/`，保存成功 / 正常退出 / 关闭标签后删除对应草稿；
//! 下次启动时若发现草稿比磁盘文件新（或未命名文档有草稿），即可提示用户恢复。
//!
//! 所有写入都走 `store::write_atomic`（临时文件 -> fsync -> rename），
//! 索引只存元数据，正文按标签 key 内容寻址存独立文件，避免每帧重写整份索引正文。

use crate::error::{BackupError, Result};
use crate::store::{sha256_hex, write_atomic};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const INDEX_NAME: &str = "index.json";

/// 一条恢复草稿的元数据。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryEntry {
    /// 标签标识：已命名文档用 `doc_key_for_path(path)`，未命名用 `untitled-<uid>`。
    pub key: String,
    /// 文档路径；未命名文档为 None。
    pub path: Option<PathBuf>,
    /// 弹窗里显示的名字（文件名或「新建标签页N」）。
    pub label: String,
    /// 最近一次写入的 Unix 秒级时间戳。
    pub timestamp: u64,
    /// 草稿内容 SHA-256，用于判重与校验。
    pub content_hash: String,
    /// 正文文件名（位于 recovery 目录下）。
    pub blob_name: String,
    /// 正文原始字节数。
    pub raw_size: u64,
}

/// 恢复草稿存储。
#[derive(Clone, Debug)]
pub struct RecoveryStore {
    root: PathBuf,
    enabled: bool,
    entries: Vec<RecoveryEntry>,
}

impl RecoveryStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let entries = Self::read_index(&root);
        Self {
            root,
            enabled: true,
            entries,
        }
    }

    /// 测试宿主可以关闭草稿写入，避免单测污染真实用户目录。
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 记录一条草稿；内容与上次相同时直接跳过，不重复写盘。
    /// 返回是否真的写入了新内容。
    pub fn record(
        &mut self,
        key: &str,
        path: Option<&Path>,
        label: &str,
        content: &str,
    ) -> Result<bool> {
        if !self.enabled {
            return Ok(false);
        }
        let hash = sha256_hex(content.as_bytes());
        if let Some(old) = self.entries.iter().find(|e| e.key == key)
            && old.content_hash == hash
            && old.path.as_deref() == path
        {
            return Ok(false);
        }
        let blob_name = format!("{}.draft", sha256_hex(key.as_bytes()));
        write_atomic(&self.root.join(&blob_name), content.as_bytes())?;
        let entry = RecoveryEntry {
            key: key.to_string(),
            path: path.map(Path::to_path_buf),
            label: label.to_string(),
            timestamp: now_secs(),
            content_hash: hash,
            blob_name,
            raw_size: content.len() as u64,
        };
        if let Some(old) = self.entries.iter_mut().find(|e| e.key == key) {
            *old = entry;
        } else {
            self.entries.push(entry);
        }
        self.flush_index()?;
        Ok(true)
    }

    /// 删除某条草稿（保存成功 / 放弃修改 / 关闭标签时调用）。
    pub fn remove(&mut self, key: &str) -> Result<()> {
        let before = self.entries.len();
        self.entries.retain(|e| e.key != key);
        if self.entries.len() == before {
            return Ok(());
        }
        let blob_name = format!("{}.draft", sha256_hex(key.as_bytes()));
        let _ = fs::remove_file(self.root.join(blob_name));
        self.flush_index()
    }

    /// 清空全部草稿（正常退出时调用）。
    pub fn clear(&mut self) -> Result<()> {
        let names: Vec<String> = self.entries.iter().map(|e| e.blob_name.clone()).collect();
        for name in names {
            let _ = fs::remove_file(self.root.join(name));
        }
        self.entries.clear();
        self.flush_index()
    }

    /// 当前索引中的全部草稿，按写入时间倒序。
    pub fn list(&self) -> Vec<RecoveryEntry> {
        let mut out = self.entries.clone();
        out.sort_by_key(|a| std::cmp::Reverse(a.timestamp));
        out
    }

    /// 读取某条草稿的正文；同时校验 SHA-256，避免返回被截断的内容。
    pub fn read(&self, key: &str) -> Result<Option<String>> {
        let Some(entry) = self.entries.iter().find(|e| e.key == key) else {
            return Ok(None);
        };
        let bytes = fs::read(self.root.join(&entry.blob_name))?;
        if sha256_hex(&bytes) != entry.content_hash {
            return Err(BackupError::Corrupt(format!(
                "恢复草稿 {} 内容校验失败",
                entry.label
            )));
        }
        Ok(Some(String::from_utf8(bytes).map_err(|_| {
            BackupError::Corrupt(format!("恢复草稿 {} 不是合法 UTF-8", entry.label))
        })?))
    }

    /// 启动时筛出真正需要提示恢复的条目：
    /// - 未命名文档：只要有非空草稿就提示；
    /// - 已命名文档：草稿内容与磁盘不一致或磁盘已丢失时提示；
    /// - 正文损坏 / 空草稿：忽略，不打断启动。
    pub fn pending(&self) -> Vec<RecoveryEntry> {
        let mut out = Vec::new();
        for entry in self.list() {
            if entry.raw_size == 0 {
                continue;
            }
            let Ok(Some(_)) = self.read(&entry.key) else {
                continue;
            };
            let pending = match entry.path.as_deref() {
                None => true,
                Some(p) => match fs::read(p) {
                    Ok(disk) => sha256_hex(&disk) != entry.content_hash,
                    Err(_) => true,
                },
            };
            if pending {
                out.push(entry);
            }
        }
        out
    }

    fn flush_index(&self) -> Result<()> {
        let data = serde_json::to_vec_pretty(&self.entries)
            .map_err(|e| BackupError::Corrupt(format!("恢复草稿索引序列化失败: {e}")))?;
        write_atomic(&self.root.join(INDEX_NAME), &data)
    }

    fn read_index(root: &Path) -> Vec<RecoveryEntry> {
        let Ok(text) = fs::read_to_string(root.join(INDEX_NAME)) else {
            return Vec::new();
        };
        serde_json::from_str::<Vec<RecoveryEntry>>(&text).unwrap_or_default()
    }
}

/// 清理崩溃残留的 `.{name}.markd-tmp-{pid}` 临时文件。
///
/// 只删除 mtime 超过 `max_age_secs`（默认 24 小时）且不属于当前进程的残留，
/// 避免误伤多实例正在写入的临时文件；返回删除的文件数。
/// 调用方通常传最近打开 / 工作区里的若干目录，开销仅为一次目录枚举。
pub fn cleanup_stale_tmps(dirs: &[PathBuf], max_age_secs: u64, now: u64) -> usize {
    let current_pid = std::process::id() as u64;
    let mut seen = std::collections::HashSet::new();
    let mut removed = 0usize;
    for dir in dirs {
        if !seen.insert(dir.clone()) {
            continue;
        }
        let Ok(rd) = fs::read_dir(dir) else {
            continue;
        };
        for item in rd.flatten() {
            let name = item.file_name();
            let name = name.to_string_lossy();
            let Some(pid) = parse_tmp_pid(&name) else {
                continue;
            };
            if pid == current_pid {
                continue;
            }
            let Ok(meta) = item.metadata() else {
                continue;
            };
            let Ok(mtime) = meta.modified() else {
                continue;
            };
            let secs = mtime
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if now.saturating_sub(secs) >= max_age_secs && fs::remove_file(item.path()).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// 解析 `.{name}.markd-tmp-{pid}`，返回末尾的 pid；不是该格式则返回 None。
fn parse_tmp_pid(name: &str) -> Option<u64> {
    let rest = name.strip_prefix('.')?;
    let (_, pid) = rest.rsplit_once(".markd-tmp-")?;
    if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    pid.parse().ok()
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "markd-recovery-test-{tag}-{}-{}",
            std::process::id(),
            now_secs()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn record_dedup_pending_and_remove() {
        let root = tmp_root("basic");
        let mut store = RecoveryStore::new(root.clone());
        let doc = root.join("note.md");
        fs::write(&doc, "原文").unwrap();

        assert!(
            store
                .record("k1", Some(&doc), "note", "改过的草稿")
                .unwrap()
        );
        assert!(
            !store
                .record("k1", Some(&doc), "note", "改过的草稿")
                .unwrap()
        );
        assert_eq!(store.list().len(), 1);
        assert_eq!(store.pending().len(), 1, "草稿与磁盘不同应待恢复");
        assert_eq!(store.read("k1").unwrap().as_deref(), Some("改过的草稿"));

        // 磁盘已追上草稿时不再提示恢复。
        fs::write(&doc, "改过的草稿").unwrap();
        assert!(store.pending().is_empty());

        // 未命名文档只要有非空草稿就待恢复。
        store
            .record("untitled-1", None, "新建标签页一", "未命名内容")
            .unwrap();
        assert_eq!(store.pending().len(), 1);
        assert_eq!(store.pending()[0].key, "untitled-1");

        store.remove("untitled-1").unwrap();
        assert!(store.pending().is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn reload_from_disk_and_clear() {
        let root = tmp_root("reload");
        let mut store = RecoveryStore::new(root.clone());
        store.record("u1", None, "未命名", "内容").unwrap();
        let reopened = RecoveryStore::new(root.clone());
        assert_eq!(reopened.pending().len(), 1);
        assert_eq!(reopened.read("u1").unwrap().as_deref(), Some("内容"));
        let mut store = reopened;
        store.clear().unwrap();
        assert!(store.list().is_empty());
        assert!(RecoveryStore::new(root.clone()).list().is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cleanup_only_stale_other_pid_tmps() {
        let root = tmp_root("cleanup");
        let old = root.join(".note.md.markd-tmp-999999");
        let fresh = root.join(".note.md.markd-tmp-888888");
        let own = root.join(".note.md.markd-tmp-1");
        fs::write(&old, "old").unwrap();
        fs::write(&fresh, "fresh").unwrap();
        fs::write(&own, "own").unwrap();
        let now = now_secs();
        // 手动把 old 的 mtime 调到 48 小时前。
        let old_time = UNIX_EPOCH + std::time::Duration::from_secs(now - 48 * 3600);
        fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(old_time)
            .unwrap();

        assert_eq!(cleanup_stale_tmps(&[root.clone()], 24 * 3600, now), 1);
        assert!(!old.exists());
        assert!(fresh.exists());
        assert!(own.exists());
        let _ = fs::remove_dir_all(&root);
    }
}
