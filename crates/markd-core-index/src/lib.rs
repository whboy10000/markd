//! 本地工作区 Markdown 索引与检索。
//!
//! 设计约束：
//! - 默认关闭，只有设置中显式启用某个工作区才建库；
//! - 索引存放在用户目录 `~/.markd/agent/workspace-index/<root-hash>.sqlite`，不写工作区；
//! - 尊重 `.gitignore`、`.markdignore` 与用户排除规则，跳过隐藏目录；
//! - 关闭/清除时删除 SQLite 主文件与 WAL/SHM，不在磁盘留下索引残留。

use markd_core_ast::ast::{self, Block};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// 单个 Markdown 文件索引上限（2 MB），避免异常大文件拖慢扫描。
pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// 单条检索摘要上限（字符）。
pub const MAX_SNIPPET_CHARS: usize = 500;
const SCHEMA_VERSION: &str = "1";

/// 一次检索命中。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SearchHit {
    /// 相对工作区根的路径（使用 `/` 分隔）。
    pub path: String,
    pub title: String,
    /// 命中章节的标题链（如 `一级 › 二级`），文档无标题时为空。
    pub heading: String,
    /// 1 起的行号。
    pub line: usize,
    /// 章节首块在文档中的字符偏移（0 起）。
    pub char_start: usize,
    pub snippet: String,
    pub score: f64,
    pub updated_at: String,
}

/// 索引统计信息。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct IndexStats {
    pub indexed_documents: usize,
    pub chunks: usize,
    pub size_bytes: u64,
    pub last_indexed_at: Option<String>,
}

/// 工作区索引：绑定一个工作区根目录与一个 SQLite 文件。
#[derive(Clone, Debug)]
pub struct WorkspaceIndex {
    root: PathBuf,
    db_path: PathBuf,
    excluded: Vec<String>,
}

impl WorkspaceIndex {
    /// 使用默认用户目录位置打开工作区索引。
    pub fn new(root: impl AsRef<Path>, excluded: Vec<String>) -> Result<Self, String> {
        let root = root.as_ref();
        let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let dir = default_index_dir();
        let db_path = dir.join(format!("{}.sqlite", workspace_hash(&canonical)));
        Ok(Self {
            root: canonical,
            db_path,
            excluded,
        })
    }

    /// 指定索引文件位置（测试与诊断用）。
    pub fn with_path(
        root: impl AsRef<Path>,
        db_path: impl AsRef<Path>,
        excluded: Vec<String>,
    ) -> Self {
        let root = root.as_ref();
        let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        Self {
            root: canonical,
            db_path: db_path.as_ref().to_path_buf(),
            excluded,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    /// 在当前绝对路径上打开索引（生产路径每次按工作区构造）。
    pub fn enabled_for_root(root: &Path, excluded: Vec<String>) -> Result<Self, String> {
        Self::new(root, excluded)
    }

    fn open(&self) -> Result<Connection, String> {
        if let Some(parent) = self.db_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("创建索引目录失败 {}：{e}", parent.display()))?;
        }
        let conn = Connection::open(&self.db_path)
            .map_err(|e| format!("打开索引失败 {}：{e}", self.db_path.display()))?;
        ensure_schema(&conn)?;
        Ok(conn)
    }

