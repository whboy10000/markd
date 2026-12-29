//! 对外门面：保存新版本、列出版本、恢复任意版本，以及保存后的分层保留清理。

use crate::diff::{apply_delta, make_delta};
use crate::error::{BackupError, Result};
use crate::index::{Index, StorageUpdate, VersionKind, VersionMeta};
use crate::paths::{BackupConfig, BackupPaths, doc_key_for_path};
use crate::store::{
    blob_content_hash, blob_exists, compress, diff_blob_name, read_blob, sha256_hex,
    snapshot_blob_name, write_compressed_blob,
};
use chrono::{DateTime, Local};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// 保存新版本的结果。内容与上一版本一致时直接跳过，不产生重复版本。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved(VersionMeta),
    AlreadySaved,
}

impl SaveOutcome {
    pub fn saved(&self) -> Option<&VersionMeta> {
        match self {
            SaveOutcome::Saved(v) => Some(v),
            SaveOutcome::AlreadySaved => None,
        }
    }
}

pub struct Versioning {
    paths: BackupPaths,
    config: BackupConfig,
    index: Index,
}

impl Versioning {
    /// 使用 `ProjectDirs::from("", "", "mark")` 的平台标准数据目录打开版本库。
    pub fn open_default() -> Result<Self> {
        let paths = BackupPaths::default_location()?;
        Self::open_paths(paths)
    }

