//! ACP 面板的宿主适配：把编辑器文档、真实文件与工作目录能力暴露给 `markd-ui-acp`。

use crate::app::dialogs::backup::BackupUi;
use crate::ast::Block;
use crate::document::{OutlineItem, Stats};
use crate::editor::EditorState;
use markd_core_index::WorkspaceIndex;
use markd_ui_acp::{
    BlockInfo, ChangeMode, ChangeOp, ChangePreview, ChangeResult, ChangeSet, ChangeSummary,
    ComponentRequest, CursorInfo, DocumentChangeSet, DocumentSnapshot, EditorContext, HeadingInfo,
    HostAccess, HostCapabilities, OpenDocumentInfo, RevealResult, SelectionInfo,
    WorkspaceChangeItemResult, WorkspaceChangeResult, WorkspaceChangeSet, WorkspaceIndexInfo,
    WorkspaceInfo, WorkspacePreview, WorkspacePreviewItem, WorkspaceRecentFile, WorkspaceSearchHit,
    WorkspaceSearchResult, WorkspaceSummary, WriteTarget, revision_conflict_error,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// 构造工作区信息：根目录、Git 状态、最近修改的 Markdown 文件与索引状态。
pub(super) fn build_workspace_info(
    root: &Path,
    open_documents: Vec<OpenDocumentInfo>,
    workspace_index: Option<&WorkspaceIndex>,
) -> WorkspaceInfo {
    let root = root.to_path_buf();
    let is_git = root.join(".git").exists()
        || git2::Repository::discover(&root)
            .map(|r| r.workdir().is_some())
            .unwrap_or(false);
    let (git_branch, git_dirty) = if is_git {
        match git2::Repository::discover(&root) {
            Ok(repo) => {
                let branch = repo
                    .head()
                    .ok()
                    .and_then(|h| h.shorthand().map(|s| s.to_string()))
                    .or_else(|| {
                        std::fs::read_to_string(root.join(".git").join("HEAD"))
                            .ok()
                            .and_then(|h| h.trim().strip_prefix("ref: ").map(|s| s.to_string()))
                            .and_then(|r| r.rsplit('/').next().map(|s| s.to_string()))
                    });
                let dirty = repo
                    .statuses(Some(
                        git2::StatusOptions::new()
                            .include_untracked(true)
                            .recurse_untracked_dirs(true),
                    ))
                    .ok()
                    .map(|s| !s.is_empty());
                (branch, dirty)
            }
            Err(_) => (None, None),
        }
    } else {
        (None, None)
    };
    let index = match workspace_index {
        None => WorkspaceIndexInfo {
            supported: true,
            enabled: false,
            status: "off".into(),
            ..WorkspaceIndexInfo::default()
        },
        Some(index) => match index.stats() {
            Ok(stats) => WorkspaceIndexInfo {
                supported: true,
                enabled: true,
                status: if index.exists() {
                    "ready".into()
                } else {
                    "stale".into()
                },
                indexed_documents: stats.indexed_documents,
                last_indexed_at: stats.last_indexed_at,
                size_bytes: stats.size_bytes,
            },
            Err(_err) => WorkspaceIndexInfo {
                supported: true,
                enabled: true,
                status: "error".into(),
                ..WorkspaceIndexInfo::default()
            },
        },
    };
    WorkspaceInfo {
        root: Some(root.display().to_string()),
        name: root
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        is_git,
        git_branch,
        git_dirty,
        recent_files: recent_markdown_files(&root, 10),
        index,
        open_documents,
    }
}

/// 扫描工作区最近修改的 Markdown 文件（最多 `limit` 条），跳过隐藏目录与常见构建目录。
pub(super) fn recent_markdown_files(root: &Path, limit: usize) -> Vec<WorkspaceRecentFile> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<(std::time::SystemTime, PathBuf)>) {
        if depth > 8 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() {
                if name.starts_with('.')
                    || matches!(name.as_str(), "node_modules" | "vendor" | "target")
                {
                    continue;
                }
                walk(&path, depth + 1, out);
            } else if ft.is_file() {
                let lower = name.to_lowercase();
                if lower.ends_with(".md") || lower.ends_with(".markdown") {
                    if let Ok(meta) = entry.metadata() {
                        if meta.len() <= markd_core_index::MAX_FILE_BYTES as u64 {
                            out.push((meta.modified().unwrap_or(std::time::UNIX_EPOCH), path));
                        }
                    }
                }
            }
        }
    }
    let mut found = Vec::new();
    walk(root, 0, &mut found);
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found
        .into_iter()
        .take(limit)
        .map(|(mtime, path)| {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let title = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| rel.clone());
            let updated_at = chrono::DateTime::<chrono::Utc>::from(mtime).to_rfc3339();
            WorkspaceRecentFile {
                path: rel,
                title,
                updated_at,
            }
        })
        .collect()
}

/// 把索引命中转换为宿主返回结构；摘要最多 500 字，总负载约 8 KB 时截断并标记。
pub(super) fn build_workspace_search_result(
    index: &WorkspaceIndex,
    query: &str,
    limit: usize,
    path_glob: Option<&str>,
    tag: Option<&str>,
) -> Result<WorkspaceSearchResult, String> {
    let stats = index.stats().unwrap_or_default();
    let raw = index.search(query, limit, path_glob, tag)?;
    let mut hits = Vec::new();
    let mut bytes = 0usize;
    let mut truncated = false;
    for hit in raw {
        let snippet: String = hit
            .snippet
            .chars()
            .take(markd_core_index::MAX_SNIPPET_CHARS)
            .collect();
        let size = hit.path.len() + hit.title.len() + hit.heading.len() + snippet.len() + 128;
        if !hits.is_empty() && bytes + size > 8 * 1024 {
            truncated = true;
            break;
        }
        bytes += size;
        hits.push(WorkspaceSearchHit {
            path: hit.path,
            title: hit.title,
            heading: hit.heading,
            line: hit.line,
            char_start: hit.char_start,
            snippet,
            score: hit.score,
            updated_at: hit.updated_at,
        });
    }
    Ok(WorkspaceSearchResult {
        ok: true,
        enabled: true,
        indexed_documents: stats.indexed_documents,
        last_indexed_at: stats.last_indexed_at,
        hits,
        truncated,
    })
}

static WORKSPACE_PROPOSAL_SEQ: AtomicU64 = AtomicU64::new(1);

/// 工作区多文档提案的最大文档数。
pub(super) const WORKSPACE_MAX_DOCS: usize = 20;
/// 工作区多文档提案的总字符上限（约 200 KB）。
pub(super) const WORKSPACE_MAX_CHARS: usize = 200 * 1024;

fn is_markdown_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| matches!(e.to_ascii_lowercase().as_str(), "md" | "markdown"))
        .unwrap_or(false)
}

fn canonical_workspace_root(root: &Path) -> Result<PathBuf, String> {
    root.canonicalize()
        .map_err(|e| format!("工作区根目录不可用 {}：{e}", root.display()))
}

/// 把工作区内相对路径规范化为 `/` 分隔（用于展示与审计）。
pub(super) fn workspace_relative_display(root: &Path, path: &Path) -> String {
    let root_c = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let path_c = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    path_c
        .strip_prefix(&root_c)
        .or_else(|_| path.strip_prefix(root))
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// 校验并解析工作区内的 Markdown 目标路径：拒绝 `..`、符号链接逃逸、工作区外路径与非 Markdown。
fn resolve_workspace_markdown_path(root: &Path, target: &str) -> Result<PathBuf, String> {
    let root_c = canonical_workspace_root(root)?;
    let target = target.trim();
    if target.is_empty() {
        return Err("target_document 不能为空".to_string());
    }
    let raw = Path::new(target);
    if raw
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!("目标路径不得包含 ..：{target}"));
    }
    if !is_markdown_file(raw) {
        return Err(format!(
            "工作区提案只允许 Markdown 文档（.md / .markdown）：{target}"
        ));
    }
    let joined = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        root_c.join(raw)
    };
    let resolved = if joined.exists() {
        let canon = joined
            .canonicalize()
            .map_err(|e| format!("解析目标路径失败 {}：{e}", joined.display()))?;
        if !canon.starts_with(&root_c) {
            return Err(format!("目标路径越出工作区根目录：{target}"));
        }
        if !canon.is_file() {
            return Err(format!("目标不是普通文件：{target}"));
        }
        canon
    } else {
        let parent = joined
            .parent()
            .ok_or_else(|| format!("目标路径非法：{target}"))?;
        let file_name = joined
            .file_name()
            .ok_or_else(|| format!("目标路径非法：{target}"))?;
        match parent.canonicalize() {
            Ok(parent_c) => {
                if !parent_c.starts_with(&root_c) {
                    return Err(format!("目标路径越出工作区根目录：{target}"));
                }
                parent_c.join(file_name)
            }
            Err(_) => {
                // 父目录不存在（文件尚未创建/已被删除）：仍做词法越界检查，
                // 由单篇预览报告「文件不存在」，不拖累整批提案。
                if !joined.starts_with(&root_c) {
                    return Err(format!("目标路径越出工作区根目录：{target}"));
                }
                joined
            }
        }
    };
    Ok(resolved)
}

/// 对一份源码执行 ChangeOp（复用单文档 ChangeSet 的解析/校验逻辑，不写盘）。
fn resolve_ops_on_source(
    path: &Path,
    source: &str,
    ops: &[ChangeOp],
) -> Result<ResolvedChange, String> {
    let mut temp_doc = crate::document::Document::new(source, Some(path.to_path_buf()));
    let mut editor = EditorState::default();
    let mut outline = Vec::new();
    let mut stats = Stats::default();
    let fallback = path
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let base_rev = temp_doc.rev;
    let mut host = MarkdHost {
        doc: &mut temp_doc,
        editor: &mut editor,
        outline: &mut outline,
        stats: &mut stats,
        fallback_dir: fallback.clone(),
        workspace_root: fallback,
        workspace_index: None,
        wrote_current: false,
        backup: None,
    };
    let change = ChangeSet {
        base_revision: Some(base_rev),
        target_document: None,
        intent: None,
        mode: ChangeMode::Propose,
        ops: ops.to_vec(),
    };
    host.resolve_change_set(&change)
}

fn new_workspace_group_id() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = WORKSPACE_PROPOSAL_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("wp-{millis}-{seq}")
}

/// 原子替换磁盘 Markdown 文件（同目录临时文件 + rename）。
fn atomic_write_text(path: &Path, content: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("目标路径非法：{}", path.display()))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "doc.md".to_string());
    let seq = WORKSPACE_PROPOSAL_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(
        ".{name}.markd-acp-tmp-{}-{seq}",
        std::process::id()
    ));
    std::fs::write(&tmp, content)
        .map_err(|e| format!("写入临时文件失败 {}：{e}", tmp.display()))?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("写入失败 {}：{e}", path.display()));
    }
    Ok(())
}

fn make_workspace_item_result(
    target_document: String,
    path: String,
    document_id: Option<u64>,
    ok: bool,
    error: Option<String>,
    revision: u64,
    source_hash: String,
    added_chars: usize,
    deleted_chars: usize,
    result: Option<ChangeResult>,
) -> WorkspaceChangeItemResult {
    WorkspaceChangeItemResult {
        target_document,
        path,
        document_id,
        ok,
        error,
        revision,
        source_hash,
        added_chars,
        deleted_chars,
        result,
    }
}

pub(super) struct MarkdHost<'a> {
    pub doc: &'a mut crate::document::Document,
    pub editor: &'a mut EditorState,
    pub outline: &'a mut Vec<OutlineItem>,
    pub stats: &'a mut Stats,
    pub fallback_dir: PathBuf,
    /// 当前工作区根目录（工作区信息、最近文件与索引根）。
    pub workspace_root: PathBuf,
    /// 已启用时传入的本地工作区索引（P2-A）；未启用为 None。
    pub workspace_index: Option<WorkspaceIndex>,
    pub wrote_current: bool,
    /// 可选的本地版本备份：Agent 写入前把原始内容记成快照。
    pub backup: Option<&'a mut BackupUi>,
}

fn fnv1a64(text: &str) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn fnv_hex(text: &str) -> String {
    format!("{:016x}", fnv1a64(text))
}

/// 把块内字符下标转成字节下标；`char_idx` 超出范围时返回 `None`。
fn char_to_byte(text: &str, char_idx: usize) -> Option<usize> {
    if char_idx == text.chars().count() {
        return Some(text.len());
    }
    text.char_indices().nth(char_idx).map(|(i, _)| i)
}

fn block_kind_lang(block: &Block) -> (&'static str, Option<String>) {
    match block {
        Block::Heading { .. } => ("heading", None),
        Block::Paragraph { .. } => ("paragraph", None),
        Block::Div { .. } => ("div", None),
        Block::Quote { .. } => ("quote", None),
        Block::List { .. } => ("list", None),
        Block::Code { lang, .. } => (
            "code",
            (!lang.trim().is_empty()).then(|| lang.trim().to_string()),
        ),
        Block::CodeGroup { .. } => ("code_group", None),
        Block::Table { .. } => ("table", None),
        Block::LiveTable { .. } => ("live_table", None),
        Block::Rule { .. } => ("rule", None),
        Block::Math { .. } => ("math", None),
        Block::Diagram { kind, .. } => ("diagram", Some(format!("{kind:?}").to_lowercase())),
        Block::FrontMatter { .. } => ("frontmatter", None),
        Block::Footnote { .. } => ("footnote", None),
        Block::Toc { .. } => ("toc", None),
        Block::Blank { .. } => ("blank", None),
    }
}

/// 把结构化组件请求转换成规范 Markdown（`markd_insert_component`）。
fn component_markdown(req: &ComponentRequest) -> Result<String, String> {
    let data = &req.data;
    let str_field = |key: &str| -> Option<String> {
        data.get(key)
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    };
    let kind = req.kind.trim().to_lowercase();
    match kind.as_str() {
        "table" | "live_table" => {
            if let Some(md) = str_field("markdown") {
                return Ok(md);
            }
            let headers: Vec<String> = data
                .get("headers")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .map(|x| match x {
                            serde_json::Value::String(s) => s.replace('|', "\\|"),
                            other => other.to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let rows: Vec<Vec<String>> = data
                .get("rows")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .map(|row| {
                            row.as_array()
                                .map(|cells| {
                                    cells
                                        .iter()
                                        .map(|x| match x {
                                            serde_json::Value::String(s) => s.replace('|', "\\|"),
                                            other => other.to_string(),
                                        })
                                        .collect()
                                })
                                .unwrap_or_default()
                        })
                        .collect()
                })
                .unwrap_or_default();
            if headers.is_empty() && rows.is_empty() {
                return Err("table 组件需要 data.headers / data.rows 或 data.markdown".to_string());
            }
            let cols = headers
                .len()
                .max(rows.iter().map(Vec::len).max().unwrap_or(0))
                .max(1);
            let mut out = String::new();
            if !headers.is_empty() {
                let mut cells = headers.clone();
                cells.resize(cols, String::new());
                out.push_str(&format!("| {} |\n", cells.join(" | ")));
            } else {
                out.push_str(&format!("| {} |\n", vec![" "; cols].join(" | ")));
            }
            out.push_str(&format!("| {} |\n", vec!["---"; cols].join(" | ")));
            for row in rows {
                let mut cells = row;
                cells.resize(cols, String::new());
                out.push_str(&format!("| {} |\n", cells.join(" | ")));
            }
            if kind == "live_table" {
                out.push_str("^ live-table {\"filters\":[]}");
            }
            Ok(out.trim_end().to_string())
        }
        "mermaid" | "chart" => {
            let source = str_field("source")
                .or_else(|| str_field("markdown"))
                .ok_or_else(|| "mermaid/chart 组件需要 data.source".to_string())?;
            if source.trim().is_empty() {
                return Err("mermaid/chart 组件 data.source 不能为空".to_string());
            }
            Ok(format!("```mermaid\n{}\n```", source.trim_end()))
        }
        "code" => {
            let lang = str_field("lang").unwrap_or_default();
            let code = str_field("code")
                .or_else(|| str_field("markdown"))
                .ok_or_else(|| "code 组件需要 data.code".to_string())?;
            Ok(format!(
                "```{}\n{}\n```",
                lang.trim(),
                code.trim_end_matches('\n')
            ))
        }
        "image" => {
            let url = str_field("url")
                .or_else(|| str_field("path"))
                .ok_or_else(|| "image 组件需要 data.url 或 data.path".to_string())?;
            let alt = str_field("alt").unwrap_or_default();
            Ok(format!("![{}]({})", alt, url))
        }
        "callout" => {
            let ckind = str_field("kind")
                .unwrap_or_else(|| "note".to_string())
                .to_uppercase();
            let allowed = ["NOTE", "TIP", "IMPORTANT", "CAUTION", "WARNING"];
            if !allowed.contains(&ckind.as_str()) {
                return Err(format!(
                    "callout 组件 kind 非法：{ckind}（允许 NOTE/TIP/IMPORTANT/CAUTION/WARNING）"
                ));
            }
            let text = str_field("text")
                .or_else(|| str_field("markdown"))
                .ok_or_else(|| "callout 组件需要 data.text".to_string())?;
            let body = text
                .lines()
                .map(|line| format!("> {line}"))
                .collect::<Vec<_>>()
                .join("\n");
            Ok(format!("> [!{ckind}]\n{body}"))
        }
        other => Err(format!(
            "不支持的组件类型：{other}（支持 table / live_table / mermaid / chart / code / image / callout）"
        )),
    }
}

#[derive(Clone, Debug)]
struct ResolvedChange {
    new_source: String,
    summaries: Vec<ChangeSummary>,
    deleted_chars: usize,
    added_chars: usize,
    risky: bool,
}

fn char_ranges_overlap(a_start: usize, a_end: usize, b_start: usize, b_end: usize) -> bool {
    if a_start == a_end && b_start == b_end {
        return a_start == b_start;
    }
    if a_start == a_end {
        return b_start <= a_start && a_start <= b_end;
    }
    if b_start == b_end {
        return a_start <= b_start && b_start <= a_end;
    }
    a_start < b_end && b_start < a_end
}

fn parse_change_blocks(content: &str) -> Vec<String> {
    crate::ast::parse(content)
        .into_iter()
        .map(|b| b.source().to_string())
        .collect()
}

fn append_new_blocks(out: &mut Vec<String>, pending_blank: &mut bool, group: Vec<String>) {
    if group.is_empty() {
        return;
    }
    if group.first().is_some_and(|s| !s.is_empty()) && out.last().is_some_and(|s| !s.is_empty()) {
        out.push(String::new());
    }
    for block in group {
        out.push(block);
    }
    *pending_blank = out.last().is_some_and(|s| !s.is_empty());
}