    /// 全量扫描并增量更新（mtime 与内容 hash 未变的文档跳过）。
    pub fn rebuild(&self) -> Result<IndexStats, String> {
        let mut conn = self.open()?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("开启索引事务失败：{e}"))?;
        let files = scan_markdown_files(&self.root, &self.excluded)?;
        let mut scanned = std::collections::HashSet::new();
        for path in &files {
            let rel = rel_path_string(&self.root, path);
            scanned.insert(rel.clone());
            upsert_file(&tx, path, &rel)?;
        }
        // 清理已删除或被排除的文档。
        let mut existing: Vec<String> = Vec::new();
        {
            let mut stmt = tx
                .prepare("SELECT path FROM documents")
                .map_err(|e| format!("读取文档列表失败：{e}"))?;
            let rows = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| format!("读取文档列表失败：{e}"))?;
            for row in rows {
                existing.push(row.map_err(|e| format!("读取文档列表失败：{e}"))?);
            }
        }
        for rel in existing {
            if !scanned.contains(&rel) {
                delete_document(&tx, &rel)?;
            }
        }
        let now = now_string();
        tx.execute(
            "INSERT INTO index_meta(key, value) VALUES('last_indexed_at', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![now],
        )
        .map_err(|e| format!("写入索引元信息失败：{e}"))?;
        tx.execute(
            "INSERT INTO index_meta(key, value) VALUES('schema_version', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![SCHEMA_VERSION],
        )
        .map_err(|e| format!("写入索引元信息失败：{e}"))?;
        tx.commit().map_err(|e| format!("提交索引事务失败：{e}"))?;
        self.stats()
    }

    /// 保存单个文档时增量更新；返回是否更新了索引。
    pub fn update_file(&self, path: &Path) -> Result<bool, String> {
        let canonical_root = self
            .root
            .canonicalize()
            .unwrap_or_else(|_| self.root.clone());
        let abs = canonical_target(&canonical_root, path);
        if !abs.starts_with(&canonical_root) {
            return Ok(false);
        }
        let rel = rel_path_string(&canonical_root, &abs);
        let conn = self.open()?;
        if !abs.is_file() {
            delete_document(&conn, &rel)?;
            return Ok(true);
        }
        if !is_markdown_file(&abs) || is_excluded(&rel, &self.excluded) {
            delete_document(&conn, &rel)?;
            return Ok(false);
        }
        upsert_file(&conn, &abs, &rel)?;
        Ok(true)
    }

    pub fn remove_file(&self, path: &Path) -> Result<(), String> {
        if !self.db_path.exists() {
            return Ok(());
        }
        let canonical_root = self
            .root
            .canonicalize()
            .unwrap_or_else(|_| self.root.clone());
        let abs = canonical_target(&canonical_root, path);
        if !abs.starts_with(&canonical_root) {
            return Ok(());
        }
        let rel = rel_path_string(&canonical_root, &abs);
        let conn = self.open()?;
        delete_document(&conn, &rel)
    }

    /// 删除索引文件（含 WAL/SHM）；目录为空时一并删除工作区索引目录不必要。
    pub fn clear(&self) -> Result<(), String> {
        for suffix in ["", "-wal", "-shm"] {
            let p = PathBuf::from(format!("{}{}", self.db_path.display(), suffix));
            if p.exists() {
                fs::remove_file(&p).map_err(|e| format!("删除索引失败 {}：{e}", p.display()))?;
            }
        }
        Ok(())
    }

    pub fn exists(&self) -> bool {
        self.db_path.exists()
    }

    pub fn stats(&self) -> Result<IndexStats, String> {
        let size_bytes = ["", "-wal", "-shm"]
            .iter()
            .filter_map(|s| {
                fs::metadata(format!("{}{}", self.db_path.display(), s))
                    .ok()
                    .map(|m| m.len())
            })
            .sum();
        if !self.db_path.exists() {
            return Ok(IndexStats {
                size_bytes,
                ..IndexStats::default()
            });
        }
        let conn = self.open()?;
        let indexed_documents: usize = conn
            .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
            .unwrap_or(0);
        let chunks: usize = conn
            .query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))
            .unwrap_or(0);
        let last_indexed_at: Option<String> = conn
            .query_row(
                "SELECT value FROM index_meta WHERE key = 'last_indexed_at'",
                [],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        Ok(IndexStats {
            indexed_documents,
            chunks,
            size_bytes,
            last_indexed_at,
        })
    }

    /// 检索工作区文档。
    ///
    /// 3 个字符及以上的查询优先使用 FTS5 trigram 索引；中文短词或 FTS 查询失败时
    /// 回退到 LIKE 子串匹配，保证「冒泡」这类短词也能命中。
    pub fn search(
        &self,
        query: &str,
        limit: usize,
        path_glob: Option<&str>,
        tag: Option<&str>,
    ) -> Result<Vec<SearchHit>, String> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let limit = limit.clamp(1, 20);
        if !self.db_path.exists() {
            return Ok(Vec::new());
        }
        let conn = self.open()?;
        let glob = match path_glob.map(str::trim).filter(|s| !s.is_empty()) {
            Some(pattern) => Some(
                globset::Glob::new(pattern)
                    .map_err(|e| format!("路径过滤表达式无效：{e}"))?
                    .compile_matcher(),
            ),
            None => None,
        };
        let tag_filter = tag
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty());

        // candidates: (chunk_id, path, doc_title, doc_tags, heading, line, char_start, text)
        let mut rows: Vec<(i64, String, String, String, String, usize, usize, String)> = Vec::new();
        let char_count = query.chars().count();
        if char_count >= 3 {
            let fts_query = format!("\"{}\"", query.replace('"', "\"\""));
            if let Ok(mut stmt) = conn.prepare(
                "SELECT c.id, c.path, d.title, d.tags, c.heading_path, c.line_start, c.char_start, c.text
                 FROM chunks_fts f JOIN chunks c ON c.id = f.rowid
                 JOIN documents d ON d.path = c.path
                 WHERE chunks_fts MATCH ?1 ORDER BY bm25(chunks_fts) LIMIT 200",
            ) {
                if let Ok(mapped) = stmt.query_map(params![fts_query], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, i64>(5)? as usize,
                        r.get::<_, i64>(6)? as usize,
                        r.get::<_, String>(7)?,
                    ))
                }) {
                    for row in mapped.flatten() {
                        rows.push(row);
                    }
                }
            }
        }
        if rows.is_empty() {
            let like = format!("%{}%", escape_like(query));
            let mut stmt = conn
                .prepare(
                    "SELECT c.id, c.path, d.title, d.tags, c.heading_path, c.line_start, c.char_start, c.text
                     FROM chunks c JOIN documents d ON d.path = c.path
                     WHERE c.text LIKE ?1 ESCAPE '\\' OR d.title LIKE ?1 ESCAPE '\\' OR c.heading_path LIKE ?1 ESCAPE '\\'
                     LIMIT 200",
                )
                .map_err(|e| format!("准备检索语句失败：{e}"))?;
            let mapped = stmt
                .query_map(params![like], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, i64>(5)? as usize,
                        r.get::<_, i64>(6)? as usize,
                        r.get::<_, String>(7)?,
                    ))
                })
                .map_err(|e| format!("执行检索失败：{e}"))?;
            for row in mapped.flatten() {
                rows.push(row);
            }
        }

        let q_lc = query.to_lowercase();
        let mut hits: Vec<SearchHit> = Vec::new();
        let mut seen_chunks: std::collections::HashSet<i64> = std::collections::HashSet::new();
        let mut seen_paths: std::collections::HashSet<String> = std::collections::HashSet::new();
        for (id, path, title, tags, heading, line, char_start, text) in rows {
            if !seen_chunks.insert(id) || !seen_paths.insert(path.clone()) {
                continue;
            }
            if let Some(m) = &glob
                && !m.is_match(&path)
            {
                continue;
            }
            if let Some(t) = &tag_filter {
                let doc_tags: Vec<String> = tags
                    .split(',')
                    .map(|s| s.trim().to_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect();
                if !doc_tags.iter().any(|x| x == t) {
                    continue;
                }
            }
            let snippet = make_snippet(&text, query);
            let mut score = 0.0f64;
            if title.to_lowercase().contains(&q_lc) {
                score += 6.0;
            }
            if heading.to_lowercase().contains(&q_lc) {
                score += 4.0;
            }
            score += text.to_lowercase().matches(&q_lc).count().min(10) as f64;
            if score == 0.0 {
                score = 0.5;
            }
            let updated_at = conn
                .query_row(
                    "SELECT updated_at FROM documents WHERE path = ?1",
                    params![path],
                    |r| r.get::<_, String>(0),
                )
                .unwrap_or_default();
            hits.push(SearchHit {
                path,
                title,
                heading,
                line,
                char_start,
                snippet,
                score,
                updated_at,
            });
            if hits.len() >= limit * 3 {
                break;
            }
        }
        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.path.cmp(&b.path))
        });
        hits.truncate(limit);
        Ok(hits)
    }
}

