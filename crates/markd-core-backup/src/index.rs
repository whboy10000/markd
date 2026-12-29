//! SQLite 版本索引：表结构严格按设计规格，所有写入都在事务中完成。

use crate::error::{BackupError, Result};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VersionKind {
    Snapshot,
    Diff,
}

impl VersionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            VersionKind::Snapshot => "snapshot",
            VersionKind::Diff => "diff",
        }
    }

    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "snapshot" => Ok(VersionKind::Snapshot),
            "diff" => Ok(VersionKind::Diff),
            other => Err(BackupError::Corrupt(format!(
                "数据库中出现了未知版本类型: {other}"
            ))),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            VersionKind::Snapshot => "快照",
            VersionKind::Diff => "增量",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionMeta {
    pub id: i64,
    pub doc_key: String,
    pub version_no: u32,
    pub timestamp: i64,
    pub kind: VersionKind,
    pub content_hash: String,
    pub base_hash: Option<String>,
    pub blob_path: String,
    pub raw_size: u64,
    pub stored_size: u64,
}

/// 清理/重排 Delta 链时对单条版本记录的存储描述更新。
#[derive(Clone, Debug)]
pub struct StorageUpdate {
    pub doc_key: String,
    pub version_no: u32,
    pub kind: VersionKind,
    pub base_hash: Option<String>,
    pub blob_path: String,
    pub stored_size: u64,
}

pub struct Index {
    conn: Connection,
}