    /// 用自定义根目录打开（测试或自定义部署使用）。
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        Self::open_paths(BackupPaths::from_root(root.as_ref().to_path_buf()))
    }

    fn open_paths(paths: BackupPaths) -> Result<Self> {
        paths.ensure()?;
        let config = paths.load_or_create_config()?;
        let index = Index::open(&paths.db_path)?;
        Ok(Self {
            paths,
            config,
            index,
        })
    }

    pub fn paths(&self) -> &BackupPaths {
        &self.paths
    }

    pub fn config(&self) -> &BackupConfig {
        &self.config
    }

    /// 读取并解析源文件路径对应的 `doc_key`。
    pub fn doc_key_for(path: &Path) -> String {
        doc_key_for_path(path)
    }

    /// 保存一个新版本（写入路径，见设计规格 7.1）。
    pub fn save_new_version(&mut self, doc_key: &str, content: &[u8]) -> Result<SaveOutcome> {
        let hash = sha256_hex(content);
        let last = self.index.latest(doc_key)?;
        if let Some(last) = &last
            && last.content_hash == hash
        {
            return Ok(SaveOutcome::AlreadySaved);
        }
        let seq = last.as_ref().map(|v| v.version_no + 1).unwrap_or(1);
        let interval = self.config.retention.anchor_interval.max(1);
        let force_snapshot = last.is_none() || seq % interval == 0;

        let (kind, base_hash, blob_path, stored_size) = if force_snapshot {
            let (name, stored) = self.write_snapshot_blob(&hash, content)?;
            (VersionKind::Snapshot, None, name, stored)
        } else {
            let last = last.as_ref().expect("非首个版本必有上一版本");
            let base = self.restore_version(doc_key, last.version_no)?;
            match self.try_write_diff_blob(&base, content, &hash)? {
                Some((name, stored)) => (
                    VersionKind::Diff,
                    Some(last.content_hash.clone()),
                    name,
                    stored,
                ),
                None => {
                    // delta 压缩后超过原文阈值（或同名 delta 的基准不兼容）：退化为全量快照。
                    let (name, stored) = self.write_snapshot_blob(&hash, content)?;
                    (VersionKind::Snapshot, None, name, stored)
                }
            }
        };

        let mut meta = VersionMeta {
            id: 0,
            doc_key: doc_key.to_string(),
            version_no: seq,
            timestamp: now_unix_secs(),
            kind,
            content_hash: hash,
            base_hash,
            blob_path,
            raw_size: content.len() as u64,
            stored_size,
        };
        meta.id = self.index.insert_version(&meta)?;
        self.apply_retention(doc_key)?;
        Ok(SaveOutcome::Saved(meta))
    }

    /// 列出版本：按 timestamp 倒序返回版本号、时间戳、kind、原始大小、存储大小。
    pub fn list_versions(&self, doc_key: &str) -> Result<Vec<VersionMeta>> {
        self.index.list_versions(doc_key)
    }

    /// 列出备份库中的全部版本（按 doc_key 分组前的原始顺序）。
    pub fn all_versions(&self) -> Result<Vec<VersionMeta>> {
        self.index.all_versions()
    }

    /// 记录文档键对应的源文件路径，供备份中心展示与恢复定位。
    pub fn remember_doc_path(&mut self, doc_key: &str, path: &Path) -> Result<()> {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        self.index
            .remember_doc_path(doc_key, &path.to_string_lossy())
    }

    /// 返回备份库中记录的 `doc_key -> 源文件路径` 映射。
    pub fn doc_paths(&self) -> Result<HashMap<String, String>> {
        self.index.doc_paths()
    }

    /// 恢复任意版本：从最近锚点出发沿 Delta 链重建，最终校验 SHA-256。
    pub fn restore_version(&self, doc_key: &str, version_no: u32) -> Result<Vec<u8>> {
        let target =
            self.index
                .get(doc_key, version_no)?
                .ok_or_else(|| BackupError::VersionNotFound {
                    doc_key: doc_key.to_string(),
                    version_no,
                })?;
        let anchor = self
            .index
            .nearest_anchor(doc_key, version_no)?
            .ok_or_else(|| BackupError::NoUsableAnchor {
                doc_key: doc_key.to_string(),
                version_no,
            })?;

        let mut content = self.read_snapshot_verified(&anchor)?;
        let mut current_hash = anchor.content_hash.clone();
        let mut current_no = anchor.version_no;

        if current_no != version_no {
            let chain = self
                .index
                .chain_between(doc_key, anchor.version_no, version_no)?;
            for row in chain {
                if row.version_no != current_no + 1 {
                    return Err(BackupError::Corrupt(format!(
                        "版本 #{current_no} 到 #{version_no} 之间的 Delta 链断裂（缺少 #{}）",
                        current_no + 1
                    )));
                }
                match row.kind {
                    VersionKind::Snapshot => {
                        content = self.read_snapshot_verified(&row)?;
                        current_hash = row.content_hash.clone();
                    }
                    VersionKind::Diff => {
                        if row.base_hash.as_deref() != Some(current_hash.as_str()) {
                            return Err(BackupError::Corrupt(format!(
                                "版本 #{} 的 base_hash 与前驱版本内容不一致",
                                row.version_no
                            )));
                        }
                        let delta = read_blob(&self.paths.blobs_dir, &row.blob_path)?;
                        content = apply_delta(&content, &delta)?;
                        let actual = sha256_hex(&content);
                        if actual != row.content_hash {
                            return Err(BackupError::ContentHashMismatch {
                                version_no: row.version_no,
                                expected: row.content_hash,
                                actual,
                            });
                        }
                        current_hash = row.content_hash.clone();
                    }
                }
                current_no = row.version_no;
            }
        }
        if current_no != version_no {
            return Err(BackupError::Corrupt(format!(
                "重建停在版本 #{current_no}，未达到目标版本 #{version_no}"
            )));
        }
        let actual = sha256_hex(&content);
        if actual != target.content_hash {
            return Err(BackupError::ContentHashMismatch {
                version_no,
                expected: target.content_hash,
                actual,
            });
        }
        Ok(content)
    }

    /// 将一个版本的内容解码为 UTF-8 文本（Markdown 版本内容）。
    pub fn restore_text(&self, doc_key: &str, version_no: u32) -> Result<String> {
        let bytes = self.restore_version(doc_key, version_no)?;
        String::from_utf8(bytes).map_err(|e| {
            BackupError::Corrupt(format!("版本 #{version_no} 的内容不是有效 UTF-8: {e}"))
        })
    }

    fn read_snapshot_verified(&self, row: &VersionMeta) -> Result<Vec<u8>> {
        if row.kind != VersionKind::Snapshot {
            return Err(BackupError::Corrupt(format!(
                "版本 #{} 不是锚点快照，无法作为重建基准",
                row.version_no
            )));
        }
        let content = read_blob(&self.paths.blobs_dir, &row.blob_path)?;
        let actual = sha256_hex(&content);
        if actual != row.content_hash {
            return Err(BackupError::ContentHashMismatch {
                version_no: row.version_no,
                expected: row.content_hash.clone(),
                actual,
            });
        }
        Ok(content)
    }

    fn write_snapshot_blob(&self, hash: &str, content: &[u8]) -> Result<(String, u64)> {
        let compressed = compress(content, self.config.retention.zstd_level)?;
        let name = snapshot_blob_name(hash);
        let stored = write_compressed_blob(&self.paths.blobs_dir, &name, &compressed)?;
        Ok((name, stored))
    }

    /// 尝试生成并写入 delta blob；压缩后超过原文比例阈值时返回 `None`，由调用方退化快照。
    fn try_write_diff_blob(
        &self,
        base: &[u8],
        content: &[u8],
        target_hash: &str,
    ) -> Result<Option<(String, u64)>> {
        let delta = make_delta(base, content)?;
        let compressed = compress(&delta, self.config.retention.zstd_level)?;
        let cap = self.config.retention.delta_size_ratio_cap;
        if compressed.len() as f64 > content.len() as f64 * cap {
            return Ok(None);
        }
        let name = diff_blob_name(target_hash);
        if blob_exists(&self.paths.blobs_dir, &name) {
            // 同一内容哈希在不同时间点回退/复现时，<hash>.diff.zst 可能已存在但基准不同；
            // 只有能由当前 base 还原出同一内容时才复用它，否则回退为快照，绝不覆盖旧 blob。
            let existing = read_blob(&self.paths.blobs_dir, &name)?;
            let matches = apply_delta(base, &existing)
                .map(|bytes| sha256_hex(&bytes) == target_hash)
                .unwrap_or(false);
            if matches {
                let stored = std::fs::metadata(self.paths.blob_file(&name))?.len();
                return Ok(Some((name, stored)));
            }
            return Ok(None);
        }
        let stored = write_compressed_blob(&self.paths.blobs_dir, &name, &compressed)?;
        Ok(Some((name, stored)))
    }

    /// 分层保留清理：超出硬上限或每天抽样丢弃的版本会被淘汰；若淘汰造成 Delta 链出现缺口，
    /// 先把仍在保留的版本重排成新的锚点/Delta 链，再删索引行，最后按引用计数清理 blob。
    fn apply_retention(&mut self, doc_key: &str) -> Result<()> {
        let all = self.index.versions_asc(doc_key)?;
        let keep = select_kept(&all, &self.config);
        self.apply_kept_versions(doc_key, &all, &keep)?;
        Ok(())
    }

    /// 按「仅保存最近 N 天」清理过期版本：删除 timestamp 早于截止时间的版本，
    /// 并像分层保留一样重排剩余版本的锚点/Delta 链、清理无引用 blob。
    /// 返回删除的版本总数。`days` 会被限制在 1..=36500。
    pub fn prune_older_than_days(&mut self, days: u32) -> Result<usize> {
        let days = days.clamp(1, 36500) as i64;
        let cutoff = now_unix_secs() - days * 86_400;
        let all = self.index.all_versions()?;
        let mut by_doc: HashMap<String, Vec<VersionMeta>> = HashMap::new();
        for v in all {
            by_doc.entry(v.doc_key.clone()).or_default().push(v);
        }
        let mut removed_total = 0usize;
        for (doc_key, rows) in by_doc {
            let keep: HashSet<u32> = rows
                .iter()
                .filter(|v| v.timestamp >= cutoff)
                .map(|v| v.version_no)
                .collect();
            if keep.len() == rows.len() {
                continue;
            }
            removed_total += rows.len() - keep.len();
            self.apply_kept_versions(&doc_key, &rows, &keep)?;
        }
        Ok(removed_total)
    }

    fn apply_kept_versions(
        &mut self,
        doc_key: &str,
        all: &[VersionMeta],
        keep: &HashSet<u32>,
    ) -> Result<()> {
        if keep.len() == all.len() {
            return Ok(());
        }
        let kept: Vec<VersionMeta> = all
            .iter()
            .filter(|v| keep.contains(&v.version_no))
            .cloned()
            .collect();
        let removed: Vec<VersionMeta> = all
            .iter()
            .filter(|v| !keep.contains(&v.version_no))
            .cloned()
            .collect();
        if kept.is_empty() {
            // 全部过期：直接删除索引，再按引用计数清掉不再被任何版本引用的 blob。
            let remove_ids: Vec<i64> = removed.iter().map(|v| v.id).collect();
            self.index.delete_versions(&remove_ids)?;
            self.prune_unreferenced_blobs()?;
            return Ok(());
        }

        // 先在旧链完整时把所有保留版本的内容还原出来，后续重排不依赖将被删除的版本。
        let mut kept_contents = Vec::with_capacity(kept.len());
        for row in &kept {
            kept_contents.push(self.restore_version(doc_key, row.version_no)?);
        }

        let mut updates = Vec::new();
        let mut prev: Option<(&VersionMeta, &Vec<u8>)> = None;
        for (row, content) in kept.iter().zip(kept_contents.iter()) {
            let mut new_kind = row.kind;
            let mut new_base = row.base_hash.clone();
            let mut new_blob = row.blob_path.clone();
            let mut new_stored = row.stored_size;
            let mut changed = false;

            if row.kind == VersionKind::Diff {
                let contiguous = prev
                    .as_ref()
                    .is_some_and(|(p, _)| p.version_no.checked_add(1) == Some(row.version_no));
                let base_matches = prev.as_ref().is_some_and(|(p, _)| {
                    row.base_hash.as_deref() == Some(p.content_hash.as_str())
                });
                if prev.is_none() || !contiguous || !base_matches {
                    let mut wrote_diff = false;
                    if let Some((prev_meta, prev_content)) = prev {
                        if let Some((name, stored)) =
                            self.try_write_diff_blob(prev_content, content, &row.content_hash)?
                        {
                            new_kind = VersionKind::Diff;
                            new_base = Some(prev_meta.content_hash.clone());
                            new_blob = name;
                            new_stored = stored;
                            wrote_diff = true;
                        }
                    }
                    if !wrote_diff {
                        let (name, stored) =
                            self.write_snapshot_blob(&row.content_hash, content)?;
                        new_kind = VersionKind::Snapshot;
                        new_base = None;
                        new_blob = name;
                        new_stored = stored;
                    }
                    changed = true;
                }
            }

            if changed {
                updates.push(StorageUpdate {
                    doc_key: doc_key.to_string(),
                    version_no: row.version_no,
                    kind: new_kind,
                    base_hash: new_base,
                    blob_path: new_blob,
                    stored_size: new_stored,
                });
            }
            prev = Some((row, content));
        }

        // 先写新 blob（上面已完成），再提交索引更新/删除事务，最后删未被引用的旧 blob。
        self.index.update_storage(&updates)?;
        let remove_ids: Vec<i64> = removed.iter().map(|v| v.id).collect();
        self.index.delete_versions(&remove_ids)?;
        self.prune_unreferenced_blobs()?;
        Ok(())
    }

    fn prune_unreferenced_blobs(&self) -> Result<()> {
        let (referenced_paths, referenced_bases) = self.index.referenced_blobs()?;
        let mut candidates = HashSet::new();
        for entry in std::fs::read_dir(&self.paths.blobs_dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            // 只收内容寻址的正式 blob；写盘中途残留的临时文件不在这里动。
            if !(name.ends_with(".snap.zst") || name.ends_with(".diff.zst")) {
                continue;
            }
            candidates.insert(name);
        }
        for blob in candidates {
            if referenced_paths.contains(&blob) {
                continue;
            }
            if referenced_bases.contains(blob_content_hash(&blob)) {
                continue;
            }
            let path = self.paths.blob_file(&blob);
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(BackupError::Io(e)),
            }
        }
        Ok(())
    }
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn local_day_key(timestamp: i64) -> String {
    DateTime::from_timestamp(timestamp, 0)
        .map(|dt| dt.with_timezone(&Local).format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| format!("day-{}", timestamp.div_euclid(86_400)))
}