/// 默认索引目录：`<home>/.markd/agent/workspace-index`。
pub fn default_index_dir() -> PathBuf {
    home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".markd")
        .join("agent")
        .join("workspace-index")
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
}

fn workspace_hash(root: &Path) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in root.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn now_string() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn ensure_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS documents(
            path TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            tags TEXT NOT NULL DEFAULT '',
            hash TEXT NOT NULL,
            mtime INTEGER NOT NULL,
            chars INTEGER NOT NULL DEFAULT 0,
            updated_at TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE IF NOT EXISTS chunks(
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            path TEXT NOT NULL,
            heading_path TEXT NOT NULL DEFAULT '',
            block_start INTEGER NOT NULL,
            block_end INTEGER NOT NULL,
            line_start INTEGER NOT NULL,
            char_start INTEGER NOT NULL,
            text TEXT NOT NULL,
            hash TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_chunks_path ON chunks(path);
        CREATE TABLE IF NOT EXISTS index_meta(
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );",
    )
    .map_err(|e| format!("初始化索引表失败：{e}"))?;
    // FTS5 的 trigram 分词对中文长词有较好的子串匹配能力；不可用时由 LIKE 回退。
    let _ = conn.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS chunks_fts USING fts5(
            text,
            tokenize='trigram'
        );",
    );
    Ok(())
}