fn append_original_block(out: &mut Vec<String>, pending_blank: &mut bool, source: String) {
    if source.is_empty() {
        out.push(source);
        *pending_blank = false;
        return;
    }
    if *pending_blank {
        if out.last().is_some_and(|s| !s.is_empty()) {
            out.push(String::new());
        }
        *pending_blank = false;
    }
    out.push(source);
}

fn truncate_preview(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out.replace('\n', "\n")
}

fn validate_frontmatter(content: &str) -> Result<String, String> {
    let normalized = content.replace("\r\n", "\n").replace('\r', "\n");
    let trimmed = normalized.trim_matches('\n');
    if trimmed.trim().is_empty() {
        return Err("set_frontmatter 的 content 不能为空".to_string());
    }
    for (idx, line) in trimmed.lines().enumerate() {
        if line.trim() == "---" {
            return Err(format!(
                "YAML Front Matter 校验失败：第 {} 行不能是 --- 分隔线",
                idx + 1
            ));
        }
    }
    let parsed: serde_yaml::Value =
        serde_yaml::from_str(trimmed).map_err(|e| format!("YAML Front Matter 校验失败：{e}"))?;
    if !parsed.is_mapping() {
        return Err("YAML Front Matter 校验失败：顶层必须是键值映射".to_string());
    }
    Ok(format!("---\n{trimmed}\n---"))
}

fn same_path(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

impl MarkdHost<'_> {
    /// Agent 写入前把原始内容记入本地版本备份（未启用备份或文档未保存时跳过）。
    fn snapshot_agent_backup(&mut self) {
        let Some(path) = self.doc.path.clone() else {
            return;
        };
        let before = self.doc.source();
        if let Some(backup) = self.backup.as_deref_mut() {
            let _ = backup.record_saved(&path, &before);
        }
    }

    /// 构建文档结构快照：大纲、光标、选区、revision、源码哈希与块摘要。
    fn snapshot_document(&mut self) -> DocumentSnapshot {
        self.doc.ensure_block_ids();
        let src = self.doc.source();
        let mut blocks = Vec::with_capacity(self.doc.blocks.len());
        let mut block_lines = Vec::with_capacity(self.doc.blocks.len());
        let mut char_pos = 0usize;
        let mut line_no = 1usize;
        for (i, block) in self.doc.blocks.iter().enumerate() {
            let source = block.source().to_string();
            let chars = source.chars().count();
            let (kind, lang) = block_kind_lang(block);
            blocks.push(BlockInfo {
                block: i,
                id: self.doc.block_id(i).to_string(),
                kind: kind.to_string(),
                lang,
                char_start: char_pos,
                char_end: char_pos + chars,
                source_hash: fnv_hex(&source),
                preview: truncate_preview(&source, 160),
                source: source.clone(),
            });
            block_lines.push(line_no);
            line_no += source.matches('\n').count() + 1;
            char_pos = char_pos + chars + 1;
        }
        let outline = self
            .doc
            .outline()
            .into_iter()
            .map(|item| {
                let block = item.block.min(self.doc.blocks.len().saturating_sub(1));
                let (line, char_offset) = match (block_lines.get(block), blocks.get(block)) {
                    (Some(line), Some(info)) => (*line, info.char_start),
                    _ => (1, 0),
                };
                HeadingInfo {
                    level: item.level,
                    title: item.title,
                    line,
                    char_offset,
                    block: item.block,
                }
            })
            .collect();
        let selection = crate::editor::selection_text(self.doc, self.editor).map(
            |(block, start, end, text)| SelectionInfo {
                block,
                start,
                end,
                text,
            },
        );
        let cursor_line = self.editor.cursor_line.max(1);
        let cursor_col = self.editor.cursor_col.max(1);
        DocumentSnapshot {
            outline,
            active_block: self.editor.active,
            cursor_line,
            cursor_col,
            cursor: CursorInfo {
                block: self.editor.active,
                char_offset: self.editor.last_cursor,
                line: cursor_line,
                col: cursor_col,
            },
            selection,
            total_lines: src.lines().count().max(1),
            total_chars: src.chars().count(),
            block_count: self.doc.blocks.len(),
            revision: self.doc.rev,
            source_hash: fnv_hex(&src),
            dirty: self.doc.dirty,
            has_document: true,
            blocks,
        }
    }

    /// 校验 ChangeSet 的 base_revision 与各操作，并在块序列上组合出最终源码。
    /// 块级操作（插入/替换/删除）按 Markdown 块语义重组，自动补齐空行分隔；
    /// 块内 replace_range 使用块源码字符下标，与其他操作基于同一初始快照解析。
    fn resolve_change_set(&mut self, change: &ChangeSet) -> Result<ResolvedChange, String> {
        if self.doc.path.is_none() {
            return Err("当前文档尚未保存，请先保存（Cmd/Ctrl+S）后再写入".to_string());
        }
        let Some(base_revision) = change.base_revision else {
            return Err(
                "变更集缺少 base_revision：请先从 markd_get_document / markd_get_selection 获取当前 revision"
                    .to_string(),
            );
        };
        let snapshot = self.snapshot_document();
        if base_revision != snapshot.revision {
            return Err(revision_conflict_error(
                base_revision,
                snapshot.revision,
                &snapshot,
            ));
        }
        if change.ops.is_empty() {
            return Err("ops 不能为空：至少需要一个变更操作".to_string());
        }
        let src = self.doc.source();
        let doc_was_empty = src.trim().is_empty();
        let old_chars = src.chars().count().max(1);
        let first_is_frontmatter =
            matches!(self.doc.blocks.first(), Some(Block::FrontMatter { .. }));
        let block_srcs: Vec<String> = self
            .doc
            .blocks
            .iter()
            .map(|b| b.source().to_string())
            .collect();
        let n = block_srcs.len();

        let mut consumed = vec![false; n];
        // 原块下标 -> 块内字符区间替换列表：(start_char, end_char, replacement, op_index)
        let mut range_edits: std::collections::BTreeMap<usize, Vec<(usize, usize, String, usize)>> =
            std::collections::BTreeMap::new();
        // 原块区间起点 -> (终点, 替换块列表, op_index)
        let mut replacements: std::collections::BTreeMap<usize, (usize, Vec<String>, usize)> =
            std::collections::BTreeMap::new();
        // 插入边界（0..=n）-> 新块列表
        let mut insertions: std::collections::BTreeMap<usize, (Vec<String>, usize)> =
            std::collections::BTreeMap::new();
        // (原块下标, 是否插在后面, op_index)
        let mut insertion_target_flags: Vec<(usize, bool, usize)> = Vec::new();
        let mut frontmatter_op: Option<(String, usize)> = None;
        let mut had_empty_replacement = false;

        let mut summaries: Vec<ChangeSummary> = Vec::new();
        let mut deleted_total = 0usize;
        let mut added_total = 0usize;
        let mut risky = false;
        let mut structural = false;

        for (idx, op) in change.ops.iter().enumerate() {
            let op_name = op.name();
            match op {
                ChangeOp::ReplaceRange {
                    block,
                    start,
                    end,
                    text,
                } => {
                    let block_idx = *block;
                    let Some(source) = block_srcs.get(block_idx) else {
                        return Err(format!(
                            "ops[{idx}]（{op_name}）：块下标 {block_idx} 不存在（当前共 {n} 块）"
                        ));
                    };
                    let char_len = source.chars().count();
                    if start > end || *end > char_len {
                        return Err(format!(
                            "ops[{idx}]（{op_name}）：块 #{block_idx} 的字符区间 {start}..{end} 非法（块共 {char_len} 字符）"
                        ));
                    }
                    let local_s = char_to_byte(source, *start).ok_or_else(|| {
                        format!("ops[{idx}]（{op_name}）：start={start} 不是有效字符边界")
                    })?;
                    let local_e = char_to_byte(source, *end).ok_or_else(|| {
                        format!("ops[{idx}]（{op_name}）：end={end} 不是有效字符边界")
                    })?;
                    if let Some(list) = range_edits.get(&block_idx) {
                        for (s, e, _, other) in list {
                            if char_ranges_overlap(*start, *end, *s, *e) {
                                return Err(format!(
                                    "ops[{idx}]（{op_name}）与 ops[{other}] 在块 #{block_idx} 的区间重叠（{start}..{end} 与 {s}..{e}），请合并为一个操作"
                                ));
                            }
                        }
                    }
                    let deleted = source[local_s..local_e].chars().count();
                    let added = text.chars().count();
                    let desc = format!(
                        "块 #{block_idx} 字符 {start}..{end}：{} → {}",
                        truncate_preview(&source[local_s..local_e], 60),
                        truncate_preview(text, 60)
                    );
                    range_edits.entry(block_idx).or_default().push((
                        *start,
                        *end,
                        text.clone(),
                        idx,
                    ));
                    deleted_total += deleted;
                    added_total += added;
                    summaries.push(ChangeSummary {
                        index: idx,
                        op: op_name.to_string(),
                        target: format!("block {block_idx}[{start}..{end}]"),
                        deleted_chars: deleted,
                        added_chars: added,
                        summary: desc,
                    });
                }
                ChangeOp::InsertBlockAfter { block, content }
                | ChangeOp::InsertBlockBefore { block, content } => {
                    let after = matches!(op, ChangeOp::InsertBlockAfter { .. });
                    let content = content.trim_matches('\n');
                    if content.trim().is_empty() {
                        return Err(format!("ops[{idx}]（{op_name}）：content 不能为空"));
                    }
                    let boundary = if n == 0 {
                        if *block != 0 {
                            return Err(format!(
                                "ops[{idx}]（{op_name}）：文档没有块，block 只能为 0"
                            ));
                        }
                        0
                    } else {
                        if *block >= n {
                            return Err(format!(
                                "ops[{idx}]（{op_name}）：块下标 {block} 不存在（当前共 {n} 块）"
                            ));
                        }
                        if after { *block + 1 } else { *block }
                    };
                    let parsed = parse_change_blocks(content);
                    if parsed.is_empty() {
                        return Err(format!(
                            "ops[{idx}]（{op_name}）：content 无法解析为 Markdown 块"
                        ));
                    }
                    if let Some((_, other)) = insertions.get(&boundary) {
                        return Err(format!(
                            "ops[{idx}]（{op_name}）与 ops[{other}] 落在同一插入点（边界 {boundary}），请合并为单个操作"
                        ));
                    }
                    let added = content.chars().count();
                    let target = if n == 0 {
                        "开头".to_string()
                    } else if after {
                        format!("block {block} 之后")
                    } else {
                        format!("block {block} 之前")
                    };
                    insertions.insert(boundary, (parsed, idx));
                    insertion_target_flags.push((*block, after, idx));
                    structural = true;
                    added_total += added;
                    summaries.push(ChangeSummary {
                        index: idx,
                        op: op_name.to_string(),
                        target: target.clone(),
                        deleted_chars: 0,
                        added_chars: added,
                        summary: format!("在 {target} 插入 {added} 字"),
                    });
                }
                ChangeOp::ReplaceBlocks {
                    start,
                    end,
                    content,
                } => {
                    if n == 0 {
                        return Err(format!("ops[{idx}]（{op_name}）：文档没有块可替换"));
                    }
                    if start > end || *end >= n {
                        return Err(format!(
                            "ops[{idx}]（{op_name}）：块区间 {start}..={end} 非法（当前共 {n} 块）"
                        ));
                    }
                    for (rs, (re, _, other)) in replacements.iter() {
                        if *start <= *re && *rs <= *end {
                            return Err(format!(
                                "ops[{idx}]（{op_name}）与 ops[{other}] 的块区间重叠（{start}..={end} 与 {rs}..={re}）"
                            ));
                        }
                    }
                    for bi in *start..=*end {
                        consumed[bi] = true;
                    }
                    let content_trim = content.trim_end();
                    let trimmed = content_trim.trim_matches('\n');
                    let parsed = if trimmed.trim().is_empty() {
                        Vec::new()
                    } else {
                        parse_change_blocks(trimmed)
                    };
                    if parsed.is_empty() || parsed.iter().all(|s| s.trim().is_empty()) {
                        risky = true;
                        had_empty_replacement = true;
                    }
                    let deleted = block_srcs[*start..=*end].join("\n").chars().count();
                    let added = parsed.join("\n").chars().count();
                    let target = format!("blocks {start}..={end}");
                    let desc = if added == 0 {
                        format!("删除 {target}（{deleted} 字）")
                    } else {
                        format!("替换 {target}：{deleted} 字 → {added} 字")
                    };
                    replacements.insert(*start, (*end, parsed, idx));
                    structural = true;
                    deleted_total += deleted;
                    added_total += added;
                    summaries.push(ChangeSummary {
                        index: idx,
                        op: op_name.to_string(),
                        target,
                        deleted_chars: deleted,
                        added_chars: added,
                        summary: desc,
                    });
                }
                ChangeOp::DeleteBlocks { start, end } => {
                    if n == 0 {
                        return Err(format!("ops[{idx}]（{op_name}）：文档没有块可删除"));
                    }
                    if start > end || *end >= n {
                        return Err(format!(
                            "ops[{idx}]（{op_name}）：块区间 {start}..={end} 非法（当前共 {n} 块）"
                        ));
                    }
                    for (rs, (re, _, other)) in replacements.iter() {
                        if *start <= *re && *rs <= *end {
                            return Err(format!(
                                "ops[{idx}]（{op_name}）与 ops[{other}] 的块区间重叠（{start}..={end} 与 {rs}..={re}）"
                            ));
                        }
                    }
                    for bi in *start..=*end {
                        consumed[bi] = true;
                    }
                    let deleted = block_srcs[*start..=*end].join("\n").chars().count();
                    let target = format!("blocks {start}..={end}");
                    risky = true;
                    structural = true;
                    had_empty_replacement = true;
                    replacements.insert(*start, (*end, Vec::new(), idx));
                    deleted_total += deleted;
                    summaries.push(ChangeSummary {
                        index: idx,
                        op: op_name.to_string(),
                        target: target.clone(),
                        deleted_chars: deleted,
                        added_chars: 0,
                        summary: format!("删除 {target}（{deleted} 字）"),
                    });
                }
                ChangeOp::SetFrontmatter { content } => {
                    let fm = validate_frontmatter(content)?;
                    if let Some((_, other)) = frontmatter_op {
                        return Err(format!(
                            "ops[{idx}]（{op_name}）与 ops[{other}] 都修改 YAML Front Matter，请合并为一个操作"
                        ));
                    }
                    let deleted = if first_is_frontmatter {
                        block_srcs.first().map(|s| s.chars().count()).unwrap_or(0)
                    } else {
                        0
                    };
                    let added = fm.chars().count();
                    let target = "frontmatter".to_string();
                    let summary = if first_is_frontmatter {
                        "更新 YAML Front Matter".to_string()
                    } else {
                        "新增 YAML Front Matter".to_string()
                    };
                    frontmatter_op = Some((fm, idx));
                    structural = true;
                    deleted_total += deleted;
                    added_total += added;
                    summaries.push(ChangeSummary {
                        index: idx,
                        op: op_name.to_string(),
                        target,
                        deleted_chars: deleted,
                        added_chars: added,
                        summary,
                    });
                }
                ChangeOp::InsertAsset { .. } => {
                    return Err(format!(
                        "ops[{idx}]（insert_asset）：P0 暂未接入图片/附件插入管线；请改用 insert_block_after 写入 Markdown 图片语法，或先在编辑器中插入图片"
                    ));
                }
            }
        }

        // 块内替换不能落在被 replace_blocks / delete_blocks 消费的块上。
        for bi in range_edits.keys() {
            if consumed[*bi] {
                return Err(format!(
                    "变更集中的修改区间重叠：块 #{bi} 同时被 replace_range 与块级替换/删除操作修改，请合并为单个操作"
                ));
            }
        }
        // 插入目标块不能已被消费。
        for (target, _, idx) in &insertion_target_flags {
            if n > 0 && *target < n && consumed[*target] {
                return Err(format!(
                    "ops[{idx}] 的插入目标块 #{target} 与 replace_blocks / delete_blocks 区间重叠，请合并或调整操作"
                ));
            }
        }
        if first_is_frontmatter && frontmatter_op.is_some() && consumed[0] {
            return Err(
                "set_frontmatter 与修改/删除首块的块级操作重叠，请合并为单个操作".to_string(),
            );
        }
        if first_is_frontmatter && frontmatter_op.is_some() && range_edits.contains_key(&0) {
            return Err(
                "set_frontmatter 与对首块（Front Matter）的 replace_range 重叠，请合并为单个操作"
                    .to_string(),
            );
        }
        // 先把块内 replace_range（基于原块字符下标）写入块源码。
        let mut final_block_srcs = block_srcs.clone();
        for (bi, edits) in range_edits.iter() {
            let original = &block_srcs[*bi];
            let mut byte_edits: Vec<(usize, usize, String)> = Vec::with_capacity(edits.len());
            for (cs, ce, text, _) in edits {
                let bs = char_to_byte(original, *cs)
                    .ok_or_else(|| format!("ops 中块 #{bi} 的 start={cs} 不是有效字符边界"))?;
                let be = char_to_byte(original, *ce)
                    .ok_or_else(|| format!("ops 中块 #{bi} 的 end={ce} 不是有效字符边界"))?;
                byte_edits.push((bs, be, text.clone()));
            }
            byte_edits.sort_by_key(|(s, e, _)| (*s, *e));
            let mut next = original.clone();
            for (bs, be, text) in byte_edits.into_iter().rev() {
                next.replace_range(bs..be, &text);
            }
            final_block_srcs[*bi] = next;
        }

        let mut frontmatter_pending: Option<String> = None;
        if let Some((fm, _)) = frontmatter_op {
            if first_is_frontmatter && !consumed[0] {
                final_block_srcs[0] = fm;
            } else {
                frontmatter_pending = Some(fm);
            }
        }

        // 按原块顺序重组最终块序列，并在插入/替换的新块两侧补齐空行分隔。
        let mut out: Vec<String> = Vec::new();
        let mut pending_blank = false;
        let mut i = 0usize;
        while i < n {
            if let Some((group, _)) = insertions.remove(&i) {
                append_new_blocks(&mut out, &mut pending_blank, group);
            }
            if let Some((end, group, _)) = replacements.get(&i) {
                let end = *end;
                let group = group.clone();
                append_new_blocks(&mut out, &mut pending_blank, group);
                i = end + 1;
                continue;
            }
            if consumed[i] || (doc_was_empty && final_block_srcs[i].is_empty()) {
                i += 1;
                continue;
            }
            append_original_block(&mut out, &mut pending_blank, final_block_srcs[i].clone());
            i += 1;
        }
        if let Some((group, _)) = insertions.remove(&n) {
            append_new_blocks(&mut out, &mut pending_blank, group);
        }
        if let Some(fm) = frontmatter_pending {
            if out.iter().all(|s| s.trim().is_empty()) {
                out = vec![fm];
            } else {
                out.insert(0, fm);
            }
        }
        // 删除/清空块后可能留下相邻空块（原内容两侧各有一条空行），合并为一条；
        // 消费首/尾块后遗留的空块也从边缘裁掉，避免输出多余空行。
        if structural && had_empty_replacement {
            let mut dedup: Vec<String> = Vec::with_capacity(out.len());
            for block in out {
                if block.is_empty() && dedup.last().is_some_and(|s| s.is_empty()) {
                    continue;
                }
                dedup.push(block);
            }
            out = dedup;
        }
        if structural {
            if n > 0 && consumed[0] {
                while out.first().is_some_and(|s| s.is_empty()) {
                    out.remove(0);
                }
            }
            if n > 0 && consumed[n - 1] {
                while out.last().is_some_and(|s| s.is_empty()) {
                    out.pop();
                }
            }
        }
        let new_source = out.join("\n");
        if new_source == src {
            return Err("变更集没有产生任何实际修改".to_string());
        }
        if deleted_total > 2000 || (deleted_total > 200 && deleted_total * 5 > old_chars) {
            risky = true;
        }
        Ok(ResolvedChange {
            new_source,
            summaries,
            deleted_chars: deleted_total,
            added_chars: added_total,
            risky,
        })
    }

    fn preview_for_change(&self, change: &ChangeSet, resolved: &ResolvedChange) -> ChangePreview {
        let payload = serde_json::to_string(change).unwrap_or_default();
        let proposal_id = format!(
            "prop-{}-{:016x}",
            self.doc.rev,
            fnv1a64(&format!("{payload}|{}", self.doc.rev))
        );
        let summary_parts: Vec<String> = resolved
            .summaries
            .iter()
            .map(|s| s.summary.clone())
            .collect();
        let summary = if summary_parts.is_empty() {
            "无变更".to_string()
        } else {
            summary_parts.join("；")
        };
        ChangePreview {
            proposal_id,
            mode: match change.mode {
                ChangeMode::Apply => "apply".to_string(),
                ChangeMode::Propose => "propose".to_string(),
            },
            base_revision: change.base_revision.unwrap_or(0),
            current_revision: self.doc.rev,
            target_document: None,
            intent: change.intent.clone(),
            summary,
            changes: resolved.summaries.clone(),
            deleted_chars: resolved.deleted_chars,
            added_chars: resolved.added_chars,
            risky: resolved.risky,
        }
    }

    /// 把已经校验过的 ChangeSet 落到文档：单步撤销事务 + 写前备份快照。
    fn apply_resolved_change(
        &mut self,
        change: &ChangeSet,
        resolved: &ResolvedChange,
    ) -> Result<ChangeResult, String> {
        let previous_revision = self.doc.rev;
        self.snapshot_agent_backup();
        self.doc.record();
        let target_source = resolved.new_source.clone();
        let current_len = self.doc.source().len();
        let applied_with_incremental =
            self.doc
                .replace_source_range(0, current_len, &target_source);
        if !applied_with_incremental || self.doc.source() != target_source {
            self.doc.set_source(&target_source);
        }
        self.doc.record();
        self.after_write();
        let revision = self.doc.rev;
        let source_hash = fnv_hex(&self.doc.source());
        let op_count = change.ops.len();
        let message = format!(
            "已应用变更集（{} 处操作，-{} 字 / +{} 字），文档 revision {} → {}",
            op_count, resolved.deleted_chars, resolved.added_chars, previous_revision, revision
        );
        Ok(ChangeResult {
            ok: true,
            revision,
            previous_revision,
            document_id: None,
            source_hash,
            op_count,
            deleted_chars: resolved.deleted_chars,
            added_chars: resolved.added_chars,
            message,
        })
    }

    /// 写入后统一刷新大纲、统计与活动块下标；清掉可能过期的表格草稿。
    fn outline_refresh(&mut self) {
        *self.outline = self.doc.outline();
        *self.stats = self.doc.stats();
    }

    fn after_write(&mut self) {
        *self.outline = self.doc.outline();
        *self.stats = self.doc.stats();
        if self.editor.active >= self.doc.blocks.len() {
            self.editor.active = self.doc.blocks.len().saturating_sub(1);
        }
        self.editor.table_draft = None;
        self.editor.table_sel = None;
        self.editor.table_cell = None;
        self.wrote_current = true;
    }

    /// 与源码字节区间 `start..end` 有交集的块下标列表。
    fn blocks_in_byte_range(&self, start: usize, end: usize) -> Vec<usize> {
        let mut out = Vec::new();
        if self.doc.blocks.is_empty() {
            return out;
        }
        let end = if end > start { end - 1 } else { start };
        let mut pos = 0usize;
        for (i, block) in self.doc.blocks.iter().enumerate() {
            let bs = pos;
            let be = bs + block.source().len();
            if be >= start && bs <= end {
                out.push(i);
            }
            pos = be + 1;
        }
        out
    }

    /// 找到字节偏移所在（或最靠近）的块下标，用于流式写入时自动滚动跟随。
    fn block_index_at_byte(&self, offset: usize) -> Option<usize> {
        if self.doc.blocks.is_empty() {
            return None;
        }
        let mut pos = 0usize;
        let mut last = 0usize;
        for (i, block) in self.doc.blocks.iter().enumerate() {
            let bs = pos;
            let be = bs + block.source().len();
            if offset <= be {
                return Some(i);
            }
            last = i;
            pos = be + 1;
        }
        Some(last)
    }

    /// P1：按块 / 字符定位并高亮。单文档宿主只接受当前文档。
    fn reveal_block_range(
        &mut self,
        block: Option<usize>,
        start: Option<usize>,
        end: Option<usize>,
    ) -> Result<RevealResult, String> {
        let n = self.doc.blocks.len();
        if n == 0 {
            return Err("当前文档没有可定位的块".to_string());
        }
        let bi = block.unwrap_or(self.editor.active).min(n - 1);
        let block_chars = self.doc.blocks[bi].source().chars().count();
        let start = start.unwrap_or(0).min(block_chars);
        let end = end.unwrap_or(start).min(block_chars).max(start);
        self.editor.active = bi;
        self.editor.scroll_req = Some(bi);
        self.editor.scroll_top = true;
        self.editor.focus_req = Some(bi);
        self.editor.caret_req = Some((bi, start));
        self.editor.last_cursor = start;
        self.editor.cross_sel = None;
        self.editor.last_sel = (end > start).then_some((bi, start, end));
        self.editor.ai_write_highlight = Some(crate::editor::AiWriteHighlight {
            blocks: vec![bi],
            started: std::time::Instant::now(),
            duration: 2.4,
        });
        Ok(RevealResult {
            ok: true,
            document_id: None,
            block: bi,
            revision: self.doc.rev,
            message: format!("已定位到块 #{bi}（字符 {start}..{end}）"),
        })
    }

    fn create_doc_impl(
        &mut self,
        title: Option<&str>,
        path: Option<&Path>,
        markdown: Option<&str>,
    ) -> Result<OpenDocumentInfo, String> {
        let content = markdown.unwrap_or("");
        let path = if let Some(p) = path {
            let p = if p.is_absolute() {
                p.to_path_buf()
            } else {
                self.fallback_dir.join(p)
            };
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("创建目录失败 {}：{e}", parent.display()))?;
            }
            std::fs::write(&p, content)
                .map_err(|e| format!("写入新文档失败 {}：{e}", p.display()))?;
            Some(p)
        } else {
            None
        };
        let _ = title;
        *self.doc = crate::document::Document::new(content, path.clone());
        *self.editor = EditorState::default();
        *self.outline = self.doc.outline();
        *self.stats = self.doc.stats();
        self.wrote_current = true;
        Ok(OpenDocumentInfo {
            id: 0,
            title: title
                .filter(|t| !t.trim().is_empty())
                .map(|t| t.to_string())
                .or_else(|| {
                    path.as_ref()
                        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
                })
                .unwrap_or_else(|| "未命名".to_string()),
            path,
            dirty: self.doc.dirty,
            revision: self.doc.rev,
        })
    }

    fn open_doc_impl(&mut self, path: &Path) -> Result<OpenDocumentInfo, String> {
        let p = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.fallback_dir.join(path)
        };
        let source = std::fs::read_to_string(&p)
            .map_err(|e| format!("打开文档失败 {}：{e}", p.display()))?;
        *self.doc = crate::document::Document::new(&source, Some(p.clone()));
        *self.editor = EditorState::default();
        *self.outline = self.doc.outline();
        *self.stats = self.doc.stats();
        self.wrote_current = true;
        Ok(OpenDocumentInfo {
            id: 0,
            title: p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "未命名".to_string()),
            path: Some(p),
            dirty: self.doc.dirty,
            revision: self.doc.rev,
        })
    }

    fn save_doc_impl(&mut self, path: Option<&Path>) -> Result<OpenDocumentInfo, String> {
        if let Some(p) = path {
            let p = if p.is_absolute() {
                p.to_path_buf()
            } else {
                self.fallback_dir.join(p)
            };
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("创建目录失败 {}：{e}", parent.display()))?;
            }
            self.doc.path = Some(p);
        }
        let Some(p) = self.doc.path.clone() else {
            return Err("当前文档尚未保存，请先提供保存路径（另存为）".to_string());
        };
        self.doc
            .save()
            .map_err(|e| format!("保存失败 {}：{e}", p.display()))?;
        Ok(OpenDocumentInfo {
            id: 0,
            title: p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "未命名".to_string()),
            path: Some(p),
            dirty: self.doc.dirty,
            revision: self.doc.rev,
        })
    }

    fn insert_component_impl(&mut self, req: &ComponentRequest) -> Result<ChangeResult, String> {
        let markdown = component_markdown(req)?;
        let n = self.doc.blocks.len();
        let op = if let (Some(start), Some(end)) = (req.replace_start, req.replace_end) {
            ChangeOp::ReplaceBlocks {
                start: start.min(n.saturating_sub(1)),
                end: end.min(n.saturating_sub(1)),
                content: markdown,
            }
        } else if let Some(after) = req.after_block {
            ChangeOp::InsertBlockAfter {
                block: after.min(n.saturating_sub(1)),
                content: markdown,
            }
        } else {
            ChangeOp::InsertBlockAfter {
                block: n.saturating_sub(1),
                content: markdown,
            }
        };
        let change = ChangeSet {
            base_revision: Some(self.doc.rev),
            target_document: None,
            intent: Some(format!("插入 {} 组件", req.kind)),
            mode: ChangeMode::Apply,
            ops: vec![op],
        };
        self.apply_change_set(&change)
    }

    fn undo_last_change_impl(&mut self) -> Result<ChangeResult, String> {
        let prev = self.doc.rev;
        if !self.doc.undo() {
            return Err("没有可撤销的修改".to_string());
        }
        self.after_write();
        let revision = self.doc.rev;
        Ok(ChangeResult {
            ok: true,
            revision,
            previous_revision: prev,
            document_id: None,
            source_hash: fnv_hex(&self.doc.source()),
            op_count: 1,
            deleted_chars: 0,
            added_chars: 0,
            message: format!("已撤销最近一次修改，文档 revision {prev} → {revision}"),
        })
    }

    fn workspace_index_info_impl(&mut self) -> WorkspaceIndexInfo {
        match self.workspace_index.as_ref() {
            None => WorkspaceIndexInfo {
                supported: true,
                enabled: false,
                status: "off".into(),
                ..WorkspaceIndexInfo::default()
            },
            Some(index) => match index.stats() {
                Ok(stats) => WorkspaceIndexInfo {
                    supported: true,
                    enabled: true,
                    status: if index.exists() {
                        "ready".into()
                    } else {
                        "stale".into()
                    },
                    indexed_documents: stats.indexed_documents,
                    last_indexed_at: stats.last_indexed_at,
                    size_bytes: stats.size_bytes,
                },
                Err(_) => WorkspaceIndexInfo {
                    supported: true,
                    enabled: true,
                    status: "error".into(),
                    ..WorkspaceIndexInfo::default()
                },
            },
        }
    }

    fn workspace_info_impl(&mut self) -> WorkspaceInfo {
        let root = if self.workspace_root.as_os_str().is_empty() {
            self.default_cwd()
        } else {
            self.workspace_root.clone()
        };
        build_workspace_info(&root, self.open_documents(), self.workspace_index.as_ref())
    }

    fn workspace_search_impl(
        &mut self,
        query: &str,
        limit: usize,
        path_glob: Option<&str>,
        tag: Option<&str>,
    ) -> Result<WorkspaceSearchResult, String> {
        let Some(index) = self.workspace_index.as_ref() else {
            return Err("WORKSPACE_INDEX_DISABLED: 本地工作区索引尚未启用。请让用户在「设置 → 智能体 → 工作区索引」或命令面板「AI：在工作区中查找相关笔记」中确认启用后重试；不要扫描整个磁盘。".to_string());
        };
        build_workspace_search_result(index, query, limit, path_glob, tag)
    }
}