/// 选出保留版本的 version_no：先受单文档硬上限限制，再在近期全留之外按自然日抽样。
fn select_kept(all: &[VersionMeta], cfg: &BackupConfig) -> HashSet<u32> {
    let max_versions = cfg.retention.max_versions_per_doc.max(1) as usize;
    let start = all.len().saturating_sub(max_versions);
    let candidates = &all[start..];
    let mut keep = HashSet::new();
    if candidates.is_empty() {
        return keep;
    }
    if !cfg.tiering.enabled {
        for v in candidates {
            keep.insert(v.version_no);
        }
        return keep;
    }

    let keep_recent = (cfg.tiering.keep_recent as usize)
        .max(1)
        .min(candidates.len());
    let split = candidates.len() - keep_recent;
    for v in &candidates[split..] {
        keep.insert(v.version_no);
    }

    let per_day = cfg.tiering.older_keep_per_day as usize;
    if per_day > 0 && split > 0 {
        let mut per_day_count: HashMap<String, usize> = HashMap::new();
        // 同一天内优先保留更接近近期的新版本。
        for v in candidates[..split].iter().rev() {
            let day = local_day_key(v.timestamp);
            let count = per_day_count.entry(day).or_insert(0);
            if *count < per_day {
                keep.insert(v.version_no);
                *count += 1;
            }
        }
    }
    if keep.is_empty() {
        keep.insert(candidates.last().unwrap().version_no);
    }
    keep
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::{RetentionConfig, TieringConfig};
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static N: AtomicU64 = AtomicU64::new(0);

    fn temp_root(tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "markd-backup-ver-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn open_with_config(root: &Path, cfg: BackupConfig) -> Versioning {
        let paths = BackupPaths::from_root(root.to_path_buf());
        paths.ensure().unwrap();
        paths.write_config(&cfg).unwrap();
        Versioning::open(root).unwrap()
    }

    fn doc(seed: usize, sections: usize) -> String {
        let mut s = String::new();
        for i in 0..sections {
            s.push_str(&format!(
                "## 第 {i} 节：Markdown 版本备份\n\n这是文档的第 {i} 个段落，基于种子 {seed} 生成，用于验证 delta 链与锚点快照恢复。\n\n- 条目 A{i}\n- 条目 B{i}\n\n"
            ));
        }
        s
    }

    fn json_config(cfg: &BackupConfig) -> String {
        // 通过 TOML 读写路径写配置，确保测试和真实用户配置一致。
        toml::to_string_pretty(cfg).unwrap()
    }

    fn make_config(anchor_interval: u32, max_versions: u32, tiering: bool) -> BackupConfig {
        BackupConfig {
            retention: RetentionConfig {
                anchor_interval,
                delta_size_ratio_cap: 0.8,
                max_versions_per_doc: max_versions,
                zstd_level: 3,
            },
            tiering: TieringConfig {
                enabled: tiering,
                keep_recent: 30,
                older_keep_per_day: 5,
            },
        }
    }

    #[test]
    fn prune_older_than_days_removes_expired_versions_and_keeps_chain_restorable() {
        let root = temp_root("age-prune");
        let mut store = open_with_config(&root, make_config(2, 100, false));
        let key_a = "doc-age-a";
        let key_b = "doc-age-b";
        let mut texts_a = Vec::new();
        for i in 1..=4usize {
            let text = doc(i, 3);
            store.save_new_version(key_a, text.as_bytes()).unwrap();
            texts_a.push(text);
        }
        for i in 1..=2usize {
            let text = doc(10 + i, 2);
            store.save_new_version(key_b, text.as_bytes()).unwrap();
        }
        let old_ts = now_unix_secs() - 100 * 86_400;
        {
            let conn = rusqlite::Connection::open(&store.paths().db_path).unwrap();
            conn.execute(
                "UPDATE versions SET timestamp = ?1 WHERE doc_key = ?2 AND version_no <= 2",
                rusqlite::params![old_ts, key_a],
            )
            .unwrap();
            conn.execute(
                "UPDATE versions SET timestamp = ?1 WHERE doc_key = ?2",
                rusqlite::params![old_ts, key_b],
            )
            .unwrap();
        }
        let removed = store.prune_older_than_days(90).unwrap();
        assert_eq!(removed, 4, "doc-a 的 2 个旧版本 + doc-b 的全部 2 个旧版本");
        let kept = store.list_versions(key_a).unwrap();
        assert_eq!(
            kept.iter().map(|v| v.version_no).collect::<Vec<_>>(),
            vec![4, 3]
        );
        assert_eq!(
            store.restore_version(key_a, 3).unwrap(),
            texts_a[2].as_bytes()
        );
        assert_eq!(
            store.restore_version(key_a, 4).unwrap(),
            texts_a[3].as_bytes()
        );
        assert!(store.list_versions(key_b).unwrap().is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn anchors_and_delta_chain_restore_every_version() {
        let root = temp_root("chain");
        let mut store = open_with_config(&root, make_config(3, 100, false));
        let key = "doc-a";
        let mut versions = Vec::new();
        for i in 1..=10usize {
            let text = doc(i, 8);
            let out = store.save_new_version(key, text.as_bytes()).unwrap();
            let meta = out.saved().expect("每次内容变化都应生成新版本").clone();
            assert_eq!(meta.version_no, i as u32);
            versions.push((meta.version_no, text));
        }
        let list = store.list_versions(key).unwrap();
        assert_eq!(list.len(), 10);
        // 默认按时间倒序、同秒按版本号倒序。
        assert_eq!(list[0].version_no, 10);
        // 第 1 个和 3/6/9 是锚点快照，其余为 delta。
        let by_no: HashMap<u32, _> = list.iter().map(|v| (v.version_no, v)).collect();
        for no in [1, 3, 6, 9] {
            assert_eq!(
                by_no[&no].kind,
                VersionKind::Snapshot,
                "版本 #{no} 应为锚点快照"
            );
            assert!(by_no[&no].base_hash.is_none());
        }
        for no in [2, 4, 5, 7, 8, 10] {
            assert_eq!(by_no[&no].kind, VersionKind::Diff, "版本 #{no} 应为 delta");
            assert!(by_no[&no].base_hash.is_some());
            assert!(by_no[&no].stored_size < by_no[&no].raw_size);
        }
        for (no, text) in &versions {
            assert_eq!(
                store.restore_version(key, *no).unwrap(),
                text.as_bytes(),
                "版本 #{no} 应能沿锚点与 delta 链准确恢复"
            );
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn duplicate_content_is_skipped() {
        let root = temp_root("dedup");
        let mut store = open_with_config(&root, make_config(10, 100, false));
        let key = "doc-dedup";
        assert!(matches!(
            store.save_new_version(key, b"same body").unwrap(),
            SaveOutcome::Saved(_)
        ));
        let second = store.save_new_version(key, b"same body").unwrap();
        assert_eq!(second, SaveOutcome::AlreadySaved);
        assert_eq!(store.list_versions(key).unwrap().len(), 1);
        // 改了内容再改回来会生成一个新版本，并与历史内容校验一致。
        let third = store.save_new_version(key, b"changed body").unwrap();
        assert!(third.saved().is_some());
        let fourth = store.save_new_version(key, b"same body").unwrap();
        assert!(fourth.saved().is_some());
        assert_eq!(store.list_versions(key).unwrap().len(), 3);
        assert_eq!(store.restore_version(key, 3).unwrap(), b"same body");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn delta_larger_than_cap_falls_back_to_snapshot() {
        let root = temp_root("cap");
        let cfg = BackupConfig {
            retention: RetentionConfig {
                anchor_interval: 10,
                delta_size_ratio_cap: 0.05,
                max_versions_per_doc: 100,
                zstd_level: 3,
            },
            tiering: TieringConfig {
                enabled: false,
                keep_recent: 30,
                older_keep_per_day: 5,
            },
        };
        let mut store = open_with_config(&root, cfg);
        // 两个内容完全不同且高熵的 4KB 块：delta 压缩后必然超过原文 5%。
        let mut a = vec![0u8; 4096];
        let mut b = vec![0u8; 4096];
        let mut x = 0x1234_5678usize;
        for i in 0..4096 {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            a[i] = (x >> 32) as u8;
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
            b[i] = (x >> 32) as u8;
        }
        let v1 = store.save_new_version("doc-cap", &a).unwrap();
        assert_eq!(v1.saved().unwrap().kind, VersionKind::Snapshot);
        let v2 = store.save_new_version("doc-cap", &b).unwrap();
        assert_eq!(
            v2.saved().unwrap().kind,
            VersionKind::Snapshot,
            "delta 压缩后超过原文 5% 应退化为快照"
        );
        assert_eq!(store.restore_version("doc-cap", 2).unwrap(), b);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn max_versions_evicts_oldest_and_rebuilds_restorable_anchor() {
        let root = temp_root("retention");
        let mut store = open_with_config(&root, make_config(10, 5, false));
        let key = "doc-retain";
        let mut latest = Vec::new();
        for i in 1..=8usize {
            let text = doc(i, 5);
            store.save_new_version(key, text.as_bytes()).unwrap();
            latest.push((i as u32, text));
        }
        let list = store.list_versions(key).unwrap();
        assert_eq!(list.len(), 5, "单文档版本数不得超过 max_versions_per_doc");
        assert_eq!(
            list.iter().map(|v| v.version_no).collect::<Vec<_>>(),
            vec![8, 7, 6, 5, 4]
        );
        let v4 = list.iter().find(|v| v.version_no == 4).unwrap();
        assert_eq!(
            v4.kind,
            VersionKind::Snapshot,
            "最旧保留版本必须被重排为可用锚点"
        );
        for (no, text) in &latest[3..] {
            assert_eq!(store.restore_version(key, *no).unwrap(), text.as_bytes());
        }
        assert!(matches!(
            store.restore_version(key, 1),
            Err(BackupError::VersionNotFound { .. })
        ));
        // 被淘汰版本独占的 blob 应已清理，目录里只留下仍被引用或可作为 base 的 blob。
        let (referenced, bases) = store.index.referenced_blobs().unwrap();
        let blob_files: Vec<String> = fs::read_dir(&store.paths.blobs_dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        for f in blob_files {
            assert!(
                referenced.contains(&f) || bases.contains(blob_content_hash(&f)),
                "发现未被引用的残留 blob: {f}"
            );
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn tiering_sampling_rebases_gapped_chain() {
        let root = temp_root("tiering");
        let mut base_cfg = BackupConfig {
            retention: RetentionConfig {
                anchor_interval: 10,
                delta_size_ratio_cap: 0.8,
                max_versions_per_doc: 100,
                zstd_level: 3,
            },
            tiering: TieringConfig {
                enabled: false,
                keep_recent: 2,
                older_keep_per_day: 1,
            },
        };
        let key = "doc-tier";
        let mut texts = Vec::new();
        {
            let mut store = open_with_config(&root, base_cfg.clone());
            for i in 1..=8usize {
                let text = doc(i, 4);
                store.save_new_version(key, text.as_bytes()).unwrap();
                texts.push(text);
            }
        }
        base_cfg.tiering.enabled = true;
        open_with_config(&root, base_cfg.clone());
        let mut store = Versioning::open(&root).unwrap();
        // 把 8 个版本改写成跨 3 天的历史时间戳：1..3 第 1 天，4..6 第 2 天，7..8 第 3 天。
        {
            let conn = rusqlite::Connection::open(&store.paths.db_path).unwrap();
            for no in 1..=8u32 {
                let day = if no <= 3 {
                    20_000
                } else if no <= 6 {
                    20_000 + 86_400
                } else {
                    20_000 + 2 * 86_400
                };
                conn.execute(
                    "UPDATE versions SET timestamp = ?1 WHERE doc_key = ?2 AND version_no = ?3",
                    rusqlite::params![day as i64 + no as i64, key, no as i64],
                )
                .unwrap();
            }
        }
        // 再存一个新版本（当天最新）触发清理：近期全留 2 个（9,8），
        // 更早每天留 1 个（第 3 天留 7，第 2 天留 6，第 1 天留 3）。
        let text9 = doc(9, 4);
        store.save_new_version(key, text9.as_bytes()).unwrap();
        texts.push(text9);
        let list = store.list_versions(key).unwrap();
        let nos: HashSet<u32> = list.iter().map(|v| v.version_no).collect();
        assert_eq!(nos, HashSet::from([3, 6, 7, 8, 9]));
        let all_asc = store.index.versions_asc(key).unwrap();
        // 清理后有缺口，首个保留版本必须变成锚点快照以保证 #6 / #8 等仍可恢复。
        assert_eq!(all_asc.first().unwrap().version_no, 3);
        assert_eq!(all_asc.first().unwrap().kind, VersionKind::Snapshot);
        for no in [3usize, 6, 7, 8, 9] {
            assert_eq!(
                store.restore_version(key, no as u32).unwrap(),
                texts[no - 1].as_bytes(),
                "分层清理后版本 #{no} 仍须可恢复"
            );
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn select_kept_respects_hard_cap_and_per_day_limit() {
        let cfg = BackupConfig {
            retention: RetentionConfig {
                anchor_interval: 10,
                delta_size_ratio_cap: 0.8,
                max_versions_per_doc: 12,
                zstd_level: 3,
            },
            tiering: TieringConfig {
                enabled: true,
                keep_recent: 3,
                older_keep_per_day: 2,
            },
        };
        let mut all = Vec::new();
        for no in 1..=15u32 {
            let day_offset = (no as i64 - 1) / 5; // 每 5 个版本一天
            all.push(VersionMeta {
                id: no as i64,
                doc_key: "k".into(),
                version_no: no,
                timestamp: 1_700_000_000 + day_offset * 86_400 + no as i64,
                kind: VersionKind::Diff,
                content_hash: format!("h{no}"),
                base_hash: None,
                blob_path: format!("h{no}.diff.zst"),
                raw_size: 10,
                stored_size: 5,
            });
        }
        let kept = select_kept(&all, &cfg);
        // 硬上限 12：先保留 4..15。近期 3 个 13,14,15 全留；
        // 更早按天保留最新 2 个：与近期同一天（第 3 天，11..15）留 11,12，
        // 第 2 天（6..10）留 9,10，第 1 天（4,5）留 4,5。
        assert_eq!(kept, HashSet::from([4, 5, 9, 10, 11, 12, 13, 14, 15]));
    }

    #[test]
    fn corrupt_diff_blob_reports_error_without_breaking_other_anchor_versions() {
        let root = temp_root("corrupt");
        let mut store = open_with_config(&root, make_config(5, 100, false));
        let key = "doc-corrupt";
        let mut texts = Vec::new();
        for i in 1..=7usize {
            let text = doc(i, 6);
            store.save_new_version(key, text.as_bytes()).unwrap();
            texts.push(text);
        }
        let v2 = store.index.get(key, 2).unwrap().unwrap();
        assert_eq!(v2.kind, VersionKind::Diff);
        // 破坏 #2 的 delta blob。
        fs::write(store.paths.blob_file(&v2.blob_path), b"corrupted").unwrap();
        let err = store.restore_version(key, 2).unwrap_err();
        assert!(
            matches!(
                err,
                BackupError::Corrupt(_) | BackupError::ContentHashMismatch { .. }
            ),
            "{err:?}"
        );
        // 锚点 #1 与之后的 #5 锚点版本仍可正常恢复；#6 链从 #5 开始不受 #2 破坏影响。
        assert_eq!(store.restore_version(key, 1).unwrap(), texts[0].as_bytes());
        assert_eq!(store.restore_version(key, 5).unwrap(), texts[4].as_bytes());
        assert_eq!(store.restore_version(key, 6).unwrap(), texts[5].as_bytes());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupt_snapshot_reports_content_hash_mismatch() {
        let root = temp_root("corrupt-snap");
        let mut store = open_with_config(&root, make_config(10, 100, false));
        let key = "doc-corrupt-snap";
        store.save_new_version(key, b"snapshot original").unwrap();
        let v1 = store.index.get(key, 1).unwrap().unwrap();
        // 用相同 zstd 编码但内容不同的字节覆盖 blob，时间戳等元数据不变。
        let wrong = compress(b"tampered content", 3).unwrap();
        fs::write(store.paths.blob_file(&v1.blob_path), wrong).unwrap();
        let err = store.restore_version(key, 1).unwrap_err();
        assert!(
            matches!(err, BackupError::ContentHashMismatch { version_no: 1, .. }),
            "{err:?}"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn reopen_survives_and_ignores_orphan_temp_files() {
        let root = temp_root("reopen");
        let key = "doc-reopen";
        let mut texts = Vec::new();
        {
            let mut store = open_with_config(&root, make_config(4, 100, false));
            for i in 1..=6usize {
                let text = doc(i, 4);
                store.save_new_version(key, text.as_bytes()).unwrap();
                texts.push(text);
            }
        }
        // 模拟写 blob / 配置时的断电残留临时文件：不应影响重新打开、列出与恢复。
        fs::write(
            root.join("blobs").join(".abc.snap.zst.tmp-1-2-3"),
            b"partial",
        )
        .unwrap();
        fs::write(root.join(".config.toml.tmp-1-2-3"), b"partial").unwrap();
        let store = Versioning::open(&root).unwrap();
        let list = store.list_versions(key).unwrap();
        assert_eq!(list.len(), 6);
        for i in 1..=6usize {
            assert_eq!(
                store.restore_version(key, i as u32).unwrap(),
                texts[i - 1].as_bytes()
            );
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn hundred_saves_save_more_than_sixty_percent_disk_space() {
        let root = temp_root("space");
        let cfg = BackupConfig {
            retention: RetentionConfig {
                anchor_interval: 10,
                delta_size_ratio_cap: 0.8,
                max_versions_per_doc: 200,
                zstd_level: 3,
            },
            tiering: TieringConfig {
                enabled: false,
                keep_recent: 30,
                older_keep_per_day: 5,
            },
        };
        let mut store = open_with_config(&root, cfg);
        let key = "doc-space";
        let base = doc(1, 120); // 约 20KB Markdown
        let mut raw_total: u64 = 0;
        let mut versions = Vec::new();
        let mut current = base.clone();
        for i in 1..=110u32 {
            if i > 1 {
                let marker = format!("<!-- edit {i} -->");
                if current.contains("<!-- edit") {
                    // 每次替换上一处末尾标记，模拟持续小改。
                    if let Some(pos) = current.rfind("<!-- edit") {
                        let end = current[pos..]
                            .find("-->")
                            .map(|p| pos + p + 3)
                            .unwrap_or(current.len());
                        current.replace_range(pos..end, &marker);
                    }
                } else {
                    current.push_str(&format!("\n{marker}\n"));
                }
                let edit_line = format!("新增第 {i} 次保存的增量句子，保持大部分正文不变。\n");
                let insert_at = current.find("\n\n").unwrap_or(0);
                current.insert_str(insert_at, &edit_line);
            }
            raw_total += current.len() as u64;
            let out = store.save_new_version(key, current.as_bytes()).unwrap();
            assert!(out.saved().is_some(), "第 {i} 次保存应产生新版本");
            if i % 17 == 0 || i == 1 || i == 110 {
                versions.push((i, current.clone()));
            }
        }
        let list = store.list_versions(key).unwrap();
        assert_eq!(list.len(), 110);
        let disk_total: u64 = fs::read_dir(&store.paths.blobs_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter_map(|e| e.metadata().ok())
            .map(|m| m.len())
            .sum();
        assert!(
            disk_total * 100 <= raw_total * 40,
            "110 次保存的 blob 占用应至少比全量原始字节节省 60%：disk={disk_total} raw={raw_total}"
        );
        let snapshots = list
            .iter()
            .filter(|v| v.kind == VersionKind::Snapshot)
            .count();
        assert!(
            snapshots >= 10,
            "每 10 个版本应有一个锚点，实际 {snapshots}"
        );
        for (no, text) in versions {
            assert_eq!(
                store.restore_version(key, no).unwrap(),
                text.as_bytes(),
                "版本 #{no} 应可恢复"
            );
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn config_toml_is_used_for_anchor_interval_and_ratio() {
        let root = temp_root("config");
        let paths = BackupPaths::from_root(root.clone());
        paths.ensure().unwrap();
        // 通过真实 config.toml 新建非默认配置：每 2 个版本一个锚点。
        let cfg = BackupConfig {
            retention: RetentionConfig {
                anchor_interval: 2,
                delta_size_ratio_cap: 0.8,
                max_versions_per_doc: 100,
                zstd_level: 1,
            },
            tiering: TieringConfig {
                enabled: false,
                keep_recent: 30,
                older_keep_per_day: 5,
            },
        };
        fs::write(&paths.config_path, json_config(&cfg)).unwrap();
        let mut store = Versioning::open(&root).unwrap();
        assert_eq!(store.config().retention.anchor_interval, 2);
        for i in 1..=4usize {
            store
                .save_new_version("doc-cfg", doc(i, 3).as_bytes())
                .unwrap();
        }
        let list = store.list_versions("doc-cfg").unwrap();
        let snaps: Vec<u32> = list
            .iter()
            .filter(|v| v.kind == VersionKind::Snapshot)
            .map(|v| v.version_no)
            .collect();
        assert_eq!(snaps, vec![4, 2, 1]);
        // 首个版本 + 每 2 个版本的锚点：1、2、4（默认 N=10 时只会有 #1 一个锚点）。
        let _ = fs::remove_dir_all(&root);
    }
}