fn delete_document(conn: &Connection, rel: &str) -> Result<(), String> {
    let ids: Vec<i64> = {
        let mut stmt = conn
            .prepare("SELECT id FROM chunks WHERE path = ?1")
            .map_err(|e| format!("读取块索引失败：{e}"))?;
        stmt.query_map(params![rel], |r| r.get::<_, i64>(0))
            .map_err(|e| format!("读取块索引失败：{e}"))?
            .flatten()
            .collect()
    };
    for id in ids {
        let _ = conn.execute("DELETE FROM chunks_fts WHERE rowid = ?1", params![id]);
    }
    conn.execute("DELETE FROM chunks WHERE path = ?1", params![rel])
        .map_err(|e| format!("清理块索引失败：{e}"))?;
    conn.execute("DELETE FROM documents WHERE path = ?1", params![rel])
        .map_err(|e| format!("清理文档索引失败：{e}"))?;
    Ok(())
}

fn upsert_file(conn: &Connection, abs: &Path, rel: &str) -> Result<bool, String> {
    let meta = match fs::metadata(abs) {
        Ok(m) => m,
        Err(_) => {
            delete_document(conn, rel)?;
            return Ok(false);
        }
    };
    if meta.len() > MAX_FILE_BYTES {
        delete_document(conn, rel)?;
        return Ok(false);
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let old_hash: Option<String> = conn
        .query_row(
            "SELECT hash FROM documents WHERE path = ?1",
            params![rel],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let source = match fs::read_to_string(abs) {
        Ok(s) => s,
        Err(_) => {
            delete_document(conn, rel)?;
            return Ok(false);
        }
    };
    let hash = fnv_hex(source.as_bytes());
    if old_hash.as_deref() == Some(hash.as_str()) {
        // 内容未变也刷新 mtime，避免每次全量判空。
        let _ = conn.execute(
            "UPDATE documents SET mtime = ?1 WHERE path = ?2",
            params![mtime, rel],
        );
        return Ok(true);
    }
    let parsed = parse_document(&source);
    let title = parsed.title.clone();
    let tags = parsed.tags.join(",");
    let updated_at = meta
        .modified()
        .ok()
        .map(|t| {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            dt.format("%Y-%m-%d %H:%M").to_string()
        })
        .unwrap_or_else(now_string);
    delete_document(conn, rel)?;
    conn.execute(
        "INSERT INTO documents(path, title, tags, hash, mtime, chars, updated_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            rel,
            title,
            tags,
            hash,
            mtime as i64,
            source.chars().count() as i64,
            updated_at
        ],
    )
    .map_err(|e| format!("写入文档索引失败：{e}"))?;
    for chunk in parsed.chunks {
        conn.execute(
            "INSERT INTO chunks(path, heading_path, block_start, block_end, line_start, char_start, text, hash)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                rel,
                chunk.heading_path,
                chunk.block_start as i64,
                chunk.block_end as i64,
                chunk.line_start as i64,
                chunk.char_start as i64,
                chunk.text,
                chunk.hash
            ],
        )
        .map_err(|e| format!("写入块索引失败：{e}"))?;
        let id = conn.last_insert_rowid();
        let _ = conn.execute(
            "INSERT INTO chunks_fts(rowid, text) VALUES(?1, ?2)",
            params![id, chunk.text],
        );
    }
    Ok(true)
}