impl HostAccess for MarkdHost<'_> {
    fn read_file(&mut self, path: &Path) -> Result<String, String> {
        if let Some(current) = &self.doc.path {
            if same_path(current, path) {
                return Ok(self.doc.source());
            }
        }
        std::fs::read_to_string(path).map_err(|e| format!("读取失败 {}：{e}", path.display()))
    }

    fn write_file(&mut self, path: &Path, content: &str) -> Result<(), String> {
        if let Some(current) = &self.doc.path {
            if same_path(current, path) {
                if self.doc.source() != content {
                    self.snapshot_agent_backup();
                    self.doc.record();
                    self.doc.set_source(content);
                    self.doc.record();
                    self.after_write();
                }
                return Ok(());
            }
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建目录失败 {}：{e}", parent.display()))?;
        }
        let tmp = path.with_extension("markd-acp-tmp");
        std::fs::write(&tmp, content).map_err(|e| format!("写入失败 {}：{e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("写入失败 {}：{e}", path.display())
        })
    }

    fn default_cwd(&mut self) -> PathBuf {
        self.doc
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|p| p.is_dir())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.fallback_dir.clone())
    }

    fn current_context_file(&mut self) -> Option<PathBuf> {
        self.doc.path.as_ref().map(|p| {
            if p.is_absolute() {
                p.clone()
            } else {
                std::env::current_dir()
                    .map(|cwd| cwd.join(p))
                    .unwrap_or_else(|_| p.clone())
            }
        })
    }

    fn editor_context(&mut self) -> EditorContext {
        let saved_path = self.current_context_file();
        let has_selection = self.editor.cross_sel.is_some()
            || crate::editor::selection_text(self.doc, self.editor).is_some();
        EditorContext {
            saved_path,
            has_selection,
        }
    }

    fn host_capabilities(&mut self) -> HostCapabilities {
        HostCapabilities::markd(false)
    }

    fn document_snapshot(&mut self) -> DocumentSnapshot {
        self.snapshot_document()
    }

    fn apply_source_edit(
        &mut self,
        start: usize,
        end: usize,
        replacement: &str,
    ) -> Result<(), String> {
        if self.doc.path.is_none() {
            return Err("当前文档尚未保存，请先保存（Cmd/Ctrl+S）后再写入".to_string());
        }
        let src = self.doc.source();
        if start > end
            || end > src.len()
            || !src.is_char_boundary(start)
            || !src.is_char_boundary(end)
        {
            return Err("编辑区间无效（文档可能已变化），请重新读取文档后再试".to_string());
        }
        if src[start..end] == *replacement {
            return Ok(());
        }
        self.snapshot_agent_backup();
        self.doc.record();
        if !self.doc.replace_source_range(start, end, replacement) {
            let mut next = src;
            next.replace_range(start..end, replacement);
            self.doc.set_source(&next);
        }
        self.doc.record();
        self.after_write();
        Ok(())
    }

    fn propose_change_set(&mut self, change: &ChangeSet) -> Result<ChangePreview, String> {
        let resolved = self.resolve_change_set(change)?;
        let mut preview = self.preview_for_change(change, &resolved);
        preview.target_document = self.current_document_id();
        Ok(preview)
    }

    fn apply_change_set(&mut self, change: &ChangeSet) -> Result<ChangeResult, String> {
        let resolved = self.resolve_change_set(change)?;
        let mut result = self.apply_resolved_change(change, &resolved)?;
        result.document_id = self.current_document_id();
        Ok(result)
    }

    fn supports_stream_edit(&self) -> bool {
        true
    }

    fn begin_stream_edit(&mut self) -> Result<(), String> {
        if self.doc.path.is_none() {
            return Err("当前文档尚未保存，请先保存（Cmd/Ctrl+S）后再写入".to_string());
        }
        // Agent 流式写入前先记一份原内容备份，并把此前用户尚未闭合的编辑收成一组；
        // 动画期间的多次 stream_replace 才会独立累计成同一组，提交时记一步撤销、取消时整组回滚。
        self.snapshot_agent_backup();
        self.doc.record();
        self.editor.ai_write_highlight = None;
        Ok(())
    }

    fn stream_replace(
        &mut self,
        start: usize,
        end: usize,
        replacement: &str,
    ) -> Result<(), String> {
        if self.doc.path.is_none() {
            return Err("当前文档尚未保存，请先保存（Cmd/Ctrl+S）后再写入".to_string());
        }
        let src = self.doc.source();
        if start > end
            || end > src.len()
            || !src.is_char_boundary(start)
            || !src.is_char_boundary(end)
        {
            return Err("编辑区间无效（文档可能已变化），请重新读取文档后再试".to_string());
        }
        if !self.doc.replace_source_range(start, end, replacement) {
            let mut next = src;
            next.replace_range(start..end, replacement);
            self.doc.set_source(&next);
        }
        // 自动滚动跟随写入位置：定位刚写下的这一块（盒子）并请求滚动，
        // 落点靠近视口下缘时编辑器会带着滚动条一起跟到最新写入内容。
        let end = start + replacement.len();
        let touched = self.blocks_in_byte_range(start, end);
        let follow = touched
            .iter()
            .rev()
            .find(|idx| {
                self.doc
                    .blocks
                    .get(**idx)
                    .is_some_and(|b| !b.source().trim().is_empty())
            })
            .copied()
            .or_else(|| touched.last().copied())
            .or_else(|| self.block_index_at_byte(start));
        if let Some(idx) = follow {
            self.editor.active = idx;
            self.editor.scroll_req = Some(idx);
            self.editor.scroll_top = false;
            self.editor.scroll_follow = true;
        }
        self.after_write();
        Ok(())
    }

    fn commit_stream_edit(&mut self) -> Result<(), String> {
        // 动画期间所有编辑都攒在 pending 里，这里一次闭合为一组撤销。
        self.doc.record();
        self.after_write();
        Ok(())
    }

    fn rollback_stream_edit(&mut self) -> Result<(), String> {
        self.doc.rollback_pending();
        *self.outline = self.doc.outline();
        *self.stats = self.doc.stats();
        if self.editor.active >= self.doc.blocks.len() {
            self.editor.active = self.doc.blocks.len().saturating_sub(1);
        }
        self.editor.table_draft = None;
        self.editor.table_sel = None;
        self.editor.table_cell = None;
        self.editor.ai_write_highlight = None;
        self.wrote_current = false;
        Ok(())
    }

    fn highlight_written_range(&mut self, start: usize, end: usize) {
        let mut blocks = self.blocks_in_byte_range(start, end);
        if blocks.is_empty() && !self.doc.blocks.is_empty() {
            blocks.push(self.block_index_at_byte(start).unwrap_or(0));
        }
        if !blocks.is_empty() {
            self.editor.ai_write_highlight = Some(crate::editor::AiWriteHighlight {
                blocks,
                started: std::time::Instant::now(),
                duration: 2.4,
            });
        }
    }

    fn plan_write_target(
        &mut self,
        target: WriteTarget,
        content: &str,
    ) -> Result<Option<(usize, usize, String)>, String> {
        if self.doc.path.is_none() {
            return Err("当前文档尚未保存，请先保存（Cmd/Ctrl+S）后再写入".to_string());
        }
        let content = content.trim_end();
        if content.trim().is_empty() {
            return Err("写入内容为空".to_string());
        }
        let src = self.doc.source();
        match target {
            WriteTarget::Append => {
                let mut insert = String::new();
                if !src.is_empty() {
                    if !src.ends_with('\n') {
                        insert.push('\n');
                    }
                    if !src.ends_with("\n\n") {
                        insert.push('\n');
                    }
                }
                insert.push_str(content);
                insert.push('\n');
                let len = src.len();
                Ok(Some((len, len, insert)))
            }
            WriteTarget::Cursor => {
                if self.doc.blocks.is_empty() {
                    return Ok(Some((0, src.len(), content.to_string())));
                }
                let active = self.editor.active.min(self.doc.blocks.len() - 1);
                let at = active + 1;
                if at < self.doc.blocks.len() {
                    let mut pos = 0usize;
                    for b in &self.doc.blocks[..at] {
                        pos += b.source().len() + 1;
                    }
                    Ok(Some((pos, pos, format!("{content}\n"))))
                } else if src.is_empty() {
                    Ok(Some((0, 0, content.to_string())))
                } else {
                    let len = src.len();
                    Ok(Some((len, len, format!("\n{content}"))))
                }
            }
            WriteTarget::ReplaceAll => Ok(Some((0, src.len(), content.to_string()))),
            WriteTarget::Selection => Ok(None),
        }
    }

    fn write_markdown(&mut self, target: WriteTarget, content: &str) -> Result<(), String> {
        if self.doc.path.is_none() {
            return Err("当前文档尚未保存，请先保存（Cmd/Ctrl+S）后再写入".to_string());
        }
        let content = content.trim_end();
        if content.trim().is_empty() {
            return Err("写入内容为空".to_string());
        }
        if target == WriteTarget::Selection && !self.editor_context().has_selection {
            return Err("当前没有选中内容，无法替换选区".to_string());
        }
        self.snapshot_agent_backup();
        self.doc.record();
        match target {
            WriteTarget::Append => {
                let src = self.doc.source();
                let mut insert = String::new();
                if !src.is_empty() {
                    if !src.ends_with('\n') {
                        insert.push('\n');
                    }
                    if !src.ends_with("\n\n") {
                        insert.push('\n');
                    }
                }
                insert.push_str(content);
                insert.push('\n');
                let len = src.len();
                if !self.doc.replace_source_range(len, len, &insert) {
                    let mut next = src;
                    next.push_str(&insert);
                    self.doc.set_source(&next);
                }
            }
            WriteTarget::Cursor => {
                if self.doc.blocks.is_empty() {
                    self.doc.set_source(content);
                    self.editor.active = 0;
                } else {
                    let active = self.editor.active.min(self.doc.blocks.len() - 1);
                    self.doc.insert_block_after(active, content);
                    let inserted = (active + 1).min(self.doc.blocks.len().saturating_sub(1));
                    self.editor.active = inserted;
                    self.editor.scroll_req = Some(inserted);
                    self.editor.scroll_top = false;
                    self.editor.caret_req = Some((inserted, 0));
                    self.editor.sel = None;
                    self.editor.last_sel = None;
                    self.editor.cross_sel = None;
                }
            }
            WriteTarget::Selection => {
                if !self.editor_context().has_selection {
                    return Err("当前没有选中内容，无法替换选区".to_string());
                }
                if !crate::editor::paste_text(self.doc, self.editor, content) {
                    return Err("替换选区失败：请重新选中要替换的文字".to_string());
                }
            }
            WriteTarget::ReplaceAll => {
                self.doc.set_source(content);
            }
        }
        self.doc.record();
        self.after_write();
        Ok(())
    }

    fn reveal_range(
        &mut self,
        document: Option<&str>,
        block: Option<usize>,
        start: Option<usize>,
        end: Option<usize>,
    ) -> Result<RevealResult, String> {
        if let Some(sel) = document.map(str::trim).filter(|s| !s.is_empty()) {
            let current_match = self.doc.path.as_ref().is_some_and(|p| {
                p.display().to_string().eq_ignore_ascii_case(sel)
                    || p.file_name()
                        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(sel))
                    || p.file_stem()
                        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(sel))
            });
            if !current_match && sel != "current" {
                return Err(format!("当前宿主只有一篇文档，找不到“{sel}”"));
            }
        }
        self.reveal_block_range(block, start, end)
    }

    fn create_document(
        &mut self,
        title: Option<&str>,
        path: Option<&Path>,
        markdown: Option<&str>,
    ) -> Result<OpenDocumentInfo, String> {
        self.create_doc_impl(title, path, markdown)
    }

    fn open_document(&mut self, path: &Path) -> Result<OpenDocumentInfo, String> {
        self.open_doc_impl(path)
    }

    fn save_document(
        &mut self,
        document: Option<&str>,
        path: Option<&Path>,
    ) -> Result<OpenDocumentInfo, String> {
        if let Some(sel) = document.map(str::trim).filter(|s| !s.is_empty()) {
            let current_match = self.doc.path.as_ref().is_some_and(|p| {
                p.display().to_string().eq_ignore_ascii_case(sel)
                    || p.file_name()
                        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(sel))
            });
            if !current_match && sel != "current" {
                return Err(format!("当前宿主只有一篇文档，找不到“{sel}”"));
            }
        }
        self.save_doc_impl(path)
    }

    fn insert_component(&mut self, request: &ComponentRequest) -> Result<ChangeResult, String> {
        self.insert_component_impl(request)
    }

    fn workspace_index_info(&mut self) -> WorkspaceIndexInfo {
        self.workspace_index_info_impl()
    }

    fn workspace_info(&mut self) -> WorkspaceInfo {
        self.workspace_info_impl()
    }

    fn workspace_search(
        &mut self,
        query: &str,
        limit: usize,
        path_glob: Option<&str>,
        tag: Option<&str>,
    ) -> Result<WorkspaceSearchResult, String> {
        self.workspace_search_impl(query, limit, path_glob, tag)
    }

    fn undo_last_change(&mut self) -> Result<ChangeResult, String> {
        self.undo_last_change_impl()
    }
}
/// MarkdAiHost 在 MarkdAI 页内新建/打开文档时使用的临时 uid 起点；
/// 宿主返回后由 `markd_ai_view` 为这些文档创建真实标签页并替换 uid。
pub(super) const SYNTHETIC_DOC_UID_BASE: u64 = 1 << 63;