impl Index {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS versions (
                 id            INTEGER PRIMARY KEY AUTOINCREMENT,
                 doc_key       TEXT    NOT NULL,
                 version_no    INTEGER NOT NULL,
                 timestamp     INTEGER NOT NULL,
                 kind          TEXT    NOT NULL,
                 content_hash  TEXT    NOT NULL,
                 base_hash     TEXT,
                 blob_path     TEXT    NOT NULL,
                 raw_size      INTEGER NOT NULL,
                 stored_size   INTEGER NOT NULL,
                 UNIQUE(doc_key, version_no)
             );
             CREATE INDEX IF NOT EXISTS idx_doc_time ON versions(doc_key, timestamp);
             CREATE TABLE IF NOT EXISTS doc_paths (
                 doc_key TEXT PRIMARY KEY,
                 path    TEXT NOT NULL
             );",
        )?;
        Ok(Self { conn })
    }

    fn row_to_meta(row: &Row<'_>) -> rusqlite::Result<VersionMeta> {
        let kind: String = row.get("kind")?;
        let version_no: i64 = row.get("version_no")?;
        let raw_size: i64 = row.get("raw_size")?;
        let stored_size: i64 = row.get("stored_size")?;
        Ok(VersionMeta {
            id: row.get("id")?,
            doc_key: row.get("doc_key")?,
            version_no: u32::try_from(version_no).unwrap_or(0),
            timestamp: row.get("timestamp")?,
            kind: VersionKind::parse(&kind).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    4,
                    rusqlite::types::Type::Text,
                    Box::new(std::io::Error::other(e.to_string())),
                )
            })?,
            content_hash: row.get("content_hash")?,
            base_hash: row.get("base_hash")?,
            blob_path: row.get("blob_path")?,
            raw_size: u64::try_from(raw_size).unwrap_or(0),
            stored_size: u64::try_from(stored_size).unwrap_or(0),
        })
    }

    pub fn latest(&self, doc_key: &str) -> Result<Option<VersionMeta>> {
        let row = self
            .conn
            .query_row(
                "SELECT id, doc_key, version_no, timestamp, kind, content_hash, base_hash,
                        blob_path, raw_size, stored_size
                 FROM versions WHERE doc_key = ?1
                 ORDER BY version_no DESC LIMIT 1",
                params![doc_key],
                Self::row_to_meta,
            )
            .optional()?;
        Ok(row)
    }

    pub fn get(&self, doc_key: &str, version_no: u32) -> Result<Option<VersionMeta>> {
        let row = self
            .conn
            .query_row(
                "SELECT id, doc_key, version_no, timestamp, kind, content_hash, base_hash,
                        blob_path, raw_size, stored_size
                 FROM versions WHERE doc_key = ?1 AND version_no = ?2",
                params![doc_key, version_no as i64],
                Self::row_to_meta,
            )
            .optional()?;
        Ok(row)
    }

    /// 按 timestamp 倒序返回版本元数据，供 UI 列表展示。
    pub fn list_versions(&self, doc_key: &str) -> Result<Vec<VersionMeta>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, doc_key, version_no, timestamp, kind, content_hash, base_hash,
                    blob_path, raw_size, stored_size
             FROM versions WHERE doc_key = ?1
             ORDER BY timestamp DESC, version_no DESC",
        )?;
        let rows = stmt
            .query_map(params![doc_key], Self::row_to_meta)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    fn versions_by_sql(&self, sql: &str, p1: &str, p2: Option<i64>) -> Result<Vec<VersionMeta>> {
        let mut stmt = self.conn.prepare(sql)?;
        let rows = match p2 {
            Some(n) => stmt
                .query_map(params![p1, n], Self::row_to_meta)?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            None => stmt
                .query_map(params![p1], Self::row_to_meta)?
                .collect::<rusqlite::Result<Vec<_>>>()?,
        };
        Ok(rows)
    }

    pub fn versions_asc(&self, doc_key: &str) -> Result<Vec<VersionMeta>> {
        self.versions_by_sql(
            "SELECT id, doc_key, version_no, timestamp, kind, content_hash, base_hash,
                    blob_path, raw_size, stored_size
             FROM versions WHERE doc_key = ?1 ORDER BY version_no ASC",
            doc_key,
            None,
        )
    }

    /// 记住文档键对应的源文件路径，备份中心据此展示真实文件名并定位恢复目标。
    pub fn remember_doc_path(&mut self, doc_key: &str, path: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO doc_paths(doc_key, path) VALUES (?1, ?2)
             ON CONFLICT(doc_key) DO UPDATE SET path = excluded.path",
            params![doc_key, path],
        )?;
        Ok(())
    }

    /// 返回所有曾经记录过的 `doc_key -> 源文件路径` 映射。
    pub fn doc_paths(&self) -> Result<std::collections::HashMap<String, String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT doc_key, path FROM doc_paths ORDER BY doc_key ASC")?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.into_iter().collect())
    }

    pub fn all_versions(&self) -> Result<Vec<VersionMeta>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, doc_key, version_no, timestamp, kind, content_hash, base_hash,
                    blob_path, raw_size, stored_size
             FROM versions ORDER BY doc_key ASC, version_no ASC",
        )?;
        let rows = stmt
            .query_map([], Self::row_to_meta)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 找到 <= `version_no` 的最近一个锚点快照。
    pub fn nearest_anchor(&self, doc_key: &str, version_no: u32) -> Result<Option<VersionMeta>> {
        let row = self
            .conn
            .query_row(
                "SELECT id, doc_key, version_no, timestamp, kind, content_hash, base_hash,
                        blob_path, raw_size, stored_size
                 FROM versions
                 WHERE doc_key = ?1 AND kind = 'snapshot' AND version_no <= ?2
                 ORDER BY version_no DESC LIMIT 1",
                params![doc_key, version_no as i64],
                Self::row_to_meta,
            )
            .optional()?;
        Ok(row)
    }

    /// 返回 `(after, through]` 之间的版本，按版本号升序，用于沿 Delta 链重建。
    pub fn chain_between(
        &self,
        doc_key: &str,
        after: u32,
        through: u32,
    ) -> Result<Vec<VersionMeta>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, doc_key, version_no, timestamp, kind, content_hash, base_hash,
                    blob_path, raw_size, stored_size
             FROM versions
             WHERE doc_key = ?1 AND version_no > ?2 AND version_no <= ?3
             ORDER BY version_no ASC",
        )?;
        let rows = stmt
            .query_map(
                params![doc_key, after as i64, through as i64],
                Self::row_to_meta,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 插入一条版本记录，返回 SQLite 分配的 id。整条写入在事务里完成。
    pub fn insert_version(&mut self, v: &VersionMeta) -> Result<i64> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO versions
                (doc_key, version_no, timestamp, kind, content_hash, base_hash,
                 blob_path, raw_size, stored_size)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                v.doc_key,
                v.version_no as i64,
                v.timestamp,
                v.kind.as_str(),
                v.content_hash,
                v.base_hash,
                v.blob_path,
                v.raw_size as i64,
                v.stored_size as i64
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.commit()?;
        Ok(id)
    }

    /// 在一个事务里批量更新存储描述（Delta 链重排）。
    pub fn update_storage(&mut self, updates: &[StorageUpdate]) -> Result<()> {
        if updates.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        for u in updates {
            let changed = tx.execute(
                "UPDATE versions
                 SET kind = ?3, base_hash = ?4, blob_path = ?5, stored_size = ?6
                 WHERE doc_key = ?1 AND version_no = ?2",
                params![
                    u.doc_key,
                    u.version_no as i64,
                    u.kind.as_str(),
                    u.base_hash,
                    u.blob_path,
                    u.stored_size as i64
                ],
            )?;
            if changed != 1 {
                return Err(BackupError::VersionNotFound {
                    doc_key: u.doc_key.clone(),
                    version_no: u.version_no,
                });
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// 在一个事务里删除一组版本记录。
    pub fn delete_versions(&mut self, ids: &[i64]) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        for id in ids {
            tx.execute("DELETE FROM versions WHERE id = ?1", params![id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// 全库仍在使用的 blob 文件名与作为 delta base 的内容哈希（引用计数用）。
    pub fn referenced_blobs(&self) -> Result<(HashSet<String>, HashSet<String>)> {
        let mut paths = HashSet::new();
        let mut bases = HashSet::new();
        let mut stmt = self
            .conn
            .prepare("SELECT blob_path, base_hash FROM versions")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let path: String = row.get(0)?;
            paths.insert(path);
            let base: Option<String> = row.get(1)?;
            if let Some(base) = base {
                bases.insert(base);
            }
        }
        Ok((paths, bases))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static N: AtomicU64 = AtomicU64::new(0);

    fn meta(doc: &str, no: u32, kind: VersionKind, ts: i64) -> VersionMeta {
        VersionMeta {
            id: 0,
            doc_key: doc.to_string(),
            version_no: no,
            timestamp: ts,
            kind,
            content_hash: format!("hash{no}"),
            base_hash: (kind == VersionKind::Diff).then(|| format!("hash{}", no - 1)),
            blob_path: format!("hash{no}.blob.zst"),
            raw_size: 100,
            stored_size: 30,
        }
    }

    #[test]
    fn schema_roundtrip_and_queries() {
        let root = std::env::temp_dir().join(format!(
            "markd-backup-index-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        let mut idx = Index::open(&root.join("versions.db")).unwrap();
        idx.insert_version(&meta("d1", 1, VersionKind::Snapshot, 100))
            .unwrap();
        idx.insert_version(&meta("d1", 2, VersionKind::Diff, 200))
            .unwrap();
        idx.insert_version(&meta("d1", 3, VersionKind::Diff, 300))
            .unwrap();
        assert_eq!(idx.latest("d1").unwrap().unwrap().version_no, 3);
        let list = idx.list_versions("d1").unwrap();
        assert_eq!(
            list.iter().map(|v| v.version_no).collect::<Vec<_>>(),
            vec![3, 2, 1]
        );
        let anchor = idx.nearest_anchor("d1", 3).unwrap().unwrap();
        assert_eq!(anchor.version_no, 1);
        let chain = idx.chain_between("d1", 1, 3).unwrap();
        assert_eq!(
            chain.iter().map(|v| v.version_no).collect::<Vec<_>>(),
            vec![2, 3]
        );
        let (paths, bases) = idx.referenced_blobs().unwrap();
        assert_eq!(paths.len(), 3);
        assert!(bases.contains("hash1"));
        let id = idx.latest("d1").unwrap().unwrap().id;
        idx.delete_versions(&[id]).unwrap();
        assert_eq!(idx.list_versions("d1").unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }
}