fn scan_markdown_files(root: &Path, excluded: &[String]) -> Result<Vec<PathBuf>, String> {
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let mut overrides: Vec<globset::GlobMatcher> = Vec::new();
    for pat in excluded {
        if let Ok(g) = globset::Glob::new(pat.trim()) {
            overrides.push(g.compile_matcher());
        }
    }
    // `.markdignore` 是 Markd 自己的忽略规则：每行一个 glob 模式，`#` 开头为注释。
    if let Ok(text) = fs::read_to_string(root.join(".markdignore")) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Ok(g) = globset::Glob::new(line) {
                overrides.push(g.compile_matcher());
            }
        }
    }
    let overrides = std::sync::Arc::new(overrides);
    let root_for_filter = root.to_path_buf();
    let mut builder = ignore::WalkBuilder::new(root);
    builder
        .hidden(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .follow_links(false);
    let filter_root = root_for_filter.clone();
    builder.filter_entry(move |entry| {
        let path = entry.path();
        // 硬编码跳过大目录与版本控制目录。
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            if matches!(
                name,
                ".git" | "node_modules" | "vendor" | "target" | ".markd"
            ) {
                return false;
            }
        }
        if path != filter_root {
            let rel = rel_path_string(&filter_root, path);
            for m in overrides.iter() {
                if m.is_match(&rel) || m.is_match(path) {
                    return false;
                }
            }
        }
        true
    });
    let mut files = Vec::new();
    for entry in builder.build().flatten() {
        let path = entry.path();
        if entry.file_type().is_some_and(|t| t.is_file())
            && is_markdown_file(path)
            && entry
                .metadata()
                .map(|m| m.len() <= MAX_FILE_BYTES)
                .unwrap_or(false)
        {
            files.push(path.to_path_buf());
        }
    }
    files.sort();
    Ok(files)
}

fn is_markdown_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(ext.to_ascii_lowercase().as_str(), "md" | "markdown")
}

fn is_excluded(rel: &str, excluded: &[String]) -> bool {
    excluded.iter().any(|pat| {
        let pat = pat.trim();
        if pat.is_empty() {
            return false;
        }
        globset::Glob::new(pat)
            .map(|g| g.compile_matcher().is_match(rel))
            .unwrap_or_else(|_| rel.contains(pat))
    })
}

fn canonical_target(root: &Path, path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    if let Ok(c) = abs.canonicalize() {
        return c;
    }
    if let (Some(parent), Some(name)) = (abs.parent(), abs.file_name())
        && let Ok(parent) = parent.canonicalize()
    {
        return parent.join(name);
    }
    abs
}