/// MarkdAI 多标签宿主里的一篇已打开文档：文档状态 + 标签元数据。
pub(super) struct MarkdAiDocument {
    pub uid: u64,
    pub title: String,
    pub doc: crate::document::Document,
    pub editor: EditorState,
    pub outline: Vec<OutlineItem>,
    pub stats: Stats,
    /// 是否是用户最近一次激活的文档标签（用于默认目标提示）。
    pub last_active: bool,
}

/// MarkdAI 页面的多文档宿主：持有所有打开的文档标签状态，写入工具默认作用在
/// 当前目标文档上；支持列出/切换目标、按用户指令自动选文档，以及按路径直接
/// 读写任意一篇已打开文档。
pub(super) struct MarkdAiHost<'a> {
    pub docs: &'a mut Vec<MarkdAiDocument>,
    pub current: Option<usize>,
    /// 持久化的显式目标（`MarkdApp::markd_ai_target_uid`）：用户或智能体切换目标后写回。
    pub selected_override: &'a mut Option<u64>,
    pub fallback_dir: PathBuf,
    /// 当前工作区根目录（工作区信息、最近文件与索引根）。
    pub workspace_root: PathBuf,
    /// 已启用时传入的本地工作区索引（P2-A）；未启用为 None。
    pub workspace_index: Option<WorkspaceIndex>,
    pub wrote_current: bool,
    pub wrote_title: Option<String>,
    /// 可选的本地版本备份：Agent 写入前记录目标文档原内容快照。
    pub backup: Option<&'a mut BackupUi>,
}

