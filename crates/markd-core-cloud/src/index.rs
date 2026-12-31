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

/// 传输任务持久化行（`cloud_transfer_tasks`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TransferTaskRow {
    pub task_id: String,
    pub provider_id: String,
    pub kind: String,
    pub state: String,
    pub file_id: Option<String>,
    pub file_name: String,
    pub src: String,
    pub dst: String,
    pub total_bytes: i64,
    pub done_bytes: i64,
    pub chunk_size: i64,
    pub uploaded_parts: String,
    pub upload_id: Option<String>,
    pub retry_count: i64,
    pub last_error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 回收站索引行（快照文件仍在 `trash/` 目录）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrashMetaRow {
    pub provider_id: String,
    pub file_id: String,
    pub entry_json: String,
    pub deleted_at: i64,
    pub expires_at: i64,
}

/// 冲突记录行。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConflictRow {
    pub conflict_id: String,
    pub provider_id: String,
    pub file_id: String,
    pub record_json: String,
    pub resolved: bool,
    pub created_at: i64,
}

/// 最近访问行。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentRow {
    pub file_id: String,
    pub opened_at: i64,
}

/// 全文搜索元信息。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchMeta {
    pub provider_id: String,
    pub indexed_files: i64,
    pub indexed_bytes: i64,
    pub last_indexed_at: i64,
    pub body_enabled: bool,
}

/// 搜索范围过滤。
#[derive(Clone, Debug)]
pub struct SearchFilter {
    /// 0 全部 / 1 文件名 / 2 路径 / 3 正文。
    pub scope: i64,
    pub limit: u32,
}

impl Default for SearchFilter {
    fn default() -> Self {
        Self { scope: 0, limit: 20 }
    }
}

/// 搜索结果（含命中片段）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchHit {
    pub file_id: String,
    pub name: String,
    pub path: String,
    pub snippet: String,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn make_snippet(body: &str, q_lower: &str) -> String {
    if body.is_empty() || q_lower.is_empty() {
        return String::new();
    }
    let lower = body.to_lowercase();
    if let Some(pos) = lower.find(q_lower) {
        let byte = lower[..pos].chars().count();
        let total = body.chars().count();
        let start = byte.saturating_sub(24);
        let end = (byte + q_lower.chars().count() + 48).min(total);
        let mut s: String = body.chars().skip(start).take(end - start).collect();
        s = s.replace('\n', " ");
        if start > 0 {
            s = format!("…{s}");
        }
        if end < total {
            s.push('…');
        }
        s
    } else {
        let s: String = body.chars().take(60).collect();
        s.replace('\n', " ")
    }
}

pub struct Index {
    conn: Mutex<Connection>,
}

