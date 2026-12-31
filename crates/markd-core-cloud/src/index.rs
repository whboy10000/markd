//! 本地状态索引（`~/.markd/cloud/index.db`，SQLite）。
//!
//! 记录每个云盘配置下「云端已知状态 + 本地工作副本状态」：
//! - `hash / rev`：最近一次与云端一致时的云端哈希与版本；
//! - `local_hash / local_mtime_ms`：本地工作副本最近一次被校验/写入时的哈希与 mtime；
//! - `dirty`：本地在同步后被改过（保存钩子置位）；
//! - `cursor`：增量变更游标（`meta` 表）。

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::Result;
use crate::model::{CloudFileMeta, FileKind};

/// 本地索引条目。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndexEntry {
    pub provider_id: String,
    pub file_id: String,
    pub parent: String,
    pub name: String,
    pub size: u64,
    pub hash: String,
    pub rev: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
    pub is_dir: bool,
    /// 本地工作副本内容哈希（`""` 表示还没有工作副本）。
    pub local_hash: String,
    /// 计算 `local_hash` 时本地文件的 mtime（毫秒）。
    pub local_mtime_ms: i64,
    /// 本地有未上传的修改。
    pub dirty: bool,
    pub last_sync_ms: i64,
}

impl IndexEntry {
    pub fn rel_path(&self) -> String {
        crate::model::join_rel(&self.parent, &self.name)
    }

    pub fn from_meta(provider_id: &str, meta: &CloudFileMeta) -> Self {
        Self {
            provider_id: provider_id.to_string(),
            file_id: meta.file_id.clone(),
            parent: meta.parent.clone(),
            name: meta.name.clone(),
            size: meta.size,
            hash: meta.hash.clone(),
            rev: meta.rev,
            updated_at_ms: meta.updated_at_ms,
            deleted: meta.deleted,
            is_dir: meta.is_dir(),
            ..Default::default()
        }
    }

    pub fn has_local_copy(&self) -> bool {
        !self.is_dir && !self.local_hash.is_empty()
    }

    /// 索引条目 → 云端元数据视图。
    pub fn to_meta(&self) -> CloudFileMeta {
        CloudFileMeta {
            file_id: self.file_id.clone(),
            parent: self.parent.clone(),
            name: self.name.clone(),
            size: self.size,
            hash: self.hash.clone(),
            rev: self.rev,
            updated_at_ms: self.updated_at_ms,
            deleted: self.deleted,
            kind: if self.is_dir {
                FileKind::Dir
            } else {
                FileKind::File
            },
        }
    }
}

/// 主云盘文件与某个备份云盘文件之间的镜像映射。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MirrorEntry {
    pub primary_provider: String,
    pub primary_file_id: String,
    pub target_provider: String,
    /// 备份云盘自己的 `file_id`（不同服务器命名空间独立）。
    pub target_file_id: Option<String>,
    pub rel_path: String,
    pub hash: String,
    pub rev: i64,
    pub updated_at_ms: i64,
}

/// 多服务器备份的复制任务（outbox）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplicationJob {
    pub job_id: String,
    pub primary_provider: String,
    pub primary_file_id: String,
    pub target_provider: String,
    /// upsert / mkdir / rename / delete
    pub op: String,
    pub rel_path: String,
    pub prev_rel_path: String,
    pub name: String,
    pub payload_hash: String,
    pub state: String,
    pub attempts: i64,
    pub next_retry_ms: i64,
    pub last_error: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

pub struct Index {
    conn: Mutex<Connection>,
}