impl MarkdAiHost<'_> {
    fn current_uid(&self) -> Option<u64> {
        self.current.and_then(|i| self.docs.get(i)).map(|d| d.uid)
    }

    fn info_of(&self, idx: usize) -> OpenDocumentInfo {
        let d = &self.docs[idx];
        OpenDocumentInfo {
            id: d.uid,
            title: d.title.clone(),
            path: d.doc.path.clone(),
            dirty: d.doc.dirty,
            revision: d.doc.rev,
        }
    }

    fn doc_keys(doc: &MarkdAiDocument) -> Vec<String> {
        let mut keys = vec![doc.title.clone()];
        if let Some(path) = &doc.doc.path {
            keys.push(path.display().to_string());
            if let Some(name) = path.file_name() {
                keys.push(name.to_string_lossy().into_owned());
            }
            if let Some(stem) = path.file_stem() {
                keys.push(stem.to_string_lossy().into_owned());
            }
        }
        keys.into_iter()
            .map(|k| k.trim().to_lowercase())
            .filter(|k| !k.is_empty())
            .collect()
    }

    fn doc_matches_exact(doc: &MarkdAiDocument, selector_lc: &str) -> bool {
        Self::doc_keys(doc).iter().any(|k| k == selector_lc)
    }

    fn doc_matches_partial(doc: &MarkdAiDocument, selector_lc: &str) -> bool {
        if selector_lc.chars().count() < 2 {
            return false;
        }
        Self::doc_keys(doc).iter().any(|k| k.contains(selector_lc))
    }

    fn open_docs_summary(&self) -> String {
        self.docs
            .iter()
            .map(|d| format!("{}（#{}）", d.title, d.uid))
            .collect::<Vec<_>>()
            .join("、")
    }

    fn switch_to(&mut self, idx: usize) -> OpenDocumentInfo {
        let uid = self.docs[idx].uid;
        self.current = Some(idx);
        *self.selected_override = Some(uid);
        self.info_of(idx)
    }

    /// 解析工作区提案目标：优先匹配已打开文档，否则视作工作区内的磁盘 Markdown 相对路径。
    fn resolve_workspace_target_index(&self, target: &str) -> Result<Option<usize>, String> {
        let selector = target.trim();
        if selector.is_empty() {
            return Err("target_document 不能为空".to_string());
        }
        if let Ok(id) = selector.parse::<u64>() {
            if let Some(idx) = self.docs.iter().position(|d| d.uid == id) {
                return Ok(Some(idx));
            }
        }
        let root = if self.workspace_root.as_os_str().is_empty() {
            self.fallback_dir.clone()
        } else {
            self.workspace_root.clone()
        };
        // 先按路径尝试匹配已打开文档（工作区相对路径或绝对路径）。
        if selector.contains('/')
            || selector.contains('\\')
            || selector.to_ascii_lowercase().ends_with(".md")
            || selector.to_ascii_lowercase().ends_with(".markdown")
        {
            let candidate = {
                let p = PathBuf::from(selector);
                if p.is_absolute() { p } else { root.join(p) }
            };
            if let Some(idx) = self.docs.iter().position(|d| {
                d.doc
                    .path
                    .as_deref()
                    .is_some_and(|p| same_path(p, &candidate))
            }) {
                return Ok(Some(idx));
            }
        }
        let selector_lc = selector.to_lowercase();
        let mut exact: Vec<usize> = self
            .docs
            .iter()
            .enumerate()
            .filter(|(_, d)| Self::doc_matches_exact(d, &selector_lc))
            .map(|(i, _)| i)
            .collect();
        if exact.is_empty() {
            exact = self
                .docs
                .iter()
                .enumerate()
                .filter(|(_, d)| Self::doc_matches_partial(d, &selector_lc))
                .map(|(i, _)| i)
                .collect();
        }
        match exact.as_slice() {
            [idx] => Ok(Some(*idx)),
            [] => Ok(None),
            many => Err(format!(
                "“{selector}”匹配到多个打开的文档：{}。请使用完整文件名、路径或文档 id。",
                many.iter()
                    .map(|&i| format!("{}（#{}）", self.docs[i].title, self.docs[i].uid))
                    .collect::<Vec<_>>()
                    .join("、")
            )),
        }
    }

    /// 构造单篇工作区预览项（打开文档按 revision，未打开磁盘文档按源码哈希）。
    fn preview_workspace_item(
        &mut self,
        change: &DocumentChangeSet,
        group_id: &str,
        item_idx: usize,
        root: &Path,
    ) -> Result<WorkspacePreviewItem, String> {
        let doc_idx = self.resolve_workspace_target_index(&change.target_document)?;
        if let Some(idx) = doc_idx {
            let uid = self.docs[idx].uid;
            let title = self.docs[idx].title.clone();
            let doc_path = self.docs[idx].doc.path.clone();
            let rel_path = doc_path
                .as_ref()
                .map(|p| workspace_relative_display(root, p))
                .unwrap_or_else(|| change.target_document.clone());
            let resolved_path = doc_path.as_ref().map(|p| p.display().to_string());
            let old_source = self.docs[idx].doc.source();
            let current_rev = self.docs[idx].doc.rev;
            let base_rev = change.base_revision.unwrap_or(current_rev);
            let base_hash = fnv_hex(&old_source);
            let mut item = WorkspacePreviewItem {
                proposal_id: format!("{group_id}-{item_idx}"),
                target_document: change.target_document.clone(),
                document_id: Some(uid),
                title,
                path: rel_path,
                resolved_path,
                base_revision: base_rev,
                base_hash: base_hash.clone(),
                added_chars: 0,
                deleted_chars: 0,
                preview: ChangePreview {
                    proposal_id: format!("{group_id}-{item_idx}"),
                    mode: "propose".into(),
                    base_revision: base_rev,
                    current_revision: current_rev,
                    target_document: Some(uid),
                    intent: None,
                    summary: String::new(),
                    changes: Vec::new(),
                    deleted_chars: 0,
                    added_chars: 0,
                    risky: false,
                },
                error: None,
                old_source: old_source.clone(),
                new_source: old_source.clone(),
            };
            if change.ops.is_empty() {
                item.error = Some("ops 不能为空".to_string());
                return Ok(item);
            }
            if change.base_revision.is_none() {
                item.error = Some("打开文档必须提供 base_revision".to_string());
                return Ok(item);
            }
            if base_rev != current_rev {
                item.error = Some(format!(
                    "确认前文档已被修改：提案基于 r{base_rev}，当前 r{current_rev}"
                ));
                return Ok(item);
            }
            if let Some(hash) = &change.base_hash {
                if hash != &base_hash {
                    item.error = Some("确认前文档内容已被修改（源码哈希不一致）".into());
                    return Ok(item);
                }
            }
            let ops = change.ops.clone();
            let outcome = self.with_slot(
                idx,
                || Err("目标文档不可用".to_string()),
                |host| {
                    let cs = ChangeSet {
                        base_revision: Some(base_rev),
                        target_document: None,
                        intent: Some(format!("工作区提案：{}", change.target_document)),
                        mode: ChangeMode::Propose,
                        ops: ops.clone(),
                    };
                    let resolved = host.resolve_change_set(&cs)?;
                    let mut preview = host.preview_for_change(&cs, &resolved);
                    preview.target_document = Some(uid);
                    preview.intent = Some(format!("工作区提案：{}", change.target_document));
                    Ok((preview, resolved.new_source))
                },
            );
            match outcome {
                Ok((mut preview, new_source)) => {
                    preview.proposal_id = item.proposal_id.clone();
                    item.added_chars = preview.added_chars;
                    item.deleted_chars = preview.deleted_chars;
                    item.preview = preview;
                    item.new_source = new_source;
                }
                Err(err) => {
                    item.error = Some(err);
                }
            }
            return Ok(item);
        }
        // 未打开的磁盘文档：必须是工作区根内 Markdown。
        let path = resolve_workspace_markdown_path(root, &change.target_document)?;
        let rel_path = workspace_relative_display(root, &path);
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| rel_path.clone());
        let exists = path.is_file();
        let old_source = if exists {
            std::fs::read_to_string(&path)
                .map_err(|e| format!("读取文档失败 {}：{e}", path.display()))?
        } else {
            String::new()
        };
        let base_hash = fnv_hex(&old_source);
        let mut item = WorkspacePreviewItem {
            proposal_id: format!("{group_id}-{item_idx}"),
            target_document: change.target_document.clone(),
            document_id: None,
            title,
            path: rel_path,
            resolved_path: Some(path.display().to_string()),
            base_revision: 0,
            base_hash: base_hash.clone(),
            added_chars: 0,
            deleted_chars: 0,
            preview: ChangePreview {
                proposal_id: format!("{group_id}-{item_idx}"),
                mode: "propose".into(),
                base_revision: 0,
                current_revision: 0,
                target_document: None,
                intent: None,
                summary: String::new(),
                changes: Vec::new(),
                deleted_chars: 0,
                added_chars: 0,
                risky: false,
            },
            error: None,
            old_source: old_source.clone(),
            new_source: old_source.clone(),
        };
        if !exists {
            item.error = Some(format!("文件不存在：{}", change.target_document));
            return Ok(item);
        }
        if change.ops.is_empty() {
            item.error = Some("ops 不能为空".to_string());
            return Ok(item);
        }
        if let Some(hash) = &change.base_hash {
            if hash != &base_hash {
                item.error = Some("确认前文件已被修改（源码哈希不一致）".into());
                return Ok(item);
            }
        }
        match resolve_ops_on_source(&path, &old_source, &change.ops) {
            Ok(resolved) => {
                let op_count = change.ops.len();
                let added = resolved.added_chars;
                let deleted = resolved.deleted_chars;
                let summary_parts: Vec<String> = resolved
                    .summaries
                    .iter()
                    .map(|s| s.summary.clone())
                    .collect();
                let summary = if summary_parts.is_empty() {
                    "无变更".to_string()
                } else {
                    summary_parts.join("；")
                };
                let preview = ChangePreview {
                    proposal_id: item.proposal_id.clone(),
                    mode: "propose".into(),
                    base_revision: 0,
                    current_revision: 0,
                    target_document: None,
                    intent: None,
                    summary,
                    changes: resolved.summaries.clone(),
                    deleted_chars: deleted,
                    added_chars: added,
                    risky: resolved.risky && op_count > 0,
                };
                item.added_chars = added;
                item.deleted_chars = deleted;
                item.preview = preview;
                item.new_source = resolved.new_source;
            }
            Err(err) => item.error = Some(err),
        }
        Ok(item)
    }

    fn propose_workspace_change_set_impl(
        &mut self,
        change: &WorkspaceChangeSet,
    ) -> Result<WorkspacePreview, String> {
        if change.changes.is_empty() {
            return Err("changes 不能为空：至少需要一篇文档的变更".to_string());
        }
        if change.changes.len() > WORKSPACE_MAX_DOCS {
            return Err(format!(
                "单次工作区提案最多 {WORKSPACE_MAX_DOCS} 篇文档，当前 {} 篇，请拆分提交",
                change.changes.len()
            ));
        }
        let root = if self.workspace_root.as_os_str().is_empty() {
            self.fallback_dir.clone()
        } else {
            self.workspace_root.clone()
        };
        let group_id = new_workspace_group_id();
        let created_at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let mut items = Vec::new();
        let mut summary = WorkspaceSummary::default();
        let mut total_chars = 0usize;
        for (idx, doc_change) in change.changes.iter().enumerate() {
            // 安全边界拒绝整批：路径必须工作区内 Markdown。
            let target_idx = self.resolve_workspace_target_index(&doc_change.target_document)?;
            if target_idx.is_none() {
                let _ = resolve_workspace_markdown_path(&root, &doc_change.target_document)?;
            }
            let item = self.preview_workspace_item(doc_change, &group_id, idx, &root)?;
            total_chars += item.old_source.chars().count() + item.new_source.chars().count();
            if item.error.is_some() {
                summary.conflicts += 1;
            } else {
                summary.added += item.added_chars;
                summary.deleted += item.deleted_chars;
            }
            items.push(item);
        }
        if total_chars > WORKSPACE_MAX_CHARS {
            return Err(format!(
                "单次工作区提案总字符约 {} KB，超过 {} KB 上限，请拆分提交",
                total_chars / 1024,
                WORKSPACE_MAX_CHARS / 1024
            ));
        }
        summary.documents = items.len();
        Ok(WorkspacePreview {
            ok: true,
            group_id,
            mode: "propose".into(),
            intent: change.intent.clone(),
            created_at,
            items,
            summary,
        })
    }

    fn apply_workspace_change_set_impl(
        &mut self,
        change: &WorkspaceChangeSet,
    ) -> Result<WorkspaceChangeResult, String> {
        if change.changes.is_empty() {
            return Err("changes 不能为空".to_string());
        }
        if change.changes.len() > WORKSPACE_MAX_DOCS {
            return Err(format!("单次最多应用 {WORKSPACE_MAX_DOCS} 篇文档变更"));
        }
        let root = if self.workspace_root.as_os_str().is_empty() {
            self.fallback_dir.clone()
        } else {
            self.workspace_root.clone()
        };
        let mut results = Vec::new();
        for doc_change in &change.changes {
            let target_idx = self.resolve_workspace_target_index(&doc_change.target_document)?;
            if let Some(idx) = target_idx {
                let uid = self.docs[idx].uid;
                let doc_path = self.docs[idx].doc.path.clone();
                let rel_path = doc_path
                    .as_ref()
                    .map(|p| workspace_relative_display(&root, p))
                    .unwrap_or_else(|| doc_change.target_document.clone());
                let current_rev = self.docs[idx].doc.rev;
                let current_src = self.docs[idx].doc.source();
                let current_hash = fnv_hex(&current_src);
                let Some(base_rev) = doc_change.base_revision else {
                    results.push(make_workspace_item_result(
                        doc_change.target_document.clone(),
                        rel_path,
                        Some(uid),
                        false,
                        Some("打开文档必须提供 base_revision".into()),
                        current_rev,
                        current_hash,
                        0,
                        0,
                        None,
                    ));
                    continue;
                };
                if base_rev != current_rev {
                    results.push(make_workspace_item_result(
                        doc_change.target_document.clone(),
                        rel_path,
                        Some(uid),
                        false,
                        Some(format!(
                            "文档已被修改（提案基于 r{base_rev}，当前 r{current_rev}），请重新生成"
                        )),
                        current_rev,
                        current_hash,
                        0,
                        0,
                        None,
                    ));
                    continue;
                }
                if let Some(hash) = &doc_change.base_hash {
                    if hash != &current_hash {
                        results.push(make_workspace_item_result(
                            doc_change.target_document.clone(),
                            rel_path,
                            Some(uid),
                            false,
                            Some("文档内容已被修改（源码哈希不一致），请重新生成".into()),
                            current_rev,
                            current_hash,
                            0,
                            0,
                            None,
                        ));
                        continue;
                    }
                }
                let ops = doc_change.ops.clone();
                let intent = change.intent.clone();
                let applied = self.with_slot(
                    idx,
                    || Err("目标文档不可用".to_string()),
                    |host| {
                        if host.doc.path.is_none() {
                            return Err("目标文档尚未保存，无法应用跨文档提案".to_string());
                        }
                        let cs = ChangeSet {
                            base_revision: Some(base_rev),
                            target_document: None,
                            intent: Some(intent),
                            mode: ChangeMode::Apply,
                            ops,
                        };
                        let result = host.apply_change_set(&cs)?;
                        Ok((result, host.doc.rev, fnv_hex(&host.doc.source())))
                    },
                );
                match applied {
                    Ok((result, rev, hash)) => {
                        results.push(make_workspace_item_result(
                            doc_change.target_document.clone(),
                            rel_path,
                            Some(uid),
                            true,
                            None,
                            rev,
                            hash,
                            result.added_chars,
                            result.deleted_chars,
                            Some(result),
                        ));
                    }
                    Err(err) => {
                        let current = self.docs[idx].doc.rev;
                        let hash = fnv_hex(&self.docs[idx].doc.source());
                        results.push(make_workspace_item_result(
                            doc_change.target_document.clone(),
                            rel_path,
                            Some(uid),
                            false,
                            Some(err),
                            current,
                            hash,
                            0,
                            0,
                            None,
                        ));
                    }
                }
                continue;
            }
            // 未打开磁盘文档：复核工作区安全与基线哈希后原子写入。
            let path = match resolve_workspace_markdown_path(&root, &doc_change.target_document) {
                Ok(p) => p,
                Err(err) => {
                    results.push(make_workspace_item_result(
                        doc_change.target_document.clone(),
                        doc_change.target_document.clone(),
                        None,
                        false,
                        Some(err),
                        0,
                        String::new(),
                        0,
                        0,
                        None,
                    ));
                    continue;
                }
            };
            let rel_path = workspace_relative_display(&root, &path);
            if !path.is_file() {
                results.push(make_workspace_item_result(
                    doc_change.target_document.clone(),
                    rel_path,
                    None,
                    false,
                    Some("文件不存在".into()),
                    0,
                    String::new(),
                    0,
                    0,
                    None,
                ));
                continue;
            }
            let old_source = match std::fs::read_to_string(&path) {
                Ok(s) => s,
                Err(e) => {
                    results.push(make_workspace_item_result(
                        doc_change.target_document.clone(),
                        rel_path,
                        None,
                        false,
                        Some(format!("读取失败：{e}")),
                        0,
                        String::new(),
                        0,
                        0,
                        None,
                    ));
                    continue;
                }
            };
            let old_hash = fnv_hex(&old_source);
            if let Some(base_hash) = &doc_change.base_hash {
                if base_hash != &old_hash {
                    results.push(make_workspace_item_result(
                        doc_change.target_document.clone(),
                        rel_path,
                        None,
                        false,
                        Some("确认前文件已被修改（源码哈希不一致），请重新生成".into()),
                        0,
                        old_hash,
                        0,
                        0,
                        None,
                    ));
                    continue;
                }
            }
            let resolved = match resolve_ops_on_source(&path, &old_source, &doc_change.ops) {
                Ok(r) => r,
                Err(err) => {
                    results.push(make_workspace_item_result(
                        doc_change.target_document.clone(),
                        rel_path,
                        None,
                        false,
                        Some(err),
                        0,
                        old_hash,
                        0,
                        0,
                        None,
                    ));
                    continue;
                }
            };
            let new_hash = fnv_hex(&resolved.new_source);
            let write_res = atomic_write_text(&path, &resolved.new_source);
            if let Err(err) = write_res {
                results.push(make_workspace_item_result(
                    doc_change.target_document.clone(),
                    rel_path,
                    None,
                    false,
                    Some(err),
                    0,
                    old_hash,
                    0,
                    0,
                    None,
                ));
                continue;
            }
            if let Some(backup) = self.backup.as_deref_mut() {
                let _ = backup.record_saved(&path, &old_source);
            }
            let result = ChangeResult {
                ok: true,
                revision: 0,
                previous_revision: 0,
                document_id: None,
                source_hash: new_hash.clone(),
                op_count: doc_change.ops.len(),
                deleted_chars: resolved.deleted_chars,
                added_chars: resolved.added_chars,
                message: format!("已写入磁盘文档 {}", rel_path),
            };
            results.push(make_workspace_item_result(
                doc_change.target_document.clone(),
                rel_path,
                None,
                true,
                None,
                0,
                new_hash,
                resolved.added_chars,
                resolved.deleted_chars,
                Some(result),
            ));
        }
        let mut summary = WorkspaceSummary::default();
        summary.documents = results.len();
        for r in &results {
            if r.ok {
                summary.added += r.added_chars;
                summary.deleted += r.deleted_chars;
            } else {
                summary.conflicts += 1;
            }
        }
        let ok = results.iter().all(|r| r.ok);
        Ok(WorkspaceChangeResult {
            ok,
            results,
            summary,
        })
    }

    fn with_slot<R>(
        &mut self,
        idx: usize,
        default: impl FnOnce() -> R,
        f: impl FnOnce(&mut MarkdHost<'_>) -> R,
    ) -> R {
        if idx >= self.docs.len() {
            return default();
        }
        let fallback_dir = self.fallback_dir.clone();
        let workspace_root = if self.workspace_root.as_os_str().is_empty() {
            fallback_dir.clone()
        } else {
            self.workspace_root.clone()
        };
        let workspace_index = self.workspace_index.clone();
        let backup = self.backup.as_deref_mut();
        let slot = &mut self.docs[idx];
        let title = slot.title.clone();
        let mut host = MarkdHost {
            doc: &mut slot.doc,
            editor: &mut slot.editor,
            outline: &mut slot.outline,
            stats: &mut slot.stats,
            fallback_dir,
            workspace_root,
            workspace_index,
            wrote_current: false,
            backup,
        };
        let out = f(&mut host);
        let wrote = host.wrote_current;
        drop(host);
        if wrote {
            self.wrote_current = true;
            self.wrote_title = Some(title);
        }
        out
    }

    fn with_current<R>(
        &mut self,
        default: impl FnOnce() -> R,
        f: impl FnOnce(&mut MarkdHost<'_>) -> R,
    ) -> R {
        let Some(idx) = self.current else {
            return default();
        };
        self.with_slot(idx, default, f)
    }
}

impl HostAccess for MarkdAiHost<'_> {
    fn read_file(&mut self, path: &Path) -> Result<String, String> {
        if let Some(idx) = self
            .docs
            .iter()
            .position(|d| d.doc.path.as_deref().is_some_and(|p| same_path(p, path)))
        {
            return Ok(self.docs[idx].doc.source());
        }
        std::fs::read_to_string(path).map_err(|e| format!("读取失败 {}：{e}", path.display()))
    }

    fn write_file(&mut self, path: &Path, content: &str) -> Result<(), String> {
        if let Some(idx) = self
            .docs
            .iter()
            .position(|d| d.doc.path.as_deref().is_some_and(|p| same_path(p, path)))
        {
            return self.with_slot(idx, || Ok(()), |host| host.write_file(path, content));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建目录失败 {}：{e}", parent.display()))?;
        }
        let tmp = path.with_extension("markd-acp-tmp");
        std::fs::write(&tmp, content).map_err(|e| format!("写入失败 {}：{e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("写入失败 {}：{e}", path.display())
        })
    }

    fn default_cwd(&mut self) -> PathBuf {
        let fallback = self.fallback_dir.clone();
        self.with_current(|| fallback, |host| host.default_cwd())
    }

    fn current_context_file(&mut self) -> Option<PathBuf> {
        self.with_current(|| None, |host| host.current_context_file())
    }

    fn open_documents(&mut self) -> Vec<OpenDocumentInfo> {
        (0..self.docs.len()).map(|i| self.info_of(i)).collect()
    }

    fn current_document_id(&mut self) -> Option<u64> {
        self.current_uid()
    }

    fn select_document(&mut self, selector: &str) -> Result<OpenDocumentInfo, String> {
        let selector = selector.trim();
        if selector.is_empty() {
            return Err("请提供要切换的文档标题、文件名、路径或 id".to_string());
        }
        if self.docs.is_empty() {
            return Err("当前没有打开的 Markdown 文档".to_string());
        }
        if let Ok(id) = selector.parse::<u64>() {
            if let Some(idx) = self.docs.iter().position(|d| d.uid == id) {
                return Ok(self.switch_to(idx));
            }
        }
        let selector_lc = selector.to_lowercase();
        let mut exact: Vec<usize> = self
            .docs
            .iter()
            .enumerate()
            .filter(|(_, d)| Self::doc_matches_exact(d, &selector_lc))
            .map(|(i, _)| i)
            .collect();
        if exact.is_empty() {
            exact = self
                .docs
                .iter()
                .enumerate()
                .filter(|(_, d)| Self::doc_matches_partial(d, &selector_lc))
                .map(|(i, _)| i)
                .collect();
        }
        match exact.as_slice() {
            [idx] => Ok(self.switch_to(*idx)),
            [] => Err(format!(
                "没有找到文档“{selector}”。当前打开的文档：{}",
                self.open_docs_summary()
            )),
            many => Err(format!(
                "“{selector}”匹配到多个打开的文档：{}。请使用完整文件名、路径或文档 id。",
                many.iter()
                    .map(|&i| format!("{}（#{}）", self.docs[i].title, self.docs[i].uid))
                    .collect::<Vec<_>>()
                    .join("、")
            )),
        }
    }

    fn auto_select_document_for_prompt(
        &mut self,
        prompt: &str,
    ) -> Result<Option<OpenDocumentInfo>, String> {
        if self.docs.is_empty() || self.docs.len() == 1 {
            return Ok(None);
        }
        let prompt_lc = prompt.to_lowercase();
        // 写入目标关键词：出现在文档名前方时，优先把它当作要写入的目标文档，
        // 以区分「把 A 的内容复制到 B」里的来源 A 与目标 B。
        const TARGET_HINTS: &[&str] = &[
            "写到",
            "写入",
            "写进",
            "插入到",
            "插入",
            "追加到",
            "追加",
            "放到",
            "放进",
            "保存到",
            "存到",
            "加到",
            "更新到",
            "更新",
            "修改",
            "编辑",
            "移到",
        ];
        let mut mentioned: Vec<(usize, bool)> = Vec::new();
        for (idx, doc) in self.docs.iter().enumerate() {
            let keys: Vec<String> = Self::doc_keys(doc)
                .into_iter()
                .filter(|k| k.chars().count() >= 2)
                .collect();
            let mut positions = Vec::new();
            for key in &keys {
                for (pos, _) in prompt_lc.match_indices(key) {
                    positions.push(pos);
                }
            }
            if positions.is_empty() {
                continue;
            }
            let mut has_target_hint = false;
            for pos in positions {
                let start = prompt_lc[..pos]
                    .char_indices()
                    .rev()
                    .take(12)
                    .last()
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                let prefix = &prompt_lc[start..pos];
                if TARGET_HINTS.iter().any(|h| prefix.contains(h)) {
                    has_target_hint = true;
                    break;
                }
            }
            mentioned.push((idx, has_target_hint));
        }
        if mentioned.is_empty() {
            return Ok(None);
        }
        let hinted: Vec<usize> = mentioned
            .iter()
            .filter(|(_, hint)| *hint)
            .map(|(i, _)| *i)
            .collect();
        let candidates: Vec<usize> = if !hinted.is_empty() {
            hinted
        } else {
            mentioned.iter().map(|(i, _)| *i).collect()
        };
        match candidates.as_slice() {
            [idx] => {
                let idx = *idx;
                let same = self.current == Some(idx);
                let info = self.switch_to(idx);
                if same { Ok(None) } else { Ok(Some(info)) }
            }
            many => Err(format!(
                "你的指令可能指向多个打开的文档：{}。请先在输入卡上方「写入目标」中选择目标，或在指令里写出更完整的文件名后再发送。",
                many.iter()
                    .map(|&i| format!("{}（#{}）", self.docs[i].title, self.docs[i].uid))
                    .collect::<Vec<_>>()
                    .join("、")
            )),
        }
    }

    fn editor_context(&mut self) -> EditorContext {
        self.with_current(EditorContext::default, |host| host.editor_context())
    }

    fn host_capabilities(&mut self) -> HostCapabilities {
        HostCapabilities::markd(true)
    }

    fn propose_change_set(&mut self, change: &ChangeSet) -> Result<ChangePreview, String> {
        let current_id = self.current_uid();
        self.with_current(
            || Err("当前没有打开的 Markdown 文档".to_string()),
            |host| {
                let mut preview = host.propose_change_set(change)?;
                preview.target_document = current_id;
                Ok(preview)
            },
        )
    }

    fn apply_change_set(&mut self, change: &ChangeSet) -> Result<ChangeResult, String> {
        let current_id = self.current_uid();
        self.with_current(
            || Err("当前没有打开的 Markdown 文档".to_string()),
            |host| {
                let mut result = host.apply_change_set(change)?;
                result.document_id = current_id;
                Ok(result)
            },
        )
    }

    fn plan_write_target(
        &mut self,
        target: WriteTarget,
        content: &str,
    ) -> Result<Option<(usize, usize, String)>, String> {
        self.with_current(
            || Err("当前没有打开的 Markdown 文档".to_string()),
            |host| host.plan_write_target(target, content),
        )
    }

    fn write_markdown(&mut self, target: WriteTarget, content: &str) -> Result<(), String> {
        self.with_current(
            || Err("当前没有打开的 Markdown 文档".to_string()),
            |host| host.write_markdown(target, content),
        )
    }

    fn document_snapshot(&mut self) -> DocumentSnapshot {
        self.with_current(DocumentSnapshot::default, |host| host.document_snapshot())
    }

    fn apply_source_edit(
        &mut self,
        start: usize,
        end: usize,
        replacement: &str,
    ) -> Result<(), String> {
        self.with_current(
            || Err("当前没有打开的 Markdown 文档".to_string()),
            |host| host.apply_source_edit(start, end, replacement),
        )
    }

    fn supports_stream_edit(&self) -> bool {
        self.current.is_some_and(|i| i < self.docs.len())
    }

    fn begin_stream_edit(&mut self) -> Result<(), String> {
        self.with_current(
            || Err("当前没有打开的 Markdown 文档".to_string()),
            |host| host.begin_stream_edit(),
        )
    }

    fn stream_replace(
        &mut self,
        start: usize,
        end: usize,
        replacement: &str,
    ) -> Result<(), String> {
        self.with_current(
            || Err("当前没有打开的 Markdown 文档".to_string()),
            |host| host.stream_replace(start, end, replacement),
        )
    }

    fn commit_stream_edit(&mut self) -> Result<(), String> {
        self.with_current(
            || Err("当前没有打开的 Markdown 文档".to_string()),
            |host| host.commit_stream_edit(),
        )
    }

    fn rollback_stream_edit(&mut self) -> Result<(), String> {
        self.with_current(
            || Err("当前没有打开的 Markdown 文档".to_string()),
            |host| host.rollback_stream_edit(),
        )
    }

    fn highlight_written_range(&mut self, start: usize, end: usize) {
        self.with_current(|| (), |host| host.highlight_written_range(start, end))
    }

    fn reveal_range(
        &mut self,
        document: Option<&str>,
        block: Option<usize>,
        start: Option<usize>,
        end: Option<usize>,
    ) -> Result<RevealResult, String> {
        if let Some(sel) = document.map(str::trim).filter(|s| !s.is_empty()) {
            self.select_document(sel)?;
        }
        let document_id = self.current_uid();
        self.with_current(
            || Err("当前没有打开的 Markdown 文档".to_string()),
            |host| {
                let mut res = host.reveal_block_range(block, start, end)?;
                res.document_id = document_id;
                Ok(res)
            },
        )
    }

    fn create_document(
        &mut self,
        title: Option<&str>,
        path: Option<&Path>,
        markdown: Option<&str>,
    ) -> Result<OpenDocumentInfo, String> {
        let content = markdown.unwrap_or("");
        let path = path.map(|p| {
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                self.fallback_dir.join(p)
            }
        });
        if let Some(p) = &path {
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("创建目录失败 {}：{e}", parent.display()))?;
            }
            std::fs::write(p, content)
                .map_err(|e| format!("写入新文档失败 {}：{e}", p.display()))?;
        }
        let uid = SYNTHETIC_DOC_UID_BASE.saturating_add(self.docs.len() as u64 + 1);
        let title = title
            .filter(|t| !t.trim().is_empty())
            .map(|t| t.to_string())
            .or_else(|| {
                path.as_ref()
                    .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
            })
            .unwrap_or_else(|| format!("未命名-{}", self.docs.len() + 1));
        let doc = crate::document::Document::new(content, path.clone());
        let outline = doc.outline();
        let stats = doc.stats();
        self.docs.push(MarkdAiDocument {
            uid,
            title,
            doc,
            editor: EditorState::default(),
            outline,
            stats,
            last_active: false,
        });
        let idx = self.docs.len() - 1;
        Ok(self.switch_to(idx))
    }

    fn open_document(&mut self, path: &Path) -> Result<OpenDocumentInfo, String> {
        let p = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.fallback_dir.join(path)
        };
        if let Some(idx) = self
            .docs
            .iter()
            .position(|d| d.doc.path.as_deref().is_some_and(|x| same_path(x, &p)))
        {
            return Ok(self.switch_to(idx));
        }
        let source = std::fs::read_to_string(&p)
            .map_err(|e| format!("打开文档失败 {}：{e}", p.display()))?;
        let uid = SYNTHETIC_DOC_UID_BASE.saturating_add(self.docs.len() as u64 + 1);
        let title = p
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "未命名".to_string());
        let doc = crate::document::Document::new(&source, Some(p));
        let outline = doc.outline();
        let stats = doc.stats();
        self.docs.push(MarkdAiDocument {
            uid,
            title,
            doc,
            editor: EditorState::default(),
            outline,
            stats,
            last_active: false,
        });
        let idx = self.docs.len() - 1;
        Ok(self.switch_to(idx))
    }

    fn save_document(
        &mut self,
        document: Option<&str>,
        path: Option<&Path>,
    ) -> Result<OpenDocumentInfo, String> {
        if let Some(sel) = document.map(str::trim).filter(|s| !s.is_empty()) {
            self.select_document(sel)?;
        }
        let Some(idx) = self.current else {
            return Err("当前没有打开的 Markdown 文档".to_string());
        };
        let target = path.map(|p| {
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                self.fallback_dir.join(p)
            }
        });
        self.with_slot(
            idx,
            || Err("当前没有打开的 Markdown 文档".to_string()),
            |host| {
                if let Some(p) = target {
                    if let Some(parent) = p.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| format!("创建目录失败 {}：{e}", parent.display()))?;
                    }
                    host.doc.path = Some(p);
                }
                let Some(p) = host.doc.path.clone() else {
                    return Err("当前文档尚未保存，请先提供保存路径（另存为）".to_string());
                };
                host.doc
                    .save()
                    .map_err(|e| format!("保存失败 {}：{e}", p.display()))?;
                host.outline_refresh();
                Ok(())
            },
        )?;
        Ok(self.info_of(idx))
    }

    fn insert_component(&mut self, request: &ComponentRequest) -> Result<ChangeResult, String> {
        let current_id = self.current_uid();
        self.with_current(
            || Err("当前没有打开的 Markdown 文档".to_string()),
            |host| {
                let mut result = host.insert_component_impl(request)?;
                result.document_id = current_id;
                Ok(result)
            },
        )
    }

    fn workspace_index_info(&mut self) -> WorkspaceIndexInfo {
        match self.workspace_index.as_ref() {
            None => WorkspaceIndexInfo {
                supported: true,
                enabled: false,
                status: "off".into(),
                ..WorkspaceIndexInfo::default()
            },
            Some(index) => match index.stats() {
                Ok(stats) => WorkspaceIndexInfo {
                    supported: true,
                    enabled: true,
                    status: if index.exists() {
                        "ready".into()
                    } else {
                        "stale".into()
                    },
                    indexed_documents: stats.indexed_documents,
                    last_indexed_at: stats.last_indexed_at,
                    size_bytes: stats.size_bytes,
                },
                Err(_) => WorkspaceIndexInfo {
                    supported: true,
                    enabled: true,
                    status: "error".into(),
                    ..WorkspaceIndexInfo::default()
                },
            },
        }
    }

    fn workspace_info(&mut self) -> WorkspaceInfo {
        let root = if self.workspace_root.as_os_str().is_empty() {
            self.default_cwd()
        } else {
            self.workspace_root.clone()
        };
        build_workspace_info(&root, self.open_documents(), self.workspace_index.as_ref())
    }

    fn workspace_search(
        &mut self,
        query: &str,
        limit: usize,
        path_glob: Option<&str>,
        tag: Option<&str>,
    ) -> Result<WorkspaceSearchResult, String> {
        let Some(index) = self.workspace_index.as_ref() else {
            return Err("WORKSPACE_INDEX_DISABLED: 本地工作区索引尚未启用。请让用户在「设置 → 智能体 → 工作区索引」或命令面板「AI：在工作区中查找相关笔记」中确认启用后重试；不要扫描整个磁盘。".to_string());
        };
        build_workspace_search_result(index, query, limit, path_glob, tag)
    }

    fn propose_workspace_change_set(
        &mut self,
        change: &WorkspaceChangeSet,
    ) -> Result<WorkspacePreview, String> {
        self.propose_workspace_change_set_impl(change)
    }

    fn apply_workspace_change_set(
        &mut self,
        change: &WorkspaceChangeSet,
    ) -> Result<WorkspaceChangeResult, String> {
        self.apply_workspace_change_set_impl(change)
    }

    fn undo_last_change(&mut self) -> Result<ChangeResult, String> {
        let current_id = self.current_uid();
        self.with_current(
            || Err("当前没有打开的 Markdown 文档".to_string()),
            |host| {
                let mut result = host.undo_last_change_impl()?;
                result.document_id = current_id;
                Ok(result)
            },
        )
    }
}