impl Index {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // 迁移前备份旧库（最多保留 2 份），迁移失败可直接用备份回滚。
        if path.exists() {
            let old_ver = Connection::open(path)
                .ok()
                .and_then(|c| c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).ok())
                .unwrap_or(0);
            if old_ver < 2 && std::fs::metadata(path).map(|m| m.len() > 0).unwrap_or(false) {
                let bak1 = path.with_extension("db.bak.1");
                let bak2 = path.with_extension("db.bak.2");
                let _ = std::fs::remove_file(&bak2);
                if bak1.exists() {
                    let _ = std::fs::rename(&bak1, &bak2);
                }
                let _ = std::fs::copy(path, &bak1);
            }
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
        drop(c);
        self.migrate_v2()
    }

    /// 第三轮 schema v2：传输队列、回收站索引、冲突、收藏、最近访问与 FTS5 全文搜索。
    /// 幂等；通过 `meta.schema_version` 记录版本，兼容旧 v1 库原地升级。
    fn migrate_v2(&self) -> Result<()> {
        let c = self.lock()?;
        let current: Option<String> = c
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if current.as_deref() == Some("2") {
            return Ok(());
        }
        c.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS cloud_transfer_tasks (
                task_id       TEXT PRIMARY KEY,
                provider_id   TEXT NOT NULL,
                kind          TEXT NOT NULL,
                state         TEXT NOT NULL,
                file_id       TEXT,
                file_name     TEXT NOT NULL DEFAULT '',
                src           TEXT NOT NULL DEFAULT '',
                dst           TEXT NOT NULL DEFAULT '',
                total_bytes   INTEGER NOT NULL DEFAULT 0,
                done_bytes    INTEGER NOT NULL DEFAULT 0,
                chunk_size    INTEGER NOT NULL DEFAULT 0,
                uploaded_parts TEXT NOT NULL DEFAULT '[]',
                upload_id     TEXT,
                retry_count   INTEGER NOT NULL DEFAULT 0,
                last_error    TEXT,
                created_at    INTEGER NOT NULL,
                updated_at    INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS cloud_transfer_tasks_state ON cloud_transfer_tasks(state, updated_at);
            CREATE TABLE IF NOT EXISTS cloud_trash_meta (
                provider_id  TEXT NOT NULL,
                file_id      TEXT NOT NULL,
                entry_json   TEXT NOT NULL,
                deleted_at   INTEGER NOT NULL,
                expires_at   INTEGER NOT NULL,
                PRIMARY KEY (provider_id, file_id)
            );
            CREATE TABLE IF NOT EXISTS cloud_conflicts (
                conflict_id  TEXT PRIMARY KEY,
                provider_id  TEXT NOT NULL,
                file_id      TEXT NOT NULL,
                record_json  TEXT NOT NULL,
                resolved     INTEGER NOT NULL DEFAULT 0,
                created_at   INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS cloud_favorites (
                provider_id  TEXT NOT NULL,
                file_id      TEXT NOT NULL,
                created_at   INTEGER NOT NULL,
                PRIMARY KEY (provider_id, file_id)
            );
            CREATE TABLE IF NOT EXISTS cloud_recent (
                provider_id  TEXT NOT NULL,
                file_id      TEXT NOT NULL,
                opened_at    INTEGER NOT NULL,
                PRIMARY KEY (provider_id, file_id)
            );
            CREATE VIRTUAL TABLE IF NOT EXISTS cloud_search_fts USING fts5(
                file_id UNINDEXED,
                provider_id UNINDEXED,
                name,
                path,
                body,
                tokenize = 'trigram'
            );
            CREATE TABLE IF NOT EXISTS cloud_search_meta (
                provider_id  TEXT PRIMARY KEY,
                indexed_files INTEGER NOT NULL DEFAULT 0,
                indexed_bytes INTEGER NOT NULL DEFAULT 0,
                last_indexed_at INTEGER NOT NULL DEFAULT 0,
                body_enabled INTEGER NOT NULL DEFAULT 1
            );
            "#,
        )?;
        c.execute(
            "INSERT INTO meta(key, value) VALUES('schema_version', '2')
             ON CONFLICT(key) DO UPDATE SET value = '2'",
            [],
        )?;
        c.execute_batch("PRAGMA user_version = 2;")?;
        Ok(())
    }

    /// 当前本地索引 schema 版本。
    pub fn schema_version(&self) -> Result<i64> {
        let c = self.lock()?;
        Ok(c.query_row("PRAGMA user_version", [], |r| r.get(0))?)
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
    // ── 第三轮 schema v2：传输队列 / 回收站索引 / 冲突 / 收藏 / 最近访问 ──

    pub fn transfer_upsert(&self, t: &TransferTaskRow) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "INSERT INTO cloud_transfer_tasks
             (task_id, provider_id, kind, state, file_id, file_name, src, dst, total_bytes,
              done_bytes, chunk_size, uploaded_parts, upload_id, retry_count, last_error,
              created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)
             ON CONFLICT(task_id) DO UPDATE SET
               state=excluded.state, file_name=excluded.file_name, total_bytes=excluded.total_bytes,
               done_bytes=excluded.done_bytes, chunk_size=excluded.chunk_size,
               uploaded_parts=excluded.uploaded_parts, upload_id=excluded.upload_id,
               retry_count=excluded.retry_count, last_error=excluded.last_error,
               updated_at=excluded.updated_at",
            params![
                t.task_id, t.provider_id, t.kind, t.state, t.file_id, t.file_name, t.src, t.dst,
                t.total_bytes, t.done_bytes, t.chunk_size, t.uploaded_parts, t.upload_id,
                t.retry_count, t.last_error, t.created_at, t.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn transfer_list(&self) -> Result<Vec<TransferTaskRow>> {
        let c = self.lock()?;
        let mut st = c.prepare(
            "SELECT task_id, provider_id, kind, state, file_id, file_name, src, dst, total_bytes,
                    done_bytes, chunk_size, uploaded_parts, upload_id, retry_count, last_error,
                    created_at, updated_at
             FROM cloud_transfer_tasks ORDER BY updated_at DESC",
        )?;
        let rows = st
            .query_map([], |r| {
                Ok(TransferTaskRow {
                    task_id: r.get(0)?,
                    provider_id: r.get(1)?,
                    kind: r.get(2)?,
                    state: r.get(3)?,
                    file_id: r.get(4)?,
                    file_name: r.get(5)?,
                    src: r.get(6)?,
                    dst: r.get(7)?,
                    total_bytes: r.get(8)?,
                    done_bytes: r.get(9)?,
                    chunk_size: r.get(10)?,
                    uploaded_parts: r.get(11)?,
                    upload_id: r.get(12)?,
                    retry_count: r.get(13)?,
                    last_error: r.get(14)?,
                    created_at: r.get(15)?,
                    updated_at: r.get(16)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn transfer_delete(&self, task_id: &str) -> Result<()> {
        let c = self.lock()?;
        c.execute("DELETE FROM cloud_transfer_tasks WHERE task_id = ?1", [task_id])?;
        Ok(())
    }

    pub fn transfer_clear_finished(&self) -> Result<usize> {
        let c = self.lock()?;
        Ok(c.execute(
            "DELETE FROM cloud_transfer_tasks WHERE state IN ('succeeded','failed','cancelled')",
            [],
        )?)
    }

    pub fn trash_upsert(&self, r: &TrashMetaRow) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "INSERT INTO cloud_trash_meta(provider_id, file_id, entry_json, deleted_at, expires_at)
             VALUES (?1,?2,?3,?4,?5)
             ON CONFLICT(provider_id, file_id) DO UPDATE SET
               entry_json=excluded.entry_json, deleted_at=excluded.deleted_at,
               expires_at=excluded.expires_at",
            params![r.provider_id, r.file_id, r.entry_json, r.deleted_at, r.expires_at],
        )?;
        Ok(())
    }

    pub fn trash_list(&self, provider_id: &str) -> Result<Vec<TrashMetaRow>> {
        let c = self.lock()?;
        let mut st = c.prepare(
            "SELECT provider_id, file_id, entry_json, deleted_at, expires_at
             FROM cloud_trash_meta WHERE provider_id = ?1 ORDER BY deleted_at DESC",
        )?;
        let rows = st
            .query_map([provider_id], |r| {
                Ok(TrashMetaRow {
                    provider_id: r.get(0)?,
                    file_id: r.get(1)?,
                    entry_json: r.get(2)?,
                    deleted_at: r.get(3)?,
                    expires_at: r.get(4)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn trash_remove(&self, provider_id: &str, file_id: &str) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "DELETE FROM cloud_trash_meta WHERE provider_id = ?1 AND file_id = ?2",
            params![provider_id, file_id],
        )?;
        Ok(())
    }

    pub fn trash_clear(&self, provider_id: &str) -> Result<()> {
        let c = self.lock()?;
        c.execute("DELETE FROM cloud_trash_meta WHERE provider_id = ?1", [provider_id])?;
        Ok(())
    }

    pub fn conflict_upsert(&self, r: &ConflictRow) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "INSERT INTO cloud_conflicts(conflict_id, provider_id, file_id, record_json, resolved, created_at)
             VALUES (?1,?2,?3,?4,?5,?6)
             ON CONFLICT(conflict_id) DO UPDATE SET
               record_json=excluded.record_json, resolved=excluded.resolved",
            params![r.conflict_id, r.provider_id, r.file_id, r.record_json, r.resolved as i64, r.created_at],
        )?;
        Ok(())
    }

    pub fn conflict_list(&self, include_resolved: bool) -> Result<Vec<ConflictRow>> {
        let c = self.lock()?;
        let sql = if include_resolved {
            "SELECT conflict_id, provider_id, file_id, record_json, resolved, created_at FROM cloud_conflicts ORDER BY created_at DESC"
        } else {
            "SELECT conflict_id, provider_id, file_id, record_json, resolved, created_at FROM cloud_conflicts WHERE resolved = 0 ORDER BY created_at DESC"
        };
        let mut st = c.prepare(sql)?;
        let rows = st
            .query_map([], |r| {
                Ok(ConflictRow {
                    conflict_id: r.get(0)?,
                    provider_id: r.get(1)?,
                    file_id: r.get(2)?,
                    record_json: r.get(3)?,
                    resolved: r.get::<_, i64>(4)? != 0,
                    created_at: r.get(5)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn conflict_set_resolved(&self, conflict_id: &str, resolved: bool) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "UPDATE cloud_conflicts SET resolved = ?2 WHERE conflict_id = ?1",
            params![conflict_id, resolved as i64],
        )?;
        Ok(())
    }

    pub fn favorite_add(&self, provider_id: &str, file_id: &str, created_at: i64) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "INSERT INTO cloud_favorites(provider_id, file_id, created_at) VALUES (?1,?2,?3)
             ON CONFLICT(provider_id, file_id) DO NOTHING",
            params![provider_id, file_id, created_at],
        )?;
        Ok(())
    }

    pub fn favorite_remove(&self, provider_id: &str, file_id: &str) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "DELETE FROM cloud_favorites WHERE provider_id = ?1 AND file_id = ?2",
            params![provider_id, file_id],
        )?;
        Ok(())
    }

    /// 以 `file_ids` 顺序覆盖某云盘的收藏列表（用于与内存态同步）。
    pub fn favorites_replace(&self, provider_id: &str, file_ids: &[String]) -> Result<()> {
        let mut c = self.lock()?;
        let tx = c.transaction()?;
        tx.execute("DELETE FROM cloud_favorites WHERE provider_id = ?1", [provider_id])?;
        let now = now_ms();
        for (i, fid) in file_ids.iter().enumerate() {
            tx.execute(
                "INSERT INTO cloud_favorites(provider_id, file_id, created_at) VALUES (?1,?2,?3)",
                params![provider_id, fid, now - i as i64],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn favorites_list(&self, provider_id: &str) -> Result<Vec<String>> {
        let c = self.lock()?;
        let mut st = c.prepare(
            "SELECT file_id FROM cloud_favorites WHERE provider_id = ?1 ORDER BY created_at DESC",
        )?;
        let rows = st
            .query_map([provider_id], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn recent_touch(&self, provider_id: &str, file_id: &str, opened_at: i64) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "INSERT INTO cloud_recent(provider_id, file_id, opened_at) VALUES (?1,?2,?3)
             ON CONFLICT(provider_id, file_id) DO UPDATE SET opened_at = excluded.opened_at",
            params![provider_id, file_id, opened_at],
        )?;
        Ok(())
    }

    pub fn recent_list(&self, provider_id: &str, limit: usize) -> Result<Vec<RecentRow>> {
        let c = self.lock()?;
        let mut st = c.prepare(
            "SELECT file_id, opened_at FROM cloud_recent WHERE provider_id = ?1
             ORDER BY opened_at DESC LIMIT ?2",
        )?;
        let rows = st
            .query_map(params![provider_id, limit as i64], |r| {
                Ok(RecentRow {
                    file_id: r.get(0)?,
                    opened_at: r.get(1)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn recent_replace(&self, provider_id: &str, rows: &[(String, i64)]) -> Result<()> {
        let mut c = self.lock()?;
        let tx = c.transaction()?;
        tx.execute("DELETE FROM cloud_recent WHERE provider_id = ?1", [provider_id])?;
        for (fid, at) in rows {
            tx.execute(
                "INSERT INTO cloud_recent(provider_id, file_id, opened_at) VALUES (?1,?2,?3)",
                params![provider_id, fid, at],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn recent_clear(&self, provider_id: &str) -> Result<()> {
        let c = self.lock()?;
        c.execute("DELETE FROM cloud_recent WHERE provider_id = ?1", [provider_id])?;
        Ok(())
    }

    // ── FTS5 全文搜索 ──

    /// 建立 / 更新一份文档的全文索引。`body` 超过 1 MiB 截断。
    pub fn search_index(
        &self,
        provider_id: &str,
        file_id: &str,
        name: &str,
        path: &str,
        body: &str,
    ) -> Result<()> {
        let mut c = self.lock()?;
        let tx = c.transaction()?;
        tx.execute(
            "DELETE FROM cloud_search_fts WHERE provider_id = ?1 AND file_id = ?2",
            params![provider_id, file_id],
        )?;
        const MAX_BODY: usize = 1024 * 1024;
        let body: String = if body.len() <= MAX_BODY {
            body.to_string()
        } else {
            let mut cut = MAX_BODY;
            while cut > 0 && !body.is_char_boundary(cut) {
                cut -= 1;
            }
            body[..cut].to_string()
        };
        tx.execute(
            "INSERT INTO cloud_search_fts(file_id, provider_id, name, path, body)
             VALUES (?1,?2,?3,?4,?5)",
            params![file_id, provider_id, name, path, body],
        )?;
        let count: i64 = tx.query_row(
            "SELECT COUNT(*) FROM cloud_search_fts WHERE provider_id = ?1",
            [provider_id],
            |r| r.get(0),
        )?;
        let bytes: i64 = tx.query_row(
            "SELECT COALESCE(SUM(LENGTH(body)), 0) FROM cloud_search_fts WHERE provider_id = ?1",
            [provider_id],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT INTO cloud_search_meta(provider_id, indexed_files, indexed_bytes, last_indexed_at, body_enabled)
             VALUES (?1,?2,?3,?4,1)
             ON CONFLICT(provider_id) DO UPDATE SET
               indexed_files=excluded.indexed_files, indexed_bytes=excluded.indexed_bytes,
               last_indexed_at=excluded.last_indexed_at",
            params![provider_id, count, bytes, now_ms()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// 仅索引文件名 / 路径（二进制或空正文）。
    pub fn search_index_meta(
        &self,
        provider_id: &str,
        file_id: &str,
        name: &str,
        path: &str,
    ) -> Result<()> {
        self.search_index(provider_id, file_id, name, path, "")
    }

    pub fn search_remove(&self, provider_id: &str, file_id: &str) -> Result<()> {
        let c = self.lock()?;
        c.execute(
            "DELETE FROM cloud_search_fts WHERE provider_id = ?1 AND file_id = ?2",
            params![provider_id, file_id],
        )?;
        Ok(())
    }

    pub fn search_clear(&self, provider_id: &str) -> Result<()> {
        let c = self.lock()?;
        c.execute("DELETE FROM cloud_search_fts WHERE provider_id = ?1", [provider_id])?;
        c.execute("DELETE FROM cloud_search_meta WHERE provider_id = ?1", [provider_id])?;
        Ok(())
    }

    pub fn search_meta(&self, provider_id: &str) -> Result<Option<SearchMeta>> {
        let c = self.lock()?;
        Ok(c.query_row(
            "SELECT provider_id, indexed_files, indexed_bytes, last_indexed_at, body_enabled
             FROM cloud_search_meta WHERE provider_id = ?1",
            [provider_id],
            |r| {
                Ok(SearchMeta {
                    provider_id: r.get(0)?,
                    indexed_files: r.get(1)?,
                    indexed_bytes: r.get(2)?,
                    last_indexed_at: r.get(3)?,
                    body_enabled: r.get::<_, i64>(4)? != 0,
                })
            },
        )
        .optional()?)
    }

    /// 按关键词搜索文件名 / 路径 / 正文。短于 3 个字符时 trigram 无法命中，退回 LIKE。
    pub fn search(&self, provider_id: &str, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        self.search_advanced(provider_id, query, &SearchFilter { limit: limit as u32, ..Default::default() })
    }

    /// 带范围过滤的全文搜索（`scope`: 0 全部 / 1 仅文件名 / 2 仅路径 / 3 仅正文）。
    pub fn search_advanced(
        &self,
        provider_id: &str,
        query: &str,
        filter: &SearchFilter,
    ) -> Result<Vec<SearchHit>> {
        let q = query.trim();
        let limit = filter.limit.clamp(1, 500) as i64;
        let scope = filter.scope;
        let c = self.lock()?;
        let chars = q.chars().count();
        let rows: Vec<(String, String, String, String)> = if chars < 3 {
            let like = format!("%{}%", q.replace('%', "\\%").replace('_', "\\_"));
            let mut st = c.prepare(
                "SELECT file_id, name, path, body FROM cloud_search_fts
                 WHERE provider_id = ?1 AND (
                    (?2 = 0 AND (name LIKE ?3 ESCAPE '\\' OR path LIKE ?3 ESCAPE '\\' OR body LIKE ?3 ESCAPE '\\'))
                 OR (?2 = 1 AND name LIKE ?3 ESCAPE '\\')
                 OR (?2 = 2 AND path LIKE ?3 ESCAPE '\\')
                 OR (?2 = 3 AND body LIKE ?3 ESCAPE '\\')
                 ) LIMIT ?4",
            )?;
            st.query_map(params![provider_id, scope, like, limit], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?
        } else {
            let fts = format!("\"{}\"", q.replace('"', "\"\""));
            let mut st = c.prepare(
                "SELECT file_id, name, path, body FROM cloud_search_fts
                 WHERE cloud_search_fts MATCH ?1 AND provider_id = ?2 AND (
                    ?3 = 0
                 OR (?3 = 1 AND name LIKE '%' || ?4 || '%')
                 OR (?3 = 2 AND path LIKE '%' || ?4 || '%')
                 OR (?3 = 3 AND body LIKE '%' || ?4 || '%')
                 ) LIMIT ?5",
            )?;
            st.query_map(params![fts, provider_id, scope, q, limit], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?
        };
        let ql = q.to_lowercase();
        Ok(rows
            .into_iter()
            .map(|(file_id, name, path, body)| {
                let snippet = make_snippet(&body, &ql);
                SearchHit { file_id, name, path, snippet }
            })
            .collect())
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

    #[test]
    fn schema_v2_migration_is_idempotent() {
        let idx = Index::open_in_memory().unwrap();
        assert_eq!(idx.schema_version().unwrap(), 2);
        assert_eq!(idx.meta_get("schema_version").unwrap().as_deref(), Some("2"));
        // 再跑一次迁移不报错、数据不丢
        idx.migrate_v2().unwrap();
        let hit = idx.search("p", "abc", 10).unwrap();
        assert!(hit.is_empty());
    }

    #[test]
    fn transfer_queue_crud_roundtrip() {
        let idx = Index::open_in_memory().unwrap();
        let row = TransferTaskRow {
            task_id: "t1".into(),
            provider_id: "official".into(),
            kind: "upload".into(),
            state: "running".into(),
            file_id: Some("f1".into()),
            file_name: "a.md".into(),
            total_bytes: 100,
            done_bytes: 40,
            created_at: 10,
            updated_at: 20,
            ..Default::default()
        };
        idx.transfer_upsert(&row).unwrap();
        let mut row2 = row.clone();
        row2.state = "succeeded".into();
        row2.done_bytes = 100;
        row2.updated_at = 30;
        idx.transfer_upsert(&row2).unwrap();
        let list = idx.transfer_list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].state, "succeeded");
        assert_eq!(list[0].done_bytes, 100);
        assert_eq!(idx.transfer_clear_finished().unwrap(), 1);
        assert!(idx.transfer_list().unwrap().is_empty());
        idx.transfer_upsert(&row).unwrap();
        idx.transfer_delete("t1").unwrap();
        assert!(idx.transfer_list().unwrap().is_empty());
    }

    #[test]
    fn favorites_recent_trash_conflicts_roundtrip() {
        let idx = Index::open_in_memory().unwrap();
        idx.favorites_replace("official", &["a".into(), "b".into()]).unwrap();
        assert_eq!(idx.favorites_list("official").unwrap(), vec!["a", "b"]);
        idx.favorite_remove("official", "a").unwrap();
        assert_eq!(idx.favorites_list("official").unwrap(), vec!["b"]);

        idx.recent_touch("official", "a", 100).unwrap();
        idx.recent_touch("official", "b", 200).unwrap();
        idx.recent_touch("official", "a", 300).unwrap();
        let r = idx.recent_list("official", 10).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].file_id, "a");
        assert_eq!(r[0].opened_at, 300);
        idx.recent_clear("official").unwrap();
        assert!(idx.recent_list("official", 10).unwrap().is_empty());

        idx.trash_upsert(&TrashMetaRow {
            provider_id: "official".into(),
            file_id: "t1".into(),
            entry_json: "{}".into(),
            deleted_at: 1,
            expires_at: 2,
        })
        .unwrap();
        assert_eq!(idx.trash_list("official").unwrap().len(), 1);
        idx.trash_remove("official", "t1").unwrap();
        assert!(idx.trash_list("official").unwrap().is_empty());

        idx.conflict_upsert(&ConflictRow {
            conflict_id: "c1".into(),
            provider_id: "official".into(),
            file_id: "f1".into(),
            record_json: "{}".into(),
            resolved: false,
            created_at: 1,
        })
        .unwrap();
        assert_eq!(idx.conflict_list(false).unwrap().len(), 1);
        idx.conflict_set_resolved("c1", true).unwrap();
        assert!(idx.conflict_list(false).unwrap().is_empty());
        assert_eq!(idx.conflict_list(true).unwrap().len(), 1);
    }

    #[test]
    fn fts_index_search_update_and_truncate() {
        let idx = Index::open_in_memory().unwrap();
        idx.search_index(
            "official",
            "f1",
            "季度总结.md",
            "工作/季度总结.md",
            "这是本季度的项目复盘，重点是性能优化和全文搜索。",
        )
        .unwrap();
        // trigram 命中中文子串
        let hits = idx.search("official", "项目复盘", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].file_id, "f1");
        assert!(hits[0].snippet.contains("项目复盘"));
        // 短词回退 LIKE
        let short = idx.search("official", "性能", 10).unwrap();
        assert_eq!(short.len(), 1);
        // 范围过滤
        let only_name = idx.search_advanced(
            "official",
            "性能",
            &SearchFilter { scope: 1, limit: 10 },
        )
        .unwrap();
        assert!(only_name.is_empty());
        let only_body = idx.search_advanced(
            "official",
            "性能",
            &SearchFilter { scope: 3, limit: 10 },
        )
        .unwrap();
        assert_eq!(only_body.len(), 1);
        // 更新覆盖旧正文
        idx.search_index("official", "f1", "季度总结.md", "工作/季度总结.md", "全新内容")
            .unwrap();
        assert!(idx.search("official", "项目复盘", 10).unwrap().is_empty());
        assert_eq!(idx.search("official", "全新内容", 10).unwrap().len(), 1);
        // 删除清理
        idx.search_remove("official", "f1").unwrap();
        assert!(idx.search("official", "全新内容", 10).unwrap().is_empty());
        // 超 1 MiB 截断（不 panic、正常写入）
        let big = "a".repeat(1024 * 1024 + 1000);
        idx.search_index("official", "big", "big.txt", "big.txt", &big)
            .unwrap();
        let meta = idx.search_meta("official").unwrap().unwrap();
        assert_eq!(meta.indexed_files, 1);
        assert_eq!(meta.indexed_bytes, 1024 * 1024);
        idx.search_clear("official").unwrap();
        assert!(idx.search_meta("official").unwrap().is_none());
    }
}