fn rel_path_string(root: &Path, abs: &Path) -> String {
    abs.strip_prefix(root)
        .unwrap_or(abs)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn fnv_hex(bytes: &[u8]) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

#[derive(Clone, Debug, Default)]
struct ParsedChunk {
    heading_path: String,
    block_start: usize,
    block_end: usize,
    line_start: usize,
    char_start: usize,
    text: String,
    hash: String,
}

#[derive(Clone, Debug, Default)]
struct ParsedDocument {
    title: String,
    tags: Vec<String>,
    chunks: Vec<ParsedChunk>,
}

fn parse_document(source: &str) -> ParsedDocument {
    let blocks = ast::parse(source);
    let title = blocks
        .iter()
        .find_map(|b| match b {
            Block::Heading { content, .. } => {
                let t = ast::inline_plain(content).trim().to_string();
                (!t.is_empty()).then_some(t)
            }
            _ => None,
        })
        .unwrap_or_default();
    let tags = blocks
        .iter()
        .find_map(|b| match b {
            Block::FrontMatter { yaml, .. } => Some(parse_frontmatter_tags(yaml)),
            _ => None,
        })
        .unwrap_or_default();

    let mut chunks: Vec<ParsedChunk> = Vec::new();
    let mut heading_path: Vec<(u8, String)> = Vec::new();
    let mut current: Option<ParsedChunk> = None;
    let mut line = 1usize;
    let mut char_pos = 0usize;

    for (i, block) in blocks.iter().enumerate() {
        if let Block::Heading { level, content, .. } = block {
            if let Some(c) = current.take() {
                chunks.push(c);
            }
            let title = ast::inline_plain(content).trim().to_string();
            while heading_path.last().is_some_and(|(l, _)| *l >= *level) {
                heading_path.pop();
            }
            heading_path.push((*level, title));
            current = Some(ParsedChunk {
                heading_path: heading_path
                    .iter()
                    .map(|(_, t)| t.as_str())
                    .collect::<Vec<_>>()
                    .join(" › "),
                block_start: i,
                block_end: i,
                line_start: line,
                char_start: char_pos,
                text: String::new(),
                hash: String::new(),
            });
        }
        let src = block.source();
        if let Some(c) = current.as_mut() {
            if !c.text.is_empty() {
                c.text.push('\n');
            }
            c.text.push_str(src);
            c.block_end = i;
        }
        line += src.matches('\n').count();
        char_pos += src.chars().count();
        // 块之间由 `\n` 拼接（Document::source 口径）。
        if i + 1 < blocks.len() {
            line += 1;
            char_pos += 1;
        }
    }
    if let Some(c) = current.take() {
        chunks.push(c);
    }
    if chunks.is_empty() && !source.trim().is_empty() {
        chunks.push(ParsedChunk {
            heading_path: String::new(),
            block_start: 0,
            block_end: blocks.len().saturating_sub(1),
            line_start: 1,
            char_start: 0,
            text: source.to_string(),
            hash: String::new(),
        });
    }
    for c in &mut chunks {
        c.hash = fnv_hex(c.text.as_bytes());
    }
    ParsedDocument {
        title,
        tags,
        chunks,
    }
}

fn parse_frontmatter_tags(yaml: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let mut in_tags = false;
    let mut inline_list = false;
    for raw in yaml.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("tags:") {
            in_tags = true;
            let rest = rest.trim();
            if rest.starts_with('[') && rest.ends_with(']') {
                for item in rest.trim_matches(['[', ']']).split(',') {
                    let t = item.trim().trim_matches(['"', '\'']).to_string();
                    if !t.is_empty() {
                        tags.push(t);
                    }
                }
                inline_list = true;
                in_tags = false;
            } else if !rest.is_empty() {
                let rest = rest.trim_start_matches('-').trim();
                if !rest.is_empty() {
                    tags.push(rest.trim_matches(['"', '\'']).to_string());
                }
            }
            continue;
        }
        if in_tags {
            if let Some(rest) = line.strip_prefix('-') {
                let t = rest.trim().trim_matches(['"', '\'']).to_string();
                if !t.is_empty() {
                    tags.push(t);
                }
            } else if !line.is_empty() {
                in_tags = false;
            }
        }
        if inline_list {
            inline_list = false;
        }
    }
    let mut seen = std::collections::HashSet::new();
    tags.retain(|t| seen.insert(t.clone()));
    tags
}