impl crate::app::MarkdApp {
    /// P1：文档标签页里的内联提案浮层。
    ///
    /// 当 MarkdAI 会话里有绑定到当前文档、仍待确认的提案时，在编辑区
    /// 右下角显示一块紧凑的 `- / +` 差异卡；用户无需切回 MarkdAI 标签页
    /// 即可应用 / 拒绝 / 定位。提案基础 revision 落后时立即置为过期。
    pub(super) fn inline_proposal_overlay(
        &mut self,
        ctx: &egui::Context,
        editor_bounds: egui::Rect,
        hidden: bool,
    ) {
        if hidden
            || !editor_bounds.is_positive()
            || self.config.source_mode
            || self.config.reading_view
        {
            return;
        }
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        if tab.kind != crate::app::TabKind::Document {
            return;
        }
        let uid = tab.uid;
        let Some(proposal) = self.markd_ai_acp.latest_pending_proposal_for_document(uid) else {
            return;
        };
        if let Some(base) = proposal.change.base_revision
            && base != self.doc.rev
        {
            self.markd_ai_acp.mark_proposal_stale(
                &proposal.id,
                format!(
                    "文档已被修改（提案基于 r{base}，当前 r{}），此提案已过期，请让 Agent 重新生成",
                    self.doc.rev
                ),
            );
            return;
        }

        let theme = self.theme.clone();
        let ws_pending = self.markd_ai_acp.pending_workspace_proposal_count();
        let mut action: Option<&'static str> = None;
        let width = editor_bounds.width().clamp(260.0, 460.0);
        let area = egui::Area::new(egui::Id::unique("markd_inline_proposal_overlay"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .fixed_pos(egui::pos2(
                editor_bounds.right() - 16.0,
                editor_bounds.bottom() - 12.0,
            ))
            .interactable(true);
        area.show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme.panel)
                .stroke(egui::Stroke::new(1.0, theme.accent.gamma_multiply(0.55)))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.horizontal(|ui| {
                        if ws_pending > 0 {
                            ui.label(
                                egui::RichText::new(format!(
                                    "✦ AI 建议修改当前文档 · 另有 {ws_pending} 篇待审阅"
                                ))
                                .size(11.5)
                                .strong()
                                .color(theme.accent),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new("✦ AI 建议修改")
                                    .size(11.5)
                                    .strong()
                                    .color(theme.accent),
                            );
                            ui.label(
                                egui::RichText::new(format!("· {}", proposal.title))
                                    .size(11.5)
                                    .color(theme.text),
                            );
                        }
                    });
                    if !proposal.preview.summary.trim().is_empty() {
                        ui.label(
                            egui::RichText::new(format!(
                                "{}（-{} / +{} 字）",
                                proposal.preview.summary,
                                proposal.preview.deleted_chars,
                                proposal.preview.added_chars
                            ))
                            .size(11.0)
                            .color(theme.dim),
                        );
                    }
                    ui.add_space(4.0);
                    egui::Frame::new()
                        .fill(theme.bg)
                        .stroke(egui::Stroke::new(1.0, theme.border))
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            for line in proposal.diff.iter().take(8) {
                                let (prefix, color) = match line.kind {
                                    markd_ui_acp::ProposalDiffKind::Removed => {
                                        ("- ", egui::Color32::from_rgb(196, 68, 68))
                                    }
                                    markd_ui_acp::ProposalDiffKind::Added => {
                                        ("+ ", egui::Color32::from_rgb(40, 140, 90))
                                    }
                                    markd_ui_acp::ProposalDiffKind::Context => ("  ", theme.dim),
                                };
                                let text = format!("{prefix}{}", line.text);
                                let text: String = text.chars().take(120).collect();
                                ui.label(
                                    egui::RichText::new(text)
                                        .size(11.0)
                                        .monospace()
                                        .color(color),
                                );
                            }
                            if proposal.diff.len() > 8 {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "… 另有 {} 行差异",
                                        proposal.diff.len() - 8
                                    ))
                                    .size(10.5)
                                    .color(theme.dim),
                                );
                            }
                            if proposal.diff.is_empty() {
                                ui.label(
                                    egui::RichText::new("（无文本差异，将按变更集写入）")
                                        .size(11.0)
                                        .color(theme.dim),
                                );
                            }
                        });
                    if let Some(err) = &proposal.error {
                        ui.label(
                            egui::RichText::new(err)
                                .size(11.0)
                                .color(egui::Color32::from_rgb(210, 70, 70)),
                        );
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("应用").size(12.0).color(theme.accent),
                                )
                                .fill(theme.accent.gamma_multiply(0.14)),
                            )
                            .clicked()
                        {
                            action = Some("accept");
                        }
                        if ui.button("定位").clicked() {
                            action = Some("locate");
                        }
                        if ui.button("拒绝").clicked() {
                            action = Some("reject");
                        }
                        if ws_pending > 0 && ui.button("审阅全部").clicked() {
                            action = Some("review_workspace");
                        }
                    });
                });
        });

        // 浮层高度固定在底部上方，避免直接夹在底部边界外。
        let fallback_dir = self
            .doc
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let inline_workspace_root = self.workspace_root();
        let inline_workspace_index = self.current_workspace_index(&inline_workspace_root);
        match action {
            Some("accept") => {
                let result = {
                    let mut host = MarkdHost {
                        doc: &mut self.doc,
                        editor: &mut self.editor,
                        outline: &mut self.outline,
                        stats: &mut self.stats_cache,
                        workspace_root: inline_workspace_root.clone(),
                        workspace_index: inline_workspace_index.clone(),
                        fallback_dir,
                        wrote_current: false,
                        backup: Some(&mut self.backup),
                    };
                    let res = self.markd_ai_acp.accept_proposal(&proposal.id, &mut host);
                    (res, host.wrote_current)
                };
                match result {
                    (Ok(()), wrote) => {
                        if wrote {
                            self.on_changed();
                        }
                        self.status = "已应用 AI 提案，可用撤销回退".to_string();
                    }
                    (Err(err), _) => self.status = format!("应用提案失败：{err}"),
                }
            }
            Some("reject") => match self.markd_ai_acp.reject_proposal(&proposal.id) {
                Ok(()) => self.status = "已拒绝 AI 提案".to_string(),
                Err(err) => self.status = format!("拒绝提案失败：{err}"),
            },
            Some("locate") => {
                let mut host = MarkdHost {
                    doc: &mut self.doc,
                    editor: &mut self.editor,
                    outline: &mut self.outline,
                    stats: &mut self.stats_cache,
                    workspace_root: inline_workspace_root,
                    workspace_index: inline_workspace_index,
                    fallback_dir,
                    wrote_current: false,
                    backup: None,
                };
                if let Err(err) = self.markd_ai_acp.locate_proposal(&proposal.id, &mut host) {
                    self.status = format!("定位失败：{err}");
                }
            }
            Some("review_workspace") => {
                self.markd_ai_acp.open_workspace_review(None);
                self.open_markd_ai_tab();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;
    use crate::editor::EditorState;

    fn host_for<'a>(
        doc: &'a mut Document,
        editor: &'a mut EditorState,
        outline: &'a mut Vec<OutlineItem>,
        stats: &'a mut Stats,
    ) -> MarkdHost<'a> {
        MarkdHost {
            doc,
            editor,
            outline,
            stats,
            fallback_dir: std::env::temp_dir(),
            workspace_root: std::env::temp_dir(),
            workspace_index: None,
            wrote_current: false,
            backup: None,
        }
    }

    #[test]
    fn unsaved_document_refuses_editor_write() {
        let mut doc = Document::new("草稿", None);
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
        let err = host
            .write_markdown(WriteTarget::Append, "# 新文章")
            .unwrap_err();
        assert!(err.contains("尚未保存"), "错误提示应要求先保存：{err}");
        assert_eq!(doc.source(), "草稿");
    }

    #[test]
    fn append_writes_to_current_document_and_can_be_undone() {
        let mut doc = Document::new(
            "旧标题\n\n旧正文",
            Some(PathBuf::from("/tmp/markd-acp-test.md")),
        );
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        let wrote = {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            host.write_markdown(WriteTarget::Append, "# 新文章\n\n第一段")
                .unwrap();
            host.wrote_current
        };
        let after = doc.source();
        assert!(after.starts_with("旧标题\n\n旧正文"));
        assert!(after.contains("# 新文章"));
        assert!(after.contains("第一段"));
        assert!(wrote);
        assert!(doc.dirty);
        assert!(doc.undo(), "追加写入应能撤销");
        assert_eq!(doc.source(), "旧标题\n\n旧正文");
    }

    #[test]
    fn cursor_insert_adds_block_after_active_and_selection_replaces_text() {
        let mut doc = Document::new(
            "第一段\n\n第二段",
            Some(PathBuf::from("/tmp/markd-acp-test.md")),
        );
        let mut editor = EditorState::default();
        editor.active = 0;
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            host.write_markdown(WriteTarget::Cursor, "# 插入的新块")
                .unwrap();
        }
        assert!(
            doc.blocks
                .iter()
                .any(|b| b.source().contains("# 插入的新块"))
        );
        assert_eq!(editor.active, 1);

        let mut doc2 = Document::new("你好世界", Some(PathBuf::from("/tmp/markd-acp-test.md")));
        let mut editor2 = EditorState::default();
        editor2.active = 0;
        editor2.sel = Some((2, 4));
        let mut outline2 = Vec::new();
        let mut stats2 = Stats::default();
        {
            let mut host = host_for(&mut doc2, &mut editor2, &mut outline2, &mut stats2);
            assert!(host.editor_context().has_selection);
            host.write_markdown(WriteTarget::Selection, "Markdown")
                .unwrap();
        }
        assert_eq!(doc2.source(), "你好Markdown");
    }

    #[test]
    fn planned_editor_writes_match_direct_write_markdown() {
        for (target, initial, content) in [
            (
                WriteTarget::Append,
                "# 旧标题\n\n旧正文",
                "# 新章\n\n第一段",
            ),
            (WriteTarget::Append, "# 旧标题\n\n", "# 新章"),
            (WriteTarget::Cursor, "第一段\n\n第二段", "# 插入块\n\n正文"),
            (WriteTarget::ReplaceAll, "# 旧\n\n正文", "# 全新\n\n段落"),
        ] {
            let mut doc_a = Document::new(initial, Some(PathBuf::from("/tmp/markd-acp-plan.md")));
            let mut editor_a = EditorState::default();
            editor_a.active = 0;
            let mut outline_a = Vec::new();
            let mut stats_a = Stats::default();
            let planned = {
                let mut host = host_for(&mut doc_a, &mut editor_a, &mut outline_a, &mut stats_a);
                host.plan_write_target(target, content)
                    .unwrap()
                    .expect("应给出源码区间")
            };
            let mut next = doc_a.source();
            next.replace_range(planned.0..planned.1, &planned.2);
            doc_a.set_source(&next);

            let mut doc_b = Document::new(initial, Some(PathBuf::from("/tmp/markd-acp-plan.md")));
            let mut editor_b = EditorState::default();
            editor_b.active = 0;
            let mut outline_b = Vec::new();
            let mut stats_b = Stats::default();
            {
                let mut host = host_for(&mut doc_b, &mut editor_b, &mut outline_b, &mut stats_b);
                host.write_markdown(target, content).unwrap();
            }
            assert_eq!(
                doc_a.source(),
                doc_b.source(),
                "计划区间与直接写入应一致: {target:?}"
            );
        }
    }

    #[test]
    fn replace_all_sets_document_source_and_is_undoable() {
        let mut doc = Document::new("旧内容", Some(PathBuf::from("/tmp/markd-acp-test.md")));
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
        host.write_markdown(WriteTarget::ReplaceAll, "全新内容\n\n第二段")
            .unwrap();
        assert_eq!(doc.source(), "全新内容\n\n第二段");
        assert!(doc.undo());
        assert_eq!(doc.source(), "旧内容");
    }

    #[test]
    fn snapshot_reports_outline_cursor_selection_and_source_edit_is_undoable() {
        let mut doc = Document::new(
            "# 第一章\n\n第一段\n\n## 小节\n\n第二段",
            Some(PathBuf::from("/tmp/markd-acp-snapshot.md")),
        );
        let mut editor = EditorState::default();
        editor.active = 2;
        editor.cursor_line = 3;
        editor.cursor_col = 2;
        editor.sel = Some((0, 2));
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        let original = doc.source();
        let target_start = original.find("第一段").unwrap();
        let target_end = target_start + "第一段".len();
        let block_count = doc.blocks.len();
        {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            let snap = host.document_snapshot();
            assert_eq!(snap.outline.len(), 2, "{:?}", snap.outline);
            assert_eq!(snap.outline[0].title, "第一章");
            assert_eq!(snap.outline[0].level, 1);
            assert_eq!(snap.outline[0].line, 1);
            assert_eq!(snap.outline[1].title, "小节");
            assert_eq!(snap.outline[1].level, 2);
            assert_eq!(snap.outline[1].line, 5);
            assert_eq!(snap.active_block, 2);
            assert_eq!(snap.cursor_line, 3);
            assert_eq!(snap.cursor_col, 2);
            let sel = snap.selection.as_ref().expect("应有选区");
            assert_eq!(sel.text, "第一");
            assert_eq!(sel.start, 0);
            assert_eq!(sel.end, 2);
            assert_eq!(snap.total_chars, original.chars().count());
            assert_eq!(snap.block_count, block_count);

            host.apply_source_edit(target_start, target_end, "改后的段落")
                .unwrap();
        }
        assert!(doc.source().contains("改后的段落"), "{}", doc.source());
        assert!(!doc.source().contains("第一段"));
        assert!(doc.undo(), "局部编辑应可撤销");
        assert_eq!(doc.source(), original);
    }
    #[test]
    fn streaming_host_commits_as_single_undo_and_sets_highlight() {
        let mut doc = Document::new(
            "# 第一章\n\n旧句子。\n\n# 第二章\n\n其他",
            Some(PathBuf::from("/tmp/markd-acp-stream.md")),
        );
        doc.record();
        let depth = doc.undo_depth();
        let original = doc.source();
        let start = original.find("旧句子。").unwrap();
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            host.begin_stream_edit().unwrap();
            host.stream_replace(start, start + "旧句子。".len(), "")
                .unwrap();
            let mut pos = start;
            for ch in "新句子。".chars() {
                let text = ch.to_string();
                host.stream_replace(pos, pos, &text).unwrap();
                pos += text.len();
            }
            host.commit_stream_edit().unwrap();
            host.highlight_written_range(start, start + "新句子。".len());
        }
        let expected = original.replace("旧句子。", "新句子。");
        assert_eq!(doc.source(), expected, "流式写入应只改目标句子");
        assert_eq!(doc.undo_depth(), depth + 1, "整段流式写入只记一步撤销");
        let hl = editor
            .ai_write_highlight
            .as_ref()
            .expect("写入后应有主题色高亮");
        assert!(!hl.blocks.is_empty(), "高亮应覆盖写入所在块");
        assert!(doc.undo());
        assert_eq!(doc.source(), original, "一次撤销回到写入前");
        assert!(doc.redo());
        assert_eq!(doc.source(), expected);
    }

    #[test]
    fn streaming_host_rollback_restores_source_without_undo_entry() {
        let mut doc = Document::new(
            "# 第一章\n\n旧句子。\n\n其他",
            Some(PathBuf::from("/tmp/markd-acp-stream-cancel.md")),
        );
        doc.record();
        let depth = doc.undo_depth();
        let original = doc.source();
        let start = original.find("旧句子。").unwrap();
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            host.begin_stream_edit().unwrap();
            host.stream_replace(start, start + "旧句子。".len(), "")
                .unwrap();
            host.stream_replace(start, start, "新").unwrap();
            host.rollback_stream_edit().unwrap();
        }
        assert_eq!(doc.source(), original, "取消流式写入应恢复原文");
        assert_eq!(doc.undo_depth(), depth, "取消不应留下撤销记录");
        assert!(!doc.undo(), "不应多出可撤销的一步");
        assert!(
            editor.ai_write_highlight.is_none(),
            "回滚后不应保留完成高亮"
        );
    }

    fn make_change(base: u64, ops: Vec<ChangeOp>) -> ChangeSet {
        ChangeSet {
            base_revision: Some(base),
            ops,
            intent: Some("P0 测试变更".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn snapshot_exposes_revision_block_ranges_and_hashes() {
        let original = "# 第一章\n\n第一段\n\n## 小节\n\n第二段";
        let mut doc = Document::new(original, Some(PathBuf::from("/tmp/markd-p0-snapshot.md")));
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            let snap = host.document_snapshot();
            assert_eq!(snap.revision, doc.rev);
            assert!(snap.has_document);
            assert!(!snap.source_hash.is_empty());
            assert_eq!(snap.block_count, doc.blocks.len());
            assert_eq!(snap.blocks.len(), doc.blocks.len());
            assert_eq!(snap.source_hash, fnv_hex(&doc.source()));
            let source_chars: Vec<char> = original.chars().collect();
            let mut seen_ids = std::collections::HashSet::new();
            for (i, b) in snap.blocks.iter().enumerate() {
                assert_eq!(b.block, i);
                assert!(seen_ids.insert(b.id.clone()), "块 id 应唯一");
                assert!(!b.source_hash.is_empty());
                assert_eq!(b.char_end - b.char_start, b.source.chars().count());
                let sliced: String = source_chars[b.char_start..b.char_end].iter().collect();
                assert_eq!(sliced, b.source, "块 #{i} 字符区间应精确对应源码");
                assert_eq!(b.source_hash, fnv_hex(&b.source));
            }
            assert_eq!(snap.blocks[0].kind, "heading");
            assert!(
                snap.blocks
                    .iter()
                    .any(|b| b.kind == "heading" && b.preview.contains("小节"))
            );
        }
    }

    #[test]
    fn changeset_replaces_only_target_chapter_and_undoes_in_one_step() {
        let original = "# 第一章\n\n第一章正文\n\n# 第二章\n\n## 代码实现\n\n```rust\nfn old() {}\n```\n\n# 第三章\n\n第三章正文";
        let mut doc = Document::new(original, Some(PathBuf::from("/tmp/markd-p0-change.md")));
        doc.record();
        let depth = doc.undo_depth();
        let code_idx = doc
            .blocks
            .iter()
            .position(|b| b.source().contains("```rust"))
            .expect("应找到 rust 代码块");
        let base = doc.rev;
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        let new_code = "```python\nprint('new')\n```";
        let expected = original.replace("```rust\nfn old() {}\n```", new_code);
        let result = {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            let change = make_change(
                base,
                vec![ChangeOp::ReplaceBlocks {
                    start: code_idx,
                    end: code_idx,
                    content: new_code.to_string(),
                }],
            );
            host.apply_change_set(&change).expect("变更集应应用成功")
        };
        assert!(result.ok);
        assert!(result.revision > base);
        assert_eq!(result.previous_revision, base);
        assert_eq!(result.op_count, 1);
        assert_eq!(doc.rev, result.revision);
        assert_eq!(doc.source(), expected, "只应替换目标代码块");
        assert!(doc.source().contains("第一章正文"));
        assert!(doc.source().contains("第三章正文"));
        assert_eq!(doc.undo_depth(), depth + 1, "一次变更集只占一步撤销");
        assert!(doc.undo(), "应能一步撤销");
        assert_eq!(doc.source(), original, "撤销后与写入前完全一致");
        assert!(doc.redo());
        assert_eq!(doc.source(), expected);
    }

    #[test]
    fn changeset_propose_is_side_effect_free_and_stale_apply_is_409() {
        let mut doc = Document::new(
            "第一段\n\n第二段",
            Some(PathBuf::from("/tmp/markd-p0-propose.md")),
        );
        doc.record();
        let original = doc.source();
        let base = doc.rev;
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        let change = make_change(
            base,
            vec![ChangeOp::ReplaceBlocks {
                start: 0,
                end: 0,
                content: "新第一段".to_string(),
            }],
        );
        let mut proposed_change = change.clone();
        proposed_change.mode = ChangeMode::Propose;
        let preview = {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            host.propose_change_set(&proposed_change)
                .expect("提案应成功")
        };
        assert!(
            preview.proposal_id.starts_with("prop-"),
            "{}",
            preview.proposal_id
        );
        assert_eq!(preview.mode, "propose");
        assert_eq!(preview.base_revision, base);
        assert_eq!(preview.current_revision, base);
        assert_eq!(preview.changes.len(), 1);
        assert!(!preview.risky);
        assert_eq!(doc.source(), original, "propose 不应修改文档");
        assert_eq!(doc.rev, base, "propose 不应修改 revision");

        // 用户先修改文档：旧提案基于的 revision 过期，应用必须报冲突且不覆盖。
        let edited_idx = doc
            .blocks
            .iter()
            .position(|b| b.source().contains("第二段"))
            .unwrap();
        doc.edit_block(edited_idx, "用户改过的第二段");
        let user_source = doc.source();
        let user_rev = doc.rev;
        {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            let err = host.apply_change_set(&change).unwrap_err();
            assert!(err.contains("409 Conflict"), "{err}");
            assert!(err.contains(&format!("{base}")), "{err}");
            assert!(err.contains(&format!("{user_rev}")), "{err}");
            assert!(err.contains("当前块摘要"), "{err}");
        }
        assert_eq!(doc.source(), user_source, "冲突时不得覆盖用户修改");
        assert_eq!(doc.rev, user_rev);
    }

    #[test]
    fn changeset_validates_ranges_unicode_overlap_and_ops() {
        let mut doc = Document::new(
            "你好世界\n\n第二段",
            Some(PathBuf::from("/tmp/markd-p0-ops.md")),
        );
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);

        // 块内字符下标（非字节）替换中文。
        let base = host.doc.rev;
        let change = make_change(
            base,
            vec![ChangeOp::ReplaceRange {
                block: 0,
                start: 1,
                end: 3,
                text: "AI".to_string(),
            }],
        );
        host.apply_change_set(&change).unwrap();
        assert_eq!(host.doc.source(), "你AI界\n\n第二段");

        // 非法区间、非法 YAML、暂未支持的 insert_asset 都返回可读错误且不改文档。
        let snapshot = host.doc.source();
        let base = host.doc.rev;
        for (op, needle) in [
            (
                ChangeOp::ReplaceRange {
                    block: 0,
                    start: 0,
                    end: 999,
                    text: "x".to_string(),
                },
                "非法",
            ),
            (
                ChangeOp::ReplaceRange {
                    block: 99,
                    start: 0,
                    end: 0,
                    text: "x".to_string(),
                },
                "不存在",
            ),
            (
                ChangeOp::SetFrontmatter {
                    content: "just text".to_string(),
                },
                "顶层必须是键值映射",
            ),
            (
                ChangeOp::SetFrontmatter {
                    content: "title: ok\n---\nbad: x".to_string(),
                },
                "不能是 --- 分隔线",
            ),
            (
                ChangeOp::InsertAsset {
                    block: None,
                    path: "img/a.png".to_string(),
                    alt: Some("图".to_string()),
                },
                "P0 暂未接入",
            ),
        ] {
            let err = host
                .apply_change_set(&make_change(base, vec![op]))
                .unwrap_err();
            assert!(err.contains(needle), "错误信息应包含 {needle}：{err}");
            assert_eq!(host.doc.source(), snapshot, "失败操作不应修改文档");
        }
        let err = host
            .apply_change_set(&make_change(
                base,
                vec![
                    ChangeOp::ReplaceRange {
                        block: 0,
                        start: 0,
                        end: 1,
                        text: "a".to_string(),
                    },
                    ChangeOp::ReplaceRange {
                        block: 0,
                        start: 0,
                        end: 1,
                        text: "b".to_string(),
                    },
                ],
            ))
            .unwrap_err();
        assert!(err.contains("重叠"), "{err}");
        assert_eq!(host.doc.source(), snapshot);
    }

    #[test]
    fn changeset_insert_delete_and_frontmatter_ops_work() {
        let mut doc = Document::new(
            "第一段\n\n第二段",
            Some(PathBuf::from("/tmp/markd-p0-more.md")),
        );
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);

        let base = host.doc.rev;
        host.apply_change_set(&make_change(
            base,
            vec![ChangeOp::InsertBlockAfter {
                block: 0,
                content: "新增段".to_string(),
            }],
        ))
        .unwrap();
        assert_eq!(host.doc.source(), "第一段\n\n新增段\n\n第二段");
        let inserted_idx = host
            .doc
            .blocks
            .iter()
            .position(|b| b.source() == "新增段")
            .expect("应找到刚插入的块");
        let base = host.doc.rev;
        host.apply_change_set(&make_change(
            base,
            vec![ChangeOp::DeleteBlocks {
                start: inserted_idx,
                end: inserted_idx,
            }],
        ))
        .unwrap();
        assert_eq!(host.doc.source(), "第一段\n\n第二段");

        let base = host.doc.rev;
        host.apply_change_set(&make_change(
            base,
            vec![ChangeOp::InsertBlockBefore {
                block: 0,
                content: "前言".to_string(),
            }],
        ))
        .unwrap();
        assert_eq!(host.doc.source(), "前言\n\n第一段\n\n第二段");

        let base = host.doc.rev;
        host.apply_change_set(&make_change(
            base,
            vec![ChangeOp::SetFrontmatter {
                content: "title: 测试\ntags:\n  - p0".to_string(),
            }],
        ))
        .unwrap();
        assert!(
            host.doc
                .source()
                .starts_with("---\ntitle: 测试\ntags:\n  - p0\n---"),
            "{}",
            host.doc.source()
        );
        assert!(matches!(
            host.doc.blocks.first(),
            Some(Block::FrontMatter { .. })
        ));
    }

    #[test]
    fn changeset_records_backup_snapshot_before_write() {
        let dir = std::env::temp_dir().join(format!(
            "markd-p0-backup-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("note.md");
        let original = "# 原标题\n\n旧正文";
        let mut doc = Document::new(original, Some(path.clone()));
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        let mut backup = BackupUi::disabled_for_tests();
        backup
            .enable_with_root(&dir.join("backup-store"))
            .expect("临时版本库应可创建");
        let base = doc.rev;
        {
            let mut host = MarkdHost {
                doc: &mut doc,
                editor: &mut editor,
                outline: &mut outline,
                stats: &mut stats,
                fallback_dir: dir.clone(),
                workspace_root: dir.clone(),
                workspace_index: None,
                wrote_current: false,
                backup: Some(&mut backup),
            };
            host.apply_change_set(&make_change(
                base,
                vec![ChangeOp::ReplaceBlocks {
                    start: 0,
                    end: 0,
                    content: "# 新标题".to_string(),
                }],
            ))
            .unwrap();
        }
        assert!(doc.source().starts_with("# 新标题"));
        backup.open_for_doc(&doc);
        let versions = backup.version_numbers_for_test();
        assert!(!versions.is_empty(), "写入前应记录备份版本");
        let found_original = versions
            .iter()
            .any(|v| backup.select_for_test(*v).as_deref() == Some(original));
        assert!(
            found_original,
            "备份里应能读回写入前原文，版本：{versions:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn multi_document_changeset_targets_selected_document_and_reports_revision() {
        let dir = std::env::temp_dir().join(format!("markd-p0-multidoc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path_a = dir.join("alpha.md");
        let path_b = dir.join("beta.md");
        let mk = |uid: u64, title: &str, path: &PathBuf, src: &str| MarkdAiDocument {
            uid,
            title: title.to_string(),
            doc: Document::new(src, Some(path.clone())),
            editor: EditorState::default(),
            outline: Vec::new(),
            stats: Stats::default(),
            last_active: false,
        };
        let mut docs = vec![
            mk(1, "Alpha 笔记", &path_a, "# Alpha\n\nA 正文"),
            mk(2, "Beta 笔记", &path_b, "# Beta\n\nB 正文"),
        ];
        let mut override_uid = None;
        {
            let mut host = MarkdAiHost {
                docs: &mut docs,
                current: Some(0),
                selected_override: &mut override_uid,
                fallback_dir: dir.clone(),
                workspace_root: dir.clone(),
                workspace_index: None,
                wrote_current: false,
                wrote_title: None,
                backup: None,
            };
            let caps = host.host_capabilities();
            assert_eq!(caps.protocol_version, 2);
            assert!(caps.features.multi_document);
            assert!(caps.features.changesets);
            let alpha_rev = host.docs[0].doc.rev;
            let alpha_src = host.docs[0].doc.source();
            let info = host.select_document("beta.md").unwrap();
            assert_eq!(info.id, 2);
            let beta_rev = info.revision;
            let change = make_change(
                beta_rev,
                vec![ChangeOp::ReplaceBlocks {
                    start: 0,
                    end: 0,
                    content: "# Beta 新".to_string(),
                }],
            );
            let preview = host.propose_change_set(&change).unwrap();
            assert_eq!(preview.target_document, Some(2));
            let result = host.apply_change_set(&change).unwrap();
            assert_eq!(result.document_id, Some(2));
            assert!(result.revision > beta_rev);
            let opened = host.open_documents();
            assert_eq!(opened[0].revision, alpha_rev);
            assert_eq!(opened[1].revision, result.revision);
            // 拿 Alpha 的旧 revision 去改 Beta 必须报冲突。
            let err = host
                .apply_change_set(&make_change(
                    alpha_rev,
                    vec![ChangeOp::ReplaceBlocks {
                        start: 0,
                        end: 0,
                        content: "误写".to_string(),
                    }],
                ))
                .unwrap_err();
            assert!(err.contains("409 Conflict"), "{err}");
            assert_eq!(host.docs[0].doc.source(), alpha_src);
        }
        assert!(docs[0].doc.source().contains("A 正文"));
        assert!(docs[1].doc.source().starts_with("# Beta 新"));
        assert_eq!(override_uid, Some(2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn agent_context_reports_current_chapter_selection_and_revision() {
        let mut doc = Document::new(
            "# 第一章\n\n第一章正文\n\n# 第二章\n\n第二章代码实现",
            Some(PathBuf::from("/tmp/markd-p0-context.md")),
        );
        doc.record();
        let second_idx = doc
            .blocks
            .iter()
            .position(|b| b.source().contains("第二章代码实现"))
            .unwrap();
        let mut editor = EditorState::default();
        editor.active = second_idx;
        editor.sel = Some((0, 3));
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            let env = host.agent_context();
            let target = env.target_document.as_ref().expect("应构造当前文档信封");
            assert_eq!(target.revision, doc.rev);
            assert_eq!(target.block_count, doc.blocks.len());
            assert_eq!(target.focus.heading.as_deref(), Some("H1 第二章"));
            let sel = target.focus.selection.as_ref().expect("应带选区");
            assert_eq!(sel.block, second_idx);
            assert_eq!(sel.text, "第二章");
            assert_eq!(env.context_options, vec!["current_document", "selection"]);
            assert!(target.excerpt.contains("第二章代码实现"));
            assert!(target.outline.iter().any(|h| h.contains("第二章")));
        }
    }
    #[test]
    fn p1_host_insert_component_reveal_and_undo_last_change() {
        let original = "# 标题\n\n正文";
        let mut doc = Document::new(original, Some(PathBuf::from("/tmp/markd-p1-host.md")));
        doc.record();
        let depth_before = doc.undo_depth();
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            let req = ComponentRequest {
                kind: "mermaid".into(),
                after_block: Some(1),
                data: serde_json::json!({ "source": "graph TD; A-->B" }),
                replace_start: None,
                replace_end: None,
            };
            let res = host.insert_component(&req).unwrap();
            assert!(res.ok);
            let snap = host.document_snapshot();
            assert!(
                snap.blocks
                    .iter()
                    .any(|b| b.source.contains("```mermaid") && b.source.contains("A-->B")),
                "应插入 mermaid 代码块"
            );
            let reveal = host.reveal_range(None, Some(2), Some(0), Some(3)).unwrap();
            assert!(reveal.ok, "定位应成功：{}", reveal.message);
            let undo = host.undo_last_change().unwrap();
            assert!(undo.ok);
        }
        assert_eq!(doc.source(), original, "撤销最近一次变更应恢复原文");
        assert_eq!(doc.undo_depth(), depth_before);

        // 不支持未知组件 / 无法撤销时给出明确错误
        {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            let bad = ComponentRequest {
                kind: "unknown".into(),
                after_block: None,
                data: serde_json::Value::Null,
                replace_start: None,
                replace_end: None,
            };
            assert!(host.insert_component(&bad).is_err());
        }
    }

    #[test]
    fn p1_multi_doc_host_create_open_save_document_and_reveal() {
        let dir = std::env::temp_dir().join(format!("markd-p1-multidoc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut docs: Vec<MarkdAiDocument> = Vec::new();
        let mut current: Option<usize> = None;
        let mut selected_override: Option<u64> = None;
        {
            let mut host = MarkdAiHost {
                docs: &mut docs,
                current,
                selected_override: &mut selected_override,
                fallback_dir: dir.clone(),
                workspace_root: dir.clone(),
                workspace_index: None,
                wrote_current: false,
                wrote_title: None,
                backup: None,
            };
            let created = host
                .create_document(Some("新文章"), None, Some("# 新文章\n\n第一段"))
                .unwrap();
            assert!(created.id >= SYNTHETIC_DOC_UID_BASE);
            assert!(created.title.contains("新文章"));

            let file = dir.join("额外.md");
            std::fs::write(&file, "# 额外\n\n内容").unwrap();
            let opened = host.open_document(&file).unwrap();
            assert!(opened.title.contains("额外"));

            // 切回新文章并保存到磁盘
            let saved_path = dir.join("新文章.md");
            let created_id = created.id.to_string();
            let saved = host
                .save_document(Some(&created_id), Some(&saved_path))
                .unwrap();
            assert!(saved.path.is_some());
            assert!(saved_path.exists());
            assert!(
                std::fs::read_to_string(&saved_path)
                    .unwrap()
                    .contains("第一段")
            );

            let reveal = host.reveal_range(None, Some(0), None, None).unwrap();
            assert!(reveal.ok);
            let info = host.workspace_info();
            assert_eq!(info.root.as_deref(), Some(dir.to_string_lossy().as_ref()));
            assert_eq!(info.open_documents.len(), 2);
            host.select_document(&created_id).unwrap();
            current = host.current;
        }
        assert_eq!(docs.len(), 2);
        assert_eq!(current, Some(0), "保存后当前文档应仍为新建文章");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn p2a_workspace_info_and_search_use_local_index() {
        let dir = std::env::temp_dir().join(format!("markd-p2a-index-host-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let note = dir.join("算法笔记.md");
        std::fs::write(
            &note,
            "# 冒泡排序\n\n冒泡排序通过相邻元素比较交换完成排序。\n",
        )
        .unwrap();
        let db = dir.join("index.sqlite");
        let index = WorkspaceIndex::with_path(&dir, &db, Vec::new());
        let stats = index.rebuild().unwrap();
        assert_eq!(stats.indexed_documents, 1);
        assert!(db.exists(), "索引应保存在单独指定的数据库文件");

        let mut doc = Document::new("草稿", None);
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats_cache = Stats::default();
        let mut host = MarkdHost {
            doc: &mut doc,
            editor: &mut editor,
            outline: &mut outline,
            stats: &mut stats_cache,
            fallback_dir: dir.clone(),
            workspace_root: dir.clone(),
            workspace_index: Some(index),
            wrote_current: false,
            backup: None,
        };
        let info = host.workspace_info();
        assert!(info.index.enabled);
        assert_eq!(info.index.status, "ready");
        assert_eq!(info.index.indexed_documents, 1);
        assert!(info.recent_files.iter().any(|f| f.path == "算法笔记.md"));
        assert!(
            !dir.join("index.sqlite-write-probe").exists(),
            "索引不应写工作区里的其他文件"
        );

        let result = host
            .workspace_search("冒泡排序", 5, None, None)
            .expect("启用索引后应能检索");
        assert!(result.ok && result.enabled);
        assert_eq!(result.hits.len(), 1);
        assert_eq!(result.hits[0].path, "算法笔记.md");
        assert!(result.hits[0].snippet.contains("冒泡排序"));
        assert!(result.hits[0].snippet.chars().count() <= 500);

        // 未启用时返回可操作错误，不静默扫描。
        let mut disabled = host_for(&mut doc, &mut editor, &mut outline, &mut stats_cache);
        let err = disabled
            .workspace_search("冒泡排序", 5, None, None)
            .unwrap_err();
        assert!(err.contains("WORKSPACE_INDEX_DISABLED"), "{err}");
        assert!(!err.is_empty());
        let info = disabled.workspace_info();
        assert!(!info.index.enabled);
        assert_eq!(info.index.status, "off");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn p2b_workspace_proposal_applies_disk_and_open_docs_with_baselines() {
        use markd_ui_acp::{DocumentChangeSet, WorkspaceChangeSet};
        let dir = std::env::temp_dir().join(format!(
            "markd-p2b-host-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("notes")).unwrap();
        let path_a = dir.join("a.md");
        let path_b = dir.join("notes/b.md");
        std::fs::write(&path_a, "# A\n\n旧术语\n").unwrap();
        std::fs::write(&path_b, "# B\n\n旧术语\n").unwrap();
        let mut docs = vec![MarkdAiDocument {
            uid: 1,
            title: "A".into(),
            doc: Document::new("# A\n\n旧术语\n", Some(path_a.clone())),
            editor: EditorState::default(),
            outline: Vec::new(),
            stats: Stats::default(),
            last_active: true,
        }];
        let mut override_uid = None;
        let mut host = MarkdAiHost {
            docs: &mut docs,
            current: Some(0),
            selected_override: &mut override_uid,
            fallback_dir: dir.clone(),
            workspace_root: dir.clone(),
            workspace_index: None,
            wrote_current: false,
            wrote_title: None,
            backup: None,
        };
        let base_rev = host.docs[0].doc.rev;
        let insert_term = vec![ChangeOp::InsertBlockAfter {
            block: 0,
            content: "统一术语：新术语".into(),
        }];
        let ws = WorkspaceChangeSet {
            intent: "统一术语".into(),
            changes: vec![
                DocumentChangeSet {
                    target_document: "a.md".into(),
                    base_revision: Some(base_rev),
                    base_hash: None,
                    ops: insert_term.clone(),
                },
                DocumentChangeSet {
                    target_document: "notes/b.md".into(),
                    base_revision: None,
                    base_hash: None,
                    ops: insert_term.clone(),
                },
            ],
        };
        let preview = host.propose_workspace_change_set(&ws).unwrap();
        assert_eq!(preview.summary.documents, 2);
        assert_eq!(preview.summary.conflicts, 0);
        assert_eq!(preview.items[0].document_id, Some(1));
        assert_eq!(preview.items[0].path, "a.md");
        assert!(preview.items[0].new_source.contains("统一术语"));
        assert_eq!(preview.items[1].document_id, None);
        assert_eq!(preview.items[1].path, "notes/b.md");
        assert!(preview.items[1].new_source.contains("统一术语"));
        assert!(preview.items[1].error.is_none());
        // propose 不落盘、不改内存文档。
        assert_eq!(std::fs::read_to_string(&path_b).unwrap(), "# B\n\n旧术语\n");
        assert!(!host.docs[0].doc.source().contains("统一术语"));

        // 应用磁盘文档：需要预览返回的 base_hash。
        let disk_change = DocumentChangeSet {
            target_document: "notes/b.md".into(),
            base_revision: Some(preview.items[1].base_revision),
            base_hash: Some(preview.items[1].base_hash.clone()),
            ops: insert_term.clone(),
        };
        let applied = host
            .apply_workspace_change_set(&WorkspaceChangeSet {
                intent: "统一术语".into(),
                changes: vec![disk_change.clone()],
            })
            .unwrap();
        assert!(applied.ok);
        assert!(applied.results[0].ok);
        let b_after = std::fs::read_to_string(&path_b).unwrap();
        assert!(b_after.contains("统一术语"), "{b_after}");
        assert_eq!(applied.results[0].source_hash, fnv_hex(&b_after));

        // 手改磁盘后再用旧基线应用：该篇冲突且不覆盖用户修改。
        std::fs::write(&path_b, "# B\n\n手改内容\n").unwrap();
        let conflict = host
            .apply_workspace_change_set(&WorkspaceChangeSet {
                intent: "统一术语".into(),
                changes: vec![disk_change],
            })
            .unwrap();
        assert!(!conflict.ok);
        assert!(!conflict.results[0].ok);
        let err = conflict.results[0].error.clone().unwrap_or_default();
        assert!(err.contains("修改") || err.contains("哈希"), "{err}");
        assert_eq!(
            std::fs::read_to_string(&path_b).unwrap(),
            "# B\n\n手改内容\n"
        );

        // 应用已打开文档：走单文档事务，revision 递增。
        let open_change = DocumentChangeSet {
            target_document: "1".into(),
            base_revision: Some(base_rev),
            base_hash: Some(preview.items[0].base_hash.clone()),
            ops: insert_term,
        };
        let applied_open = host
            .apply_workspace_change_set(&WorkspaceChangeSet {
                intent: "统一术语".into(),
                changes: vec![open_change],
            })
            .unwrap();
        assert!(applied_open.ok, "{:?}", applied_open.results);
        assert!(host.docs[0].doc.source().contains("统一术语"));
        assert!(host.docs[0].doc.rev > base_rev);
        assert_eq!(
            applied_open.results[0].source_hash,
            fnv_hex(&host.docs[0].doc.source())
        );

        // 打开文档在预览后被手改：应用时按 revision 冲突拒绝。
        let ws2 = WorkspaceChangeSet {
            intent: "再改".into(),
            changes: vec![DocumentChangeSet {
                target_document: "a.md".into(),
                base_revision: Some(host.docs[0].doc.rev),
                base_hash: None,
                ops: vec![ChangeOp::InsertBlockAfter {
                    block: 0,
                    content: "第二处".into(),
                }],
            }],
        };
        let p2 = host.propose_workspace_change_set(&ws2).unwrap();
        assert!(p2.items[0].error.is_none());
        host.docs[0].doc.set_source("# A\n\n用户手改\n");
        let stale = host
            .apply_workspace_change_set(&WorkspaceChangeSet {
                intent: "再改".into(),
                changes: vec![DocumentChangeSet {
                    target_document: "a.md".into(),
                    base_revision: Some(p2.items[0].base_revision),
                    base_hash: Some(p2.items[0].base_hash.clone()),
                    ops: vec![ChangeOp::InsertBlockAfter {
                        block: 0,
                        content: "第二处".into(),
                    }],
                }],
            })
            .unwrap();
        assert!(!stale.results[0].ok);
        assert!(
            stale.results[0]
                .error
                .as_deref()
                .unwrap_or("")
                .contains("修改")
        );
        assert_eq!(host.docs[0].doc.source(), "# A\n\n用户手改\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn p2b_workspace_limits_path_guards_and_missing_files() {
        use markd_ui_acp::{DocumentChangeSet, WorkspaceChangeSet};
        let root = std::env::temp_dir().join(format!(
            "markd-p2b-guard-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let outside =
            std::env::temp_dir().join(format!("markd-p2b-outside-{}.md", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&outside, "# 外部\n").unwrap();
        std::fs::write(root.join("notes.txt"), "x").unwrap();
        std::fs::write(root.join("notes.md"), "# 笔记\n\n内容\n").unwrap();
        let mut docs: Vec<MarkdAiDocument> = Vec::new();
        let mut override_uid = None;
        let mut host = MarkdAiHost {
            docs: &mut docs,
            current: None,
            selected_override: &mut override_uid,
            fallback_dir: root.clone(),
            workspace_root: root.clone(),
            workspace_index: None,
            wrote_current: false,
            wrote_title: None,
            backup: None,
        };
        let op = vec![ChangeOp::InsertBlockAfter {
            block: 0,
            content: "新增".into(),
        }];
        let mk = |target: &str| WorkspaceChangeSet {
            intent: "测试".into(),
            changes: vec![DocumentChangeSet {
                target_document: target.into(),
                base_revision: None,
                base_hash: None,
                ops: op.clone(),
            }],
        };
        // 拒绝 ..
        let err = host
            .propose_workspace_change_set(&mk("../outside.md"))
            .unwrap_err();
        assert!(err.contains(".."), "{err}");
        // 拒绝工作区外绝对路径
        let err = host
            .propose_workspace_change_set(&mk(&outside.to_string_lossy()))
            .unwrap_err();
        assert!(err.contains("越出"), "{err}");
        // 拒绝非 Markdown
        let err = host
            .propose_workspace_change_set(&mk("notes.txt"))
            .unwrap_err();
        assert!(err.contains("Markdown"), "{err}");
        // 拒绝符号链接逃逸
        #[cfg(unix)]
        {
            let link = root.join("escape.md");
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            let err = host
                .propose_workspace_change_set(&mk("escape.md"))
                .unwrap_err();
            assert!(err.contains("越出"), "{err}");
        }
        // 文件不存在：作为该篇 Missing 项报告，不拖累整批。
        let preview = host
            .propose_workspace_change_set(&mk("notes/missing.md"))
            .unwrap();
        assert_eq!(preview.summary.conflicts, 1);
        assert!(
            preview.items[0]
                .error
                .as_deref()
                .unwrap_or("")
                .contains("文件不存在")
        );
        // 超过 20 篇整批拒绝。
        let many = WorkspaceChangeSet {
            intent: "太多".into(),
            changes: (0..21)
                .map(|i| DocumentChangeSet {
                    target_document: format!("notes/{i}.md"),
                    base_revision: None,
                    base_hash: None,
                    ops: op.clone(),
                })
                .collect(),
        };
        let err = host.propose_workspace_change_set(&many).unwrap_err();
        assert!(err.contains("最多 20 篇"), "{err}");
        // 超过约 200 KB 整批拒绝。
        let big = root.join("big.md");
        std::fs::write(&big, format!("# 大\n\n{}", "字".repeat(120_000))).unwrap();
        let err = host
            .propose_workspace_change_set(&mk("big.md"))
            .unwrap_err();
        assert!(err.contains("200 KB"), "{err}");
        let _ = std::fs::remove_file(&outside);
        let _ = std::fs::remove_dir_all(&root);
    }
}