impl Index {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        let idx = Self {
            conn: Mutex::new(conn),
        };
        idx.migrate()?;
        Ok(idx)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let idx = Self {
            conn: Mutex::new(conn),
        };
        idx.migrate()?;
        Ok(idx)
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| crate::error::CloudError::Sqlite("索引锁中毒".into()))
    }

    fn migrate(&self) -> Result<()> {
        let c = self.lock()?;
        c.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS files (
                provider_id TEXT NOT NULL,
                file_id TEXT NOT NULL,
                parent TEXT NOT NULL DEFAULT '',
                name TEXT NOT NULL DEFAULT '',
                size INTEGER NOT NULL DEFAULT 0,
                hash TEXT NOT NULL DEFAULT '',
                rev INTEGER NOT NULL DEFAULT 0,
                updated_at_ms INTEGER NOT NULL DEFAULT 0,
                deleted INTEGER NOT NULL DEFAULT 0,
                is_dir INTEGER NOT NULL DEFAULT 0,
                local_hash TEXT NOT NULL DEFAULT '',
                local_mtime_ms INTEGER NOT NULL DEFAULT 0,
                dirty INTEGER NOT NULL DEFAULT 0,
                last_sync_ms INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (provider_id, file_id)
            );
            CREATE INDEX IF NOT EXISTS idx_files_rel ON files(provider_id, parent, name);
            CREATE TABLE IF NOT EXISTS mirror_map (
                primary_provider TEXT NOT NULL,
                primary_file_id TEXT NOT NULL,
                target_provider TEXT NOT NULL,
                target_file_id TEXT,
                rel_path TEXT NOT NULL DEFAULT '',
                hash TEXT NOT NULL DEFAULT '',
                rev INTEGER NOT NULL DEFAULT 0,
                updated_at_ms INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (primary_provider, primary_file_id, target_provider)
            );
            CREATE TABLE IF NOT EXISTS replication_jobs (
                job_id TEXT PRIMARY KEY,
                primary_provider TEXT NOT NULL,
                primary_file_id TEXT NOT NULL,
                target_provider TEXT NOT NULL,
                op TEXT NOT NULL,
                rel_path TEXT NOT NULL DEFAULT '',
                prev_rel_path TEXT NOT NULL DEFAULT '',
                name TEXT NOT NULL DEFAULT '',
                payload_hash TEXT NOT NULL DEFAULT '',
                state TEXT NOT NULL DEFAULT 'pending',
                attempts INTEGER NOT NULL DEFAULT 0,
                next_retry_ms INTEGER NOT NULL DEFAULT 0,
                last_error TEXT NOT NULL DEFAULT '',
                created_at_ms INTEGER NOT NULL DEFAULT 0,
                updated_at_ms INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_rep_jobs_due ON replication_jobs(state, next_retry_ms);
            "#,
        )?;
        Ok(())
    }

    // ── meta ────────────────────────────────────────────────────────────

    pub fn meta_get(&self, key: &str) -> Result<Option<String>> {
        let c = self.lock()?;
        let v: Option<String> = c
            .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(v)
    }

    pub fn meta_set(&self, key: &str, value: &str) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "INSERT INTO meta(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn cursor(&self, provider_id: &str) -> Result<i64> {
        Ok(self
            .meta_get(&format!("cursor:{provider_id}"))?
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0))
    }

    pub fn set_cursor(&self, provider_id: &str, cursor: i64) -> Result<()> {
        self.meta_set(&format!("cursor:{provider_id}"), &cursor.to_string())
    }

    pub fn workspace_json(&self, provider_id: &str) -> Result<Option<String>> {
        self.meta_get(&format!("workspace:{provider_id}"))
    }

    pub fn set_workspace_json(&self, provider_id: &str, json: &str) -> Result<()> {
        self.meta_set(&format!("workspace:{provider_id}"), json)
    }

    // ── files ───────────────────────────────────────────────────────────

    fn row_to_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<IndexEntry> {
        Ok(IndexEntry {
            provider_id: row.get(0)?,
            file_id: row.get(1)?,
            parent: row.get(2)?,
            name: row.get(3)?,
            size: row.get::<_, i64>(4)? as u64,
            hash: row.get(5)?,
            rev: row.get(6)?,
            updated_at_ms: row.get(7)?,
            deleted: row.get::<_, i64>(8)? != 0,
            is_dir: row.get::<_, i64>(9)? != 0,
            local_hash: row.get(10)?,
            local_mtime_ms: row.get(11)?,
            dirty: row.get::<_, i64>(12)? != 0,
            last_sync_ms: row.get(13)?,
        })
    }

    const COLS: &'static str = "provider_id, file_id, parent, name, size, hash, rev, updated_at_ms, deleted, is_dir, local_hash, local_mtime_ms, dirty, last_sync_ms";

    pub fn get(&self, provider_id: &str, file_id: &str) -> Result<Option<IndexEntry>> {
        let c = self.lock()?;
        let e = c
            .query_row(
                &format!(
                    "SELECT {} FROM files WHERE provider_id = ?1 AND file_id = ?2",
                    Self::COLS
                ),
                params![provider_id, file_id],
                Self::row_to_entry,
            )
            .optional()?;
        Ok(e)
    }

    pub fn all(&self, provider_id: &str) -> Result<Vec<IndexEntry>> {
        let c = self.lock()?;
        let mut stmt = c.prepare(&format!(
            "SELECT {} FROM files WHERE provider_id = ?1 ORDER BY parent, name",
            Self::COLS
        ))?;
        let rows = stmt.query_map(params![provider_id], Self::row_to_entry)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// 插入或更新条目（保留已有的本地状态字段：调用方传入完整条目）。
    pub fn put(&self, e: &IndexEntry) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            r#"INSERT INTO files (provider_id, file_id, parent, name, size, hash, rev, updated_at_ms, deleted, is_dir, local_hash, local_mtime_ms, dirty, last_sync_ms)
               VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
               ON CONFLICT(provider_id, file_id) DO UPDATE SET
                 parent = excluded.parent, name = excluded.name, size = excluded.size, hash = excluded.hash,
                 rev = excluded.rev, updated_at_ms = excluded.updated_at_ms, deleted = excluded.deleted,
                 is_dir = excluded.is_dir, local_hash = excluded.local_hash, local_mtime_ms = excluded.local_mtime_ms,
                 dirty = excluded.dirty, last_sync_ms = excluded.last_sync_ms"#,
            params![
                e.provider_id,
                e.file_id,
                e.parent,
                e.name,
                e.size as i64,
                e.hash,
                e.rev,
                e.updated_at_ms,
                e.deleted as i64,
                e.is_dir as i64,
                e.local_hash,
                e.local_mtime_ms,
                e.dirty as i64,
                e.last_sync_ms,
            ],
        )?;
        Ok(())
    }

    /// 只更新本地工作副本状态（不动云端字段）。
    pub fn set_local_state(
        &self,
        provider_id: &str,
        file_id: &str,
        local_hash: &str,
        local_mtime_ms: i64,
        dirty: bool,
    ) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "UPDATE files SET local_hash = ?3, local_mtime_ms = ?4, dirty = ?5 WHERE provider_id = ?1 AND file_id = ?2",
            params![provider_id, file_id, local_hash, local_mtime_ms, dirty as i64],
        )?;
        Ok(())
    }

    /// 保存钩子：把文件标成「本地已改」。
    pub fn mark_dirty(&self, provider_id: &str, file_id: &str, mtime_ms: i64) -> Result<bool> {
        let c = self.lock()?;
        let n = c.execute(
            "UPDATE files SET dirty = 1, local_mtime_ms = ?3 WHERE provider_id = ?1 AND file_id = ?2",
            params![provider_id, file_id, mtime_ms],
        )?;
        Ok(n > 0)
    }

    /// 清掉本地工作副本记录（例如缓存被清理）。
    pub fn clear_local(&self, provider_id: &str) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "UPDATE files SET local_hash = '', local_mtime_ms = 0 WHERE provider_id = ?1",
            params![provider_id],
        )?;
        Ok(())
    }

    pub fn dirty_files(&self, provider_id: &str) -> Result<Vec<IndexEntry>> {
        let c = self.lock()?;
        let mut stmt = c.prepare(&format!(
            "SELECT {} FROM files WHERE provider_id = ?1 AND dirty = 1 ORDER BY updated_at_ms",
            Self::COLS
        ))?;
        let rows = stmt.query_map(params![provider_id], Self::row_to_entry)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ── 多服务器备份：镜像映射（mirror_map） ─────────────────────────────

    pub fn mirror_get(
        &self,
        primary_provider: &str,
        primary_file_id: &str,
        target_provider: &str,
    ) -> Result<Option<MirrorEntry>> {
        let c = self.lock()?;
        Ok(c.query_row(
            "SELECT primary_provider, primary_file_id, target_provider, target_file_id, rel_path, hash, rev, updated_at_ms
             FROM mirror_map WHERE primary_provider = ?1 AND primary_file_id = ?2 AND target_provider = ?3",
            params![primary_provider, primary_file_id, target_provider],
            |r| {
                Ok(MirrorEntry {
                    primary_provider: r.get(0)?,
                    primary_file_id: r.get(1)?,
                    target_provider: r.get(2)?,
                    target_file_id: r.get(3)?,
                    rel_path: r.get(4)?,
                    hash: r.get(5)?,
                    rev: r.get(6)?,
                    updated_at_ms: r.get(7)?,
                })
            },
        )
        .optional()?)
    }

    pub fn mirror_put(&self, m: &MirrorEntry) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "INSERT INTO mirror_map (primary_provider, primary_file_id, target_provider, target_file_id, rel_path, hash, rev, updated_at_ms)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(primary_provider, primary_file_id, target_provider) DO UPDATE SET
               target_file_id = excluded.target_file_id, rel_path = excluded.rel_path,
               hash = excluded.hash, rev = excluded.rev, updated_at_ms = excluded.updated_at_ms",
            params![
                m.primary_provider,
                m.primary_file_id,
                m.target_provider,
                m.target_file_id,
                m.rel_path,
                m.hash,
                m.rev,
                m.updated_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn mirror_remove(
        &self,
        primary_provider: &str,
        primary_file_id: &str,
        target_provider: &str,
    ) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "DELETE FROM mirror_map WHERE primary_provider = ?1 AND primary_file_id = ?2 AND target_provider = ?3",
            params![primary_provider, primary_file_id, target_provider],
        )?;
        Ok(())
    }

    /// 删除某个主云盘文件/目录在备份端对应的所有映射（目录会连带子孙）。
    pub fn mirror_remove_tree(
        &self,
        primary_provider: &str,
        primary_file_id: &str,
        rel_path: &str,
        target_provider: &str,
    ) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "DELETE FROM mirror_map WHERE primary_provider = ?1 AND target_provider = ?2 AND (primary_file_id = ?3 OR rel_path LIKE ?4)",
            params![primary_provider, target_provider, primary_file_id, format!("{rel_path}/%")],
        )?;
        Ok(())
    }

    /// 主云盘目录重命名/移动后，把备份映射中的相对路径前缀一起改掉。
    pub fn mirror_rename_prefix(
        &self,
        primary_provider: &str,
        target_provider: &str,
        old_prefix: &str,
        new_prefix: &str,
    ) -> Result<()> {
        let c = self.lock()?;
        let old_prefix = old_prefix.trim_matches('/');
        let new_prefix = new_prefix.trim_matches('/');
        if old_prefix.is_empty() || old_prefix == new_prefix {
            return Ok(());
        }
        c.execute(
            "UPDATE mirror_map SET rel_path = ?4 || substr(rel_path, ?5) WHERE primary_provider = ?1 AND target_provider = ?2 AND rel_path LIKE ?3",
            params![primary_provider, target_provider, format!("{old_prefix}/%"), new_prefix, old_prefix.len() as i64 + 1],
        )?;
        Ok(())
    }

    // ── 多服务器备份：复制任务 outbox（replication_jobs） ───────────────

    /// 入队一条复制任务；同一主文件 × 同一目标已有待执行/失败任务时用最新任务替换，避免积压。
    #[allow(clippy::too_many_arguments)]
    pub fn rep_enqueue(
        &self,
        primary_provider: &str,
        primary_file_id: &str,
        target_provider: &str,
        op: &str,
        rel_path: &str,
        prev_rel_path: &str,
        name: &str,
        payload_hash: &str,
        now_ms: i64,
    ) -> Result<String> {
        let c = self.lock()?;
        c.execute(
            "DELETE FROM replication_jobs WHERE primary_provider = ?1 AND primary_file_id = ?2 AND target_provider = ?3 AND state IN ('pending','failed')",
            params![primary_provider, primary_file_id, target_provider],
        )?;
        let id = uuid::Uuid::new_v4().to_string();
        c.execute(
            "INSERT INTO replication_jobs (job_id, primary_provider, primary_file_id, target_provider, op, rel_path, prev_rel_path, name, payload_hash, state, attempts, next_retry_ms, last_error, created_at_ms, updated_at_ms)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'pending',0,0,'',?10,?10)",
            params![
                id,
                primary_provider,
                primary_file_id,
                target_provider,
                op,
                rel_path,
                prev_rel_path,
                name,
                payload_hash,
                now_ms,
            ],
        )?;
        Ok(id)
    }

    fn row_to_rep_job(r: &rusqlite::Row<'_>) -> rusqlite::Result<ReplicationJob> {
        Ok(ReplicationJob {
            job_id: r.get(0)?,
            primary_provider: r.get(1)?,
            primary_file_id: r.get(2)?,
            target_provider: r.get(3)?,
            op: r.get(4)?,
            rel_path: r.get(5)?,
            prev_rel_path: r.get(6)?,
            name: r.get(7)?,
            payload_hash: r.get(8)?,
            state: r.get(9)?,
            attempts: r.get(10)?,
            next_retry_ms: r.get(11)?,
            last_error: r.get(12)?,
            created_at_ms: r.get(13)?,
            updated_at_ms: r.get(14)?,
        })
    }

    const REP_COLS: &'static str = "job_id, primary_provider, primary_file_id, target_provider, op, rel_path, prev_rel_path, name, payload_hash, state, attempts, next_retry_ms, last_error, created_at_ms, updated_at_ms";

    pub fn rep_jobs_due(&self, now_ms: i64, limit: usize) -> Result<Vec<ReplicationJob>> {
        let c = self.lock()?;
        let mut stmt = c.prepare(&format!(
            "SELECT {} FROM replication_jobs WHERE state IN ('pending','failed') AND next_retry_ms <= ?1 ORDER BY created_at_ms, job_id LIMIT ?2",
            Self::REP_COLS
        ))?;
        let rows = stmt.query_map(params![now_ms, limit as i64], Self::row_to_rep_job)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn rep_all_pending(&self, limit: usize) -> Result<Vec<ReplicationJob>> {
        let c = self.lock()?;
        let mut stmt = c.prepare(&format!(
            "SELECT {} FROM replication_jobs WHERE state IN ('pending','failed') ORDER BY created_at_ms, job_id LIMIT ?1",
            Self::REP_COLS
        ))?;
        let rows = stmt.query_map(params![limit as i64], Self::row_to_rep_job)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn rep_mark_running(&self, job_id: &str, now_ms: i64) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "UPDATE replication_jobs SET state = 'running', updated_at_ms = ?2 WHERE job_id = ?1",
            params![job_id, now_ms],
        )?;
        Ok(())
    }

    pub fn rep_mark_failed(
        &self,
        job_id: &str,
        error: &str,
        attempts: i64,
        next_retry_ms: i64,
        now_ms: i64,
    ) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "UPDATE replication_jobs SET state = 'failed', attempts = ?2, last_error = ?3, next_retry_ms = ?4, updated_at_ms = ?5 WHERE job_id = ?1",
            params![job_id, attempts, error, next_retry_ms, now_ms],
        )?;
        Ok(())
    }

    pub fn rep_remove(&self, job_id: &str) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "DELETE FROM replication_jobs WHERE job_id = ?1",
            params![job_id],
        )?;
        Ok(())
    }

    pub fn rep_remove_for_target(&self, target_provider: &str) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "DELETE FROM replication_jobs WHERE target_provider = ?1",
            params![target_provider],
        )?;
        Ok(())
    }

    pub fn rep_reset_running(&self) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "UPDATE replication_jobs SET state = 'pending' WHERE state = 'running'",
            [],
        )?;
        Ok(())
    }

    pub fn rep_retry_all_failed(&self, now_ms: i64) -> Result<usize> {
        let c = self.lock()?;
        let n = c.execute(
            "UPDATE replication_jobs SET state = 'pending', next_retry_ms = 0, updated_at_ms = ?1 WHERE state = 'failed'",
            params![now_ms],
        )?;
        Ok(n)
    }

    pub fn rep_counts(&self) -> Result<(usize, usize)> {
        let c = self.lock()?;
        let pending: i64 = c.query_row(
            "SELECT COUNT(*) FROM replication_jobs WHERE state IN ('pending','running')",
            [],
            |r| r.get(0),
        )?;
        let failed: i64 = c.query_row(
            "SELECT COUNT(*) FROM replication_jobs WHERE state = 'failed'",
            [],
            |r| r.get(0),
        )?;
        Ok((pending.max(0) as usize, failed.max(0) as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CloudFileMeta, FileKind};

    #[test]
    fn put_get_and_dirty_roundtrip() {
        let idx = Index::open_in_memory().unwrap();
        let meta = CloudFileMeta {
            file_id: "f1".into(),
            parent: "工作".into(),
            name: "a.md".into(),
            size: 5,
            hash: "h1".into(),
            rev: 2,
            updated_at_ms: 100,
            deleted: false,
            kind: FileKind::File,
        };
        let mut e = IndexEntry::from_meta("p1", &meta);
        e.local_hash = "lh".into();
        idx.put(&e).unwrap();
        let got = idx.get("p1", "f1").unwrap().unwrap();
        assert_eq!(got, e);
        assert!(idx.mark_dirty("p1", "f1", 123).unwrap());
        let d = idx.dirty_files("p1").unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].local_mtime_ms, 123);
        idx.set_local_state("p1", "f1", "lh2", 456, false).unwrap();
        let got = idx.get("p1", "f1").unwrap().unwrap();
        assert_eq!(got.local_hash, "lh2");
        assert!(!got.dirty);
        assert!(idx.get("p2", "f1").unwrap().is_none());
        idx.set_cursor("p1", 42).unwrap();
        assert_eq!(idx.cursor("p1").unwrap(), 42);
        assert_eq!(idx.cursor("p2").unwrap(), 0);
    }
}