fn escape_like(query: &str) -> String {
    query
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn make_snippet(text: &str, query: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    if flat.chars().count() <= MAX_SNIPPET_CHARS {
        return flat;
    }
    let lower = flat.to_lowercase();
    let q_lower = query.to_lowercase();
    let byte_pos = lower.find(&q_lower);
    if let Some(byte_pos) = byte_pos {
        let char_pos = flat[..byte_pos].chars().count();
        let start = char_pos.saturating_sub(80);
        let end = (char_pos + query.chars().count() + 200).min(flat.chars().count());
        let snippet: String = flat
            .chars()
            .skip(start)
            .take(end.saturating_sub(start))
            .collect();
        return format!("…{snippet}…");
    }
    let snippet: String = flat.chars().take(MAX_SNIPPET_CHARS).collect();
    format!("{snippet}…")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::SystemTime;

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "markd-index-test-{tag}-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            n
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rebuild_indexes_chunks_and_respects_ignore_rules() {
        let root = temp_dir("rebuild");
        fs::create_dir_all(root.join("算法")).unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        fs::create_dir_all(root.join("secret")).unwrap();
        fs::write(
            root.join("算法/冒泡排序.md"),
            "---\ntags: [算法, 笔记]\n---\n# 冒泡排序\n\n比较相邻元素并交换。\n\n## 复杂度\n\n时间 O(n^2)。",
        )
        .unwrap();
        fs::write(root.join("secret/私密.md"), "# 私密\n\n不要索引这里的内容").unwrap();
        fs::write(root.join(".markdignore"), "secret/**\n").unwrap();
        fs::write(root.join(".gitignore"), "ignored.md\n").unwrap();
        fs::write(root.join("ignored.md"), "# 被忽略\n\n隐藏词").unwrap();
        fs::write(root.join("node_modules/pkg/x.md"), "# 依赖\n\n不索引").unwrap();
        fs::write(root.join(".git/config"), "x").unwrap();
        let db = root.join("index.sqlite");
        let idx = WorkspaceIndex::with_path(&root, &db, Vec::new());
        let stats = idx.rebuild().unwrap();
        assert_eq!(stats.indexed_documents, 1, "{stats:?}");

        let hits = idx.search("冒泡排序", 8, None, None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "算法/冒泡排序.md");
        assert!(hits[0].heading.contains("冒泡排序"));
        assert_eq!(hits[0].line, 4);
        assert_eq!(ws_hits(&idx, "复杂度", None, None), 1);
        assert_eq!(ws_hits(&idx, "O(n^2)", None, None), 1);
        assert_eq!(ws_hits(&idx, "隐藏词", None, None), 0);
        assert_eq!(ws_hits(&idx, "不要索引", None, None), 0);
        assert_eq!(
            ws_hits(&idx, "冒泡", None, None),
            1,
            "中文 2 字短词走 LIKE 回退"
        );
        assert_eq!(ws_hits(&idx, "冒泡", Some("算法/**"), None), 1);
        assert_eq!(ws_hits(&idx, "冒泡", Some("其他/**"), None), 0);
        assert_eq!(ws_hits(&idx, "冒泡排序", None, Some("笔记")), 1);
        assert_eq!(ws_hits(&idx, "冒泡排序", None, Some("不存在")), 0);
        let _ = fs::remove_dir_all(&root);
    }

    fn ws_hits(idx: &WorkspaceIndex, q: &str, glob: Option<&str>, tag: Option<&str>) -> usize {
        idx.search(q, 8, glob, tag).unwrap().len()
    }

    #[test]
    fn incremental_update_and_clear() {
        let root = temp_dir("incremental");
        let db = root.join("index.sqlite");
        let doc = root.join("note.md");
        fs::write(&doc, "# 标题\n\n原始内容").unwrap();
        let idx = WorkspaceIndex::with_path(&root, &db, Vec::new());
        idx.rebuild().unwrap();
        assert_eq!(ws_hits(&idx, "原始内容", None, None), 1);
        fs::write(&doc, "# 标题\n\n更新后的内容").unwrap();
        assert!(idx.update_file(&doc).unwrap());
        assert_eq!(ws_hits(&idx, "原始内容", None, None), 0);
        assert_eq!(ws_hits(&idx, "更新后的内容", None, None), 1);
        fs::remove_file(&doc).unwrap();
        idx.update_file(&doc).unwrap();
        assert_eq!(ws_hits(&idx, "更新后的内容", None, None), 0);
        idx.clear().unwrap();
        assert!(!db.exists());
        assert!(idx.search("任意", 8, None, None).unwrap().is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn excluded_paths_and_outside_file_are_not_indexed() {
        let root = temp_dir("exclude");
        let outside = temp_dir("outside");
        fs::create_dir_all(root.join("私密")).unwrap();
        fs::write(root.join("私密/日记.md"), "# 日记\n\n只给自己看").unwrap();
        fs::write(root.join("公开.md"), "# 公开\n\n可以搜索").unwrap();
        fs::write(outside.join("x.md"), "# 外部\n\n越界").unwrap();
        let db = root.join("index.sqlite");
        let idx = WorkspaceIndex::with_path(&root, &db, vec!["私密/**".to_string()]);
        idx.rebuild().unwrap();
        assert_eq!(ws_hits(&idx, "只给自己看", None, None), 0);
        assert_eq!(ws_hits(&idx, "可以搜索", None, None), 1);
        assert!(!idx.update_file(&outside.join("x.md")).unwrap());
        assert_eq!(ws_hits(&idx, "越界", None, None), 0);
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside);
    }

    #[test]
    fn frontmatter_tags_parse_inline_and_multiline() {
        let yaml = "title: 测试\ntags:\n  - 算法\n  - \"笔记\"\n";
        assert_eq!(parse_frontmatter_tags(yaml), vec!["算法", "笔记"]);
        let inline = "tags: [A, B, C]\n";
        assert_eq!(parse_frontmatter_tags(inline), vec!["A", "B", "C"]);
    }
}
