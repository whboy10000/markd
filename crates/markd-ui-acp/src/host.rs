//! ACP 面板访问编辑器能力的抽象：UI crate 不直接依赖 `markd-ui`，由外壳注入实现。
//!
//! 协议版本 2 在原有写入/读取能力之上增加文档 revision、块摘要、选区/光标、
//! ChangeSet（应用与提案）以及发送给 Agent 的上下文信封。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 宿主能力协议版本：v2 起支持 ChangeSet、revision、块摘要与上下文信封。
pub const HOST_PROTOCOL_VERSION: u32 = 2;

/// 桥接层暴露的全部 Markd 工具名（能力协商时返回）。
pub const HOST_TOOL_NAMES: &[&str] = &[
    "markd_append_markdown",
    "markd_insert_markdown",
    "markd_replace_selection",
    "markd_replace_document",
    "markd_edit_document",
    "markd_insert_after_many",
    "markd_get_document",
    "markd_list_documents",
    "markd_select_document",
    "markd_get_host_capabilities",
    "markd_get_blocks",
    "markd_get_selection",
    "markd_apply_changeset",
    "markd_reveal_range",
    "markd_get_outline",
    "markd_create_document",
    "markd_open_document",
    "markd_save_document",
    "markd_insert_component",
    "markd_get_workspace_info",
    "markd_workspace_search",
    "markd_apply_workspace_changeset",
    "markd_undo_last_change",
];

/// 写入 Markdown 的目标位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteTarget {
    /// 追加到文档末尾（默认的自动写入方式）。
    Append,
    /// 作为新块插入到当前活动块之后。
    Cursor,
    /// 替换当前选中的文字。
    Selection,
    /// 覆盖整篇文档（必须经过用户确认）。
    ReplaceAll,
}

impl WriteTarget {
    pub fn action_label(self) -> &'static str {
        match self {
            WriteTarget::Append => "追加到文末",
            WriteTarget::Cursor => "插入到光标处",
            WriteTarget::Selection => "替换选中内容",
            WriteTarget::ReplaceAll => "覆盖全文",
        }
    }
}

/// 当前宿主打开的一篇 Markdown 文档（多标签场景用于智能选择写入目标）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OpenDocumentInfo {
    /// 标签唯一标识（通常在本次会话内稳定）。
    pub id: u64,
    /// 标签显示名（通常是文件名去掉扩展名；未保存文档为「新建标签页一」等）。
    pub title: String,
    /// 文档在磁盘上的路径；未保存的新文档为 `None`。
    pub path: Option<PathBuf>,
    /// 是否有尚未保存的修改。
    pub dirty: bool,
    /// 文档当前 revision（每次编辑/撤销/重做递增）。
    pub revision: u64,
}

impl OpenDocumentInfo {
    /// 标题 + 路径的可读描述，用于提示条与错误信息。
    pub fn display_label(&self) -> String {
        match &self.path {
            Some(path) => format!("{}（{}）", self.title, path.display()),
            None => self.title.clone(),
        }
    }
}

/// 当前编辑器的简要上下文，供写入前检查与给 Agent 的提示使用。
#[derive(Clone, Debug, Default)]
pub struct EditorContext {
    /// 已保存文档的绝对路径；未保存的新文档为 `None`。
    pub saved_path: Option<PathBuf>,
    /// 当前是否存在可替换的文本选区。
    pub has_selection: bool,
}

impl EditorContext {
    pub fn is_saved(&self) -> bool {
        self.saved_path.is_some()
    }
}

/// 文档大纲中的一条标题（带行号与全局字符偏移，供 Agent 定位）。
#[derive(Clone, Debug, Default, Serialize)]
pub struct HeadingInfo {
    pub level: u8,
    pub title: String,
    /// 1 起的行号。
    pub line: usize,
    /// 全局字符偏移（0 起）。
    pub char_offset: usize,
    /// 所在块下标。
    pub block: usize,
}

/// 当前选区信息（块内字符下标为 0 起）。
#[derive(Clone, Debug, Default, Serialize)]
pub struct SelectionInfo {
    pub block: usize,
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// 当前光标位置摘要。
#[derive(Clone, Debug, Default, Serialize)]
pub struct CursorInfo {
    /// 光标所在块下标。
    pub block: usize,
    /// 光标所在块内的字符下标（0 起）。
    pub char_offset: usize,
    /// 1 起的行号。
    pub line: usize,
    /// 1 起的列号。
    pub col: usize,
}

/// 文档块摘要：块定位使用 `(revision, block, source_hash)`。
#[derive(Clone, Debug, Default, Serialize)]
pub struct BlockInfo {
    pub block: usize,
    pub id: String,
    pub kind: String,
    pub lang: Option<String>,
    /// 块源码在整篇文档中的起始字符下标（含）。
    pub char_start: usize,
    /// 块源码在整篇文档中的结束字符下标（不含）。
    pub char_end: usize,
    /// 块源码的稳定哈希（FNV-1a 64-bit，十六进制）。
    pub source_hash: String,
    /// 块源码的短预览（用于上下文与控制台展示）。
    pub preview: String,
    /// 块源码全文（`markd_get_blocks` 返回给 Agent 用于精确编辑）。
    pub source: String,
}

/// 编辑器当前文档结构快照，随 `markd_get_document` 返回给 Agent。
#[derive(Clone, Debug, Default, Serialize)]
pub struct DocumentSnapshot {
    pub outline: Vec<HeadingInfo>,
    pub active_block: usize,
    pub cursor_line: usize,
    pub cursor_col: usize,
    pub cursor: CursorInfo,
    pub selection: Option<SelectionInfo>,
    pub total_lines: usize,
    pub total_chars: usize,
    pub block_count: usize,
    /// 文档当前 revision（每次编辑/撤销/重做递增）。
    pub revision: u64,
    /// 全文源码哈希（FNV-1a 64-bit，十六进制）。
    pub source_hash: String,
    /// 文档是否有未保存修改。
    pub dirty: bool,
    /// 宿主当前是否有可操作的文档（空宿主为 false）。
    pub has_document: bool,
    /// 全部块摘要（按文档顺序）。
    pub blocks: Vec<BlockInfo>,
}

/// 定位文档位置的结果。
#[derive(Clone, Debug, Serialize)]
pub struct RevealResult {
    pub ok: bool,
    pub document_id: Option<u64>,
    pub block: usize,
    pub revision: u64,
    pub message: String,
}

/// 工作区摘要信息（`markd_get_workspace_info` 返回）。
#[derive(Clone, Debug, Default, Serialize)]
pub struct WorkspaceInfo {
    pub root: Option<String>,
    pub name: String,
    pub is_git: bool,
    pub git_branch: Option<String>,
    pub git_dirty: Option<bool>,
    pub recent_files: Vec<WorkspaceRecentFile>,
    pub index: WorkspaceIndexInfo,
    pub open_documents: Vec<OpenDocumentInfo>,
}

/// 工作区最近修改的 Markdown 文件摘要（`markd_get_workspace_info`）。
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct WorkspaceRecentFile {
    pub path: String,
    pub title: String,
    pub updated_at: String,
}

/// 本地工作区索引状态（`markd_get_workspace_info`）。
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct WorkspaceIndexInfo {
    pub supported: bool,
    pub enabled: bool,
    /// off / building / ready / stale / error
    pub status: String,
    pub indexed_documents: usize,
    pub last_indexed_at: Option<String>,
    pub size_bytes: u64,
}

/// 一条工作区检索命中（`markd_workspace_search`）。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct WorkspaceSearchHit {
    pub path: String,
    pub title: String,
    pub heading: String,
    pub line: usize,
    pub char_start: usize,
    pub snippet: String,
    pub score: f64,
    pub updated_at: String,
}

/// `markd_workspace_search` 的完整返回。
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct WorkspaceSearchResult {
    pub ok: bool,
    pub enabled: bool,
    pub indexed_documents: usize,
    pub last_indexed_at: Option<String>,
    pub hits: Vec<WorkspaceSearchHit>,
    pub truncated: bool,
}

/// 插入结构化组件的请求（`markd_insert_component`）。
#[derive(Clone, Debug, Default, serde::Deserialize)]
pub struct ComponentRequest {
    /// table / mermaid / chart / live_table / code / image / callout。
    pub kind: String,
    /// 插入到该块之后；`None` 表示文档末尾。
    #[serde(default)]
    pub after_block: Option<usize>,
    /// 结构化参数：不同 kind 使用不同字段。
    #[serde(default)]
    pub data: serde_json::Value,
    /// 可选：替换已有块（块下标，含两端）。
    #[serde(default)]
    pub replace_start: Option<usize>,
    #[serde(default)]
    pub replace_end: Option<usize>,
}

/// 宿主能力特性开关。
#[derive(Clone, Debug, Default, Serialize)]
pub struct HostFeatures {
    pub multi_document: bool,
    pub document_revisions: bool,
    pub changesets: bool,
    pub proposals: bool,
    pub block_read: bool,
    pub workspace_search: bool,
    pub workspace_changesets: bool,
    pub terminal: bool,
    pub export: bool,
    pub cloud: bool,
    pub host_events: bool,
}

/// `markd_get_host_capabilities` 的返回结构。
#[derive(Clone, Debug, Default, Serialize)]
pub struct HostCapabilities {
    pub protocol_version: u32,
    pub app_version: String,
    pub features: HostFeatures,
    pub tools: Vec<String>,
}

impl HostCapabilities {
    /// 未专门实现 v2 能力的宿主：协议号仍为 2，但特性开关全部关闭。
    pub fn baseline() -> Self {
        Self {
            protocol_version: HOST_PROTOCOL_VERSION,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            features: HostFeatures::default(),
            tools: Vec::new(),
        }
    }

    /// Markd 编辑器宿主能力（`multi_document` 由单文档 / 多标签宿主区分）。
    pub fn markd(multi_document: bool) -> Self {
        Self {
            protocol_version: HOST_PROTOCOL_VERSION,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            features: HostFeatures {
                multi_document,
                document_revisions: true,
                changesets: true,
                proposals: true,
                block_read: true,
                workspace_search: true,
                workspace_changesets: true,
                terminal: true,
                ..HostFeatures::default()
            },
            tools: HOST_TOOL_NAMES.iter().map(|s| s.to_string()).collect(),
        }
    }
}

/// ChangeSet 的执行模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeMode {
    #[default]
    Apply,
    Propose,
}

/// ChangeSet 中的单个结构化修改操作。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ChangeOp {
    /// 块内字符区间替换（`start` / `end` 为块源码内的字符下标，`end` 不含）。
    ReplaceRange {
        block: usize,
        start: usize,
        end: usize,
        text: String,
    },
    /// 在指定块之后插入一个或多个 Markdown 块。
    InsertBlockAfter { block: usize, content: String },
    /// 在指定块之前插入一个或多个 Markdown 块。
    InsertBlockBefore { block: usize, content: String },
    /// 用新内容替换连续块（`start` / `end` 均为块下标，含两端）。
    ReplaceBlocks {
        start: usize,
        end: usize,
        content: String,
    },
    /// 删除连续块（`start` / `end` 均为块下标，含两端）。
    DeleteBlocks { start: usize, end: usize },
    /// 更新或新增 YAML Front Matter（`content` 为 `---` 之间的 YAML 正文）。
    SetFrontmatter { content: String },
    /// 插入图片/附件（P0 仅解析并返回可读的未支持错误，待接入图片管线）。
    InsertAsset {
        #[serde(default)]
        block: Option<usize>,
        path: String,
        #[serde(default)]
        alt: Option<String>,
    },
}

impl ChangeOp {
    pub fn name(&self) -> &'static str {
        match self {
            ChangeOp::ReplaceRange { .. } => "replace_range",
            ChangeOp::InsertBlockAfter { .. } => "insert_block_after",
            ChangeOp::InsertBlockBefore { .. } => "insert_block_before",
            ChangeOp::ReplaceBlocks { .. } => "replace_blocks",
            ChangeOp::DeleteBlocks { .. } => "delete_blocks",
            ChangeOp::SetFrontmatter { .. } => "set_frontmatter",
            ChangeOp::InsertAsset { .. } => "insert_asset",
        }
    }
}

/// 统一的文档修改语言（P0：全部用 Markdown 源码区间表达）。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ChangeSet {
    /// 必填：修改所基于的文档 revision；与当前 revision 不一致时返回 409 冲突。
    #[serde(default)]
    pub base_revision: Option<u64>,
    /// 可选：目标文档 id / 标题 / 路径（工具层也支持独立的 `document` 参数）。
    #[serde(default)]
    pub target_document: Option<serde_json::Value>,
    /// 可选：本次修改意图的自然语言说明。
    #[serde(default)]
    pub intent: Option<String>,
    /// apply（默认）或 propose（只返回差异预览，不修改文档）。
    #[serde(default)]
    pub mode: ChangeMode,
    #[serde(default)]
    pub ops: Vec<ChangeOp>,
}

impl ChangeSet {
    /// 从 `target_document` 提取文档选择器字符串（支持数字 id 或字符串）。
    pub fn target_selector(&self) -> Option<String> {
        self.target_document.as_ref().and_then(|v| match v {
            serde_json::Value::Number(n) => Some(n.to_string()),
            serde_json::Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
            _ => None,
        })
    }
}

/// 工作区级提案中的单篇文档变更（P2-B）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DocumentChangeSet {
    /// 打开文档用 selector（id/标题/文件名/路径）；未打开文档用工作区相对路径。
    pub target_document: String,
    /// 打开文档的基线 revision；磁盘未打开文档可省略。
    #[serde(default)]
    pub base_revision: Option<u64>,
    /// 提案创建时的基线源码哈希（由宿主 propose 填充并用于应用前复核）。
    #[serde(default)]
    pub base_hash: Option<String>,
    pub ops: Vec<ChangeOp>,
}

/// 一次工作区级请求（P2-B，跨文档强制只允许 propose）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkspaceChangeSet {
    #[serde(default)]
    pub intent: String,
    pub changes: Vec<DocumentChangeSet>,
}

/// 工作区提案里的单篇预览（附带旧/新源码仅供本地审阅窗口生成 diff，不序列化给模型）。
#[derive(Clone, Debug, Serialize)]
pub struct WorkspacePreviewItem {
    pub proposal_id: String,
    pub target_document: String,
    pub document_id: Option<u64>,
    pub title: String,
    /// 工作区相对路径（使用 `/` 分隔）。
    pub path: String,
    /// 规范化后的绝对路径（磁盘文档应用/撤销用）。
    pub resolved_path: Option<String>,
    pub base_revision: u64,
    pub base_hash: String,
    pub added_chars: usize,
    pub deleted_chars: usize,
    pub preview: ChangePreview,
    pub error: Option<String>,
    #[serde(skip)]
    pub old_source: String,
    #[serde(skip)]
    pub new_source: String,
}

/// 工作区提案摘要统计。
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct WorkspaceSummary {
    pub documents: usize,
    pub added: usize,
    pub deleted: usize,
    pub conflicts: usize,
}

/// `markd_apply_workspace_changeset` 在 propose 模式下的返回。
#[derive(Clone, Debug, Serialize)]
pub struct WorkspacePreview {
    pub ok: bool,
    pub group_id: String,
    pub mode: String,
    pub intent: String,
    pub created_at: String,
    pub items: Vec<WorkspacePreviewItem>,
    pub summary: WorkspaceSummary,
}

/// 单篇工作区变更应用结果。
#[derive(Clone, Debug, Serialize)]
pub struct WorkspaceChangeItemResult {
    pub target_document: String,
    pub path: String,
    pub document_id: Option<u64>,
    pub ok: bool,
    pub error: Option<String>,
    pub revision: u64,
    pub source_hash: String,
    pub added_chars: usize,
    pub deleted_chars: usize,
    pub result: Option<ChangeResult>,
}

/// 工作区变更批量应用结果（逐篇报告，部分失败不回滚已成功项）。
#[derive(Clone, Debug, Serialize)]
pub struct WorkspaceChangeResult {
    pub ok: bool,
    pub results: Vec<WorkspaceChangeItemResult>,
    pub summary: WorkspaceSummary,
}

/// 批量撤销中被跳过的文档。
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct WorkspaceUndoSkip {
    pub path: String,
    pub reason: String,
}

/// 工作区提案组批量撤销结果。
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct WorkspaceUndoResult {
    pub ok: bool,
    pub restored: Vec<String>,
    pub skipped: Vec<WorkspaceUndoSkip>,
    pub message: String,
}

/// 单条变更的差异摘要。
#[derive(Clone, Debug, Serialize)]
pub struct ChangeSummary {
    pub index: usize,
    pub op: String,
    pub target: String,
    pub deleted_chars: usize,
    pub added_chars: usize,
    pub summary: String,
}

/// `markd_apply_changeset` 在 `mode: propose` 时的返回：不修改文档。
#[derive(Clone, Debug, Serialize)]
pub struct ChangePreview {
    pub proposal_id: String,
    pub mode: String,
    pub base_revision: u64,
    pub current_revision: u64,
    pub target_document: Option<u64>,
    pub intent: Option<String>,
    pub summary: String,
    pub changes: Vec<ChangeSummary>,
    pub deleted_chars: usize,
    pub added_chars: usize,
    pub risky: bool,
}

/// ChangeSet 应用成功后的返回：包含新 revision。
#[derive(Clone, Debug, Serialize)]
pub struct ChangeResult {
    pub ok: bool,
    pub revision: u64,
    pub previous_revision: u64,
    pub document_id: Option<u64>,
    pub source_hash: String,
    pub op_count: usize,
    pub deleted_chars: usize,
    pub added_chars: usize,
    pub message: String,
}

/// 构造与 `409 Conflict` 风格一致的 revision 冲突错误。
pub fn revision_conflict_error(base: u64, current: u64, snapshot: &DocumentSnapshot) -> String {
    let mut hints: Vec<String> = snapshot
        .blocks
        .iter()
        .take(12)
        .map(|b| {
            format!(
                "#{} {}({})",
                b.block,
                b.kind,
                &b.source_hash[..b.source_hash.len().min(8)]
            )
        })
        .collect();
    if snapshot.blocks.len() > 12 {
        hints.push(format!("…共 {} 块", snapshot.blocks.len()));
    }
    let hint_text = if hints.is_empty() {
        "（当前没有块）".to_string()
    } else {
        hints.join("；")
    };
    format!(
        "409 Conflict: base_revision {base} 已过期，文档当前 revision 为 {current}；文档可能已被用户或其他操作修改，请重新调用 markd_get_document / markd_get_blocks 获取最新内容与 revision 后重试。当前块摘要：{hint_text}"
    )
}

/// 上下文信封中的工作区信息（P0 仅带根目录，Git 信息后续阶段补齐）。
#[derive(Clone, Debug, Default, Serialize)]
pub struct AgentWorkspaceContext {
    pub root: Option<String>,
    pub git_branch: Option<String>,
    pub is_git_dirty: Option<bool>,
}

/// 上下文信封中的聚焦位置。
#[derive(Clone, Debug, Default, Serialize)]
pub struct AgentFocus {
    pub heading: Option<String>,
    pub selection: Option<SelectionInfo>,
    pub selection_truncated: bool,
    pub cursor: CursorInfo,
    pub active_block: usize,
}

/// 上下文信封中的当前目标文档。
#[derive(Clone, Debug, Default, Serialize)]
pub struct AgentTargetDocument {
    pub id: Option<u64>,
    pub title: String,
    pub path: Option<String>,
    pub dirty: bool,
    pub revision: u64,
    pub source_hash: String,
    pub total_chars: usize,
    pub outline: Vec<String>,
    pub block_count: usize,
    pub focus: AgentFocus,
    pub excerpt: String,
    pub excerpt_truncated: bool,
}

/// 上下文信封中的打开文档条目。
#[derive(Clone, Debug, Default, Serialize)]
pub struct AgentOpenDocument {
    pub id: u64,
    pub title: String,
    pub path: Option<String>,
    pub dirty: bool,
    pub revision: u64,
    pub target: bool,
}

/// 每次发送给 Agent 时附加的上下文信封（当前文档 + 选区 + 打开文档，长文按章节裁剪）。
#[derive(Clone, Debug, Default, Serialize)]
pub struct AgentContextEnvelope {
    pub mode: String,
    pub workspace: AgentWorkspaceContext,
    pub target_document: Option<AgentTargetDocument>,
    pub open_documents: Vec<AgentOpenDocument>,
    pub context_options: Vec<String>,
    pub attached_files: Vec<String>,
}

const CONTEXT_EXCERPT_CHAR_BUDGET: usize = 4_000;
const CONTEXT_SELECTION_CHAR_BUDGET: usize = 4_000;

fn truncate_chars(text: &str, max: usize) -> (String, bool) {
    if text.chars().count() <= max {
        (text.to_string(), false)
    } else {
        (text.chars().take(max).collect(), true)
    }
}

impl AgentContextEnvelope {
    /// 由宿主各部分拼装上下文信封（P0 预算：小文档带全文，大文档带大纲 + 聚焦章节片段）。
    pub fn from_parts(
        editor_ctx: &EditorContext,
        snapshot: &DocumentSnapshot,
        open_docs: &[OpenDocumentInfo],
        current_doc_id: Option<u64>,
        workspace_root: Option<&Path>,
    ) -> Self {
        let target_info = current_doc_id.and_then(|id| open_docs.iter().find(|d| d.id == id));
        let has_target = snapshot.has_document
            || target_info.is_some()
            || editor_ctx.saved_path.is_some()
            || snapshot.block_count > 0;

        let target_document = if has_target {
            let path = target_info
                .and_then(|d| d.path.clone())
                .or_else(|| editor_ctx.saved_path.clone());
            let title = target_info
                .map(|d| d.title.clone())
                .or_else(|| {
                    path.as_ref().and_then(|p| {
                        p.file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .filter(|s| !s.trim().is_empty())
                    })
                })
                .unwrap_or_else(|| "当前文档".to_string());
            let dirty = target_info.map(|d| d.dirty).unwrap_or(snapshot.dirty);
            let focus_block = snapshot
                .selection
                .as_ref()
                .map(|s| s.block)
                .unwrap_or(snapshot.active_block);

            let mut focus_heading_idx: Option<usize> = None;
            for (i, h) in snapshot.outline.iter().enumerate() {
                if h.block <= focus_block {
                    focus_heading_idx = Some(i);
                } else {
                    break;
                }
            }
            let focus_heading = focus_heading_idx.map(|i| {
                let h = &snapshot.outline[i];
                format!("H{} {}", h.level, h.title)
            });

            let excerpt = if snapshot.total_chars <= CONTEXT_EXCERPT_CHAR_BUDGET {
                snapshot
                    .blocks
                    .iter()
                    .map(|b| b.source.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            } else if let Some(i) = focus_heading_idx {
                let heading = &snapshot.outline[i];
                let start_block = heading.block.min(snapshot.blocks.len());
                let end_block = snapshot
                    .outline
                    .iter()
                    .skip(i + 1)
                    .find(|h| h.level <= heading.level)
                    .map(|h| h.block.min(snapshot.blocks.len()))
                    .unwrap_or(snapshot.blocks.len());
                let section = snapshot.blocks[start_block..end_block.max(start_block)]
                    .iter()
                    .map(|b| b.source.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                truncate_chars(&section, CONTEXT_EXCERPT_CHAR_BUDGET).0
            } else {
                let mut buf = String::new();
                let mut used = 0usize;
                for b in &snapshot.blocks {
                    let block_chars = b.source.chars().count();
                    if used + block_chars > CONTEXT_EXCERPT_CHAR_BUDGET {
                        let (part, _) = truncate_chars(
                            &b.source,
                            CONTEXT_EXCERPT_CHAR_BUDGET.saturating_sub(used),
                        );
                        buf.push_str(&part);
                        break;
                    }
                    if !buf.is_empty() {
                        buf.push('\n');
                        used += 1;
                    }
                    buf.push_str(&b.source);
                    used += block_chars;
                }
                buf
            };
            let excerpt_chars = excerpt.chars().count();
            let excerpt_truncated = excerpt_chars < snapshot.total_chars;

            let (selection, selection_truncated) = match snapshot.selection.clone() {
                Some(mut sel) => {
                    let (text, truncated) =
                        truncate_chars(&sel.text, CONTEXT_SELECTION_CHAR_BUDGET);
                    sel.text = text;
                    (Some(sel), truncated)
                }
                None => (None, false),
            };

            let outline = snapshot
                .outline
                .iter()
                .map(|h| format!("H{} {} [block {}]", h.level, h.title, h.block))
                .collect::<Vec<_>>();

            Some(AgentTargetDocument {
                id: target_info.map(|d| d.id).or(current_doc_id),
                title,
                path: path.map(|p| p.display().to_string()),
                dirty,
                revision: snapshot.revision,
                source_hash: snapshot.source_hash.clone(),
                total_chars: snapshot.total_chars,
                outline,
                block_count: snapshot.block_count,
                focus: AgentFocus {
                    heading: focus_heading,
                    selection,
                    selection_truncated,
                    cursor: snapshot.cursor.clone(),
                    active_block: snapshot.active_block,
                },
                excerpt,
                excerpt_truncated,
            })
        } else {
            None
        };

        let open_documents = open_docs
            .iter()
            .map(|d| AgentOpenDocument {
                id: d.id,
                title: d.title.clone(),
                path: d.path.as_ref().map(|p| p.display().to_string()),
                dirty: d.dirty,
                revision: d.revision,
                target: Some(d.id) == current_doc_id,
            })
            .collect::<Vec<_>>();

        let mut context_options = vec!["current_document".to_string()];
        if snapshot.selection.is_some() {
            context_options.push("selection".to_string());
        }
        if !open_docs.is_empty() {
            context_options.push("open_documents".to_string());
        }

        Self {
            mode: if workspace_root.is_some() {
                "document_or_workspace".to_string()
            } else {
                "document".to_string()
            },
            workspace: AgentWorkspaceContext {
                root: workspace_root.map(|p| p.display().to_string()),
                git_branch: None,
                is_git_dirty: None,
            },
            target_document,
            open_documents,
            context_options,
            attached_files: Vec::new(),
        }
    }
}

/// 宿主（Markd 主应用）提供给 ACP Agent 的能力。
pub trait HostAccess {
    /// 读取文本文件；当前打开的文档应返回编辑器里的实时源码（含未保存修改）。
    fn read_file(&mut self, path: &Path) -> Result<String, String>;

    /// 写入文本文件；目标是当前打开文档时直接更新文档（保留撤销），否则原子写盘。
    fn write_file(&mut self, path: &Path, content: &str) -> Result<(), String>;

    /// 新建会话时的默认工作目录（通常是当前文档所在目录）。
    fn default_cwd(&mut self) -> PathBuf;

    /// 当前打开文档的绝对路径（用于「附上当前文档」上下文）。
    fn current_context_file(&mut self) -> Option<PathBuf> {
        None
    }

    /// 当前宿主中所有已打开的 Markdown 文档（按标签顺序）。
    /// 单文档宿主返回空列表即可；MarkdAI 多标签宿主返回全部文档供智能选目标。
    fn open_documents(&mut self) -> Vec<OpenDocumentInfo> {
        Vec::new()
    }

    /// 当前写入目标文档的 id；没有多文档能力或没有文档时返回 `None`。
    fn current_document_id(&mut self) -> Option<u64> {
        None
    }

    /// 当前写入目标文档信息（默认从 [`Self::open_documents`] 与 [`Self::current_document_id`] 推导）。
    fn current_document(&mut self) -> Option<OpenDocumentInfo> {
        let id = self.current_document_id()?;
        self.open_documents().into_iter().find(|d| d.id == id)
    }

    /// 切换当前写入目标文档。`selector` 可为文档 id、标题、文件名或路径；
    /// 匹配不唯一或找不到时返回可读错误，不得随意猜测。
    fn select_document(&mut self, _selector: &str) -> Result<OpenDocumentInfo, String> {
        Err("当前宿主不支持切换写入文档".to_string())
    }

    /// 根据用户本轮输入自动判断写入目标：
    /// - `Ok(Some(info))`：已根据用户指令切换到该文档；
    /// - `Ok(None)`：无需切换（保持当前目标）；
    /// - `Err(msg)`：指令命中多个/无法确定的文档，调用方应提示用户先明确选择目标。
    fn auto_select_document_for_prompt(
        &mut self,
        _prompt: &str,
    ) -> Result<Option<OpenDocumentInfo>, String> {
        Ok(None)
    }

    /// 当前编辑器的写入上下文（是否已保存、是否有选区）。
    fn editor_context(&mut self) -> EditorContext {
        EditorContext::default()
    }

    /// 宿主能力协商（协议版本、特性开关、工具列表）。
    fn host_capabilities(&mut self) -> HostCapabilities {
        HostCapabilities::baseline()
    }

    /// 计算某个写入目标对应的源码区间与替换文本，供面板按盒子做流式写入动画。
    /// 返回 `Ok(None)` 时调用方回退到 `write_markdown` 直接写入。
    fn plan_write_target(
        &mut self,
        target: WriteTarget,
        content: &str,
    ) -> Result<Option<(usize, usize, String)>, String> {
        let _ = (target, content);
        Ok(None)
    }

    /// 把 Markdown 写入当前编辑器文档；所有写入都应进入文档撤销栈。
    /// 未保存的新文档必须返回可读错误提示，由面板提示用户先保存。
    fn write_markdown(&mut self, _target: WriteTarget, _content: &str) -> Result<(), String> {
        Err("当前宿主不支持写入编辑器".to_string())
    }

    /// 文档结构快照（大纲、光标、选区、规模、revision 与块摘要）。默认返回空快照。
    fn document_snapshot(&mut self) -> DocumentSnapshot {
        DocumentSnapshot::default()
    }

    /// 查询任意已打开文档的当前 revision；文档已关闭 / 不存在时返回 `None`。
    /// 提案卡片用它按「目标文档」而不是「当前文档」判断是否过期。
    fn document_revision(&mut self, document_id: u64) -> Option<u64> {
        if self.current_document_id() == Some(document_id) {
            return Some(self.document_snapshot().revision);
        }
        self.open_documents()
            .into_iter()
            .find(|d| d.id == document_id)
            .map(|d| d.revision)
    }

    /// 对当前编辑器文档做一次局部源码替换（字节区间 `start..end`，`replacement` 为 UTF-8 文本）。
    /// 必须进入文档撤销栈，并刷新大纲/统计。
    fn apply_source_edit(
        &mut self,
        _start: usize,
        _end: usize,
        _replacement: &str,
    ) -> Result<(), String> {
        Err("当前宿主不支持局部编辑".to_string())
    }

    /// 预检 ChangeSet 并返回差异摘要（不修改文档；`mode: propose`）。
    fn propose_change_set(&mut self, _change: &ChangeSet) -> Result<ChangePreview, String> {
        Err("当前宿主不支持变更集提案".to_string())
    }

    /// 校验并应用 ChangeSet；整批作为一个撤销步骤，应用前记录备份快照，返回新 revision。
    fn apply_change_set(&mut self, _change: &ChangeSet) -> Result<ChangeResult, String> {
        Err("当前宿主不支持变更集应用".to_string())
    }

    /// 构造发送给 Agent 的上下文信封（默认由宿主现有查询能力拼装）。
    fn agent_context(&mut self) -> AgentContextEnvelope {
        let editor_ctx = self.editor_context();
        let snapshot = self.document_snapshot();
        let open_docs = self.open_documents();
        let current_id = self.current_document_id();
        let workspace_root = self.default_cwd();
        AgentContextEnvelope::from_parts(
            &editor_ctx,
            &snapshot,
            &open_docs,
            current_id,
            Some(workspace_root.as_path()),
        )
    }

    /// 滚动定位到指定文档的块 / 字符区间并短暂高亮（P1 变更卡片「定位」）。
    fn reveal_range(
        &mut self,
        _document: Option<&str>,
        _block: Option<usize>,
        _start: Option<usize>,
        _end: Option<usize>,
    ) -> Result<RevealResult, String> {
        Err("当前宿主不支持定位到文档位置".to_string())
    }

    /// 新建一个 Markdown 文档标签页；`path` 给出时保存到磁盘，否则新建未保存标签页。
    fn create_document(
        &mut self,
        _title: Option<&str>,
        _path: Option<&Path>,
        _markdown: Option<&str>,
    ) -> Result<OpenDocumentInfo, String> {
        Err("当前宿主不支持新建文档".to_string())
    }

    /// 打开磁盘上的 Markdown 文档（已打开则切换到该标签页）。
    fn open_document(&mut self, _path: &Path) -> Result<OpenDocumentInfo, String> {
        Err("当前宿主不支持打开文档".to_string())
    }

    /// 保存指定文档（`document` 为 `None` 表示当前目标文档）；`path` 为未保存文档提供另存为路径。
    fn save_document(
        &mut self,
        _document: Option<&str>,
        _path: Option<&Path>,
    ) -> Result<OpenDocumentInfo, String> {
        Err("当前宿主不支持保存文档".to_string())
    }

    /// 插入结构化组件（表格 / Mermaid / 图表 / 代码块 / 图片 / 提示框）。
    fn insert_component(&mut self, _request: &ComponentRequest) -> Result<ChangeResult, String> {
        Err("当前宿主不支持插入结构化组件".to_string())
    }

    /// 工作区信息（根目录、是否 Git 仓库、打开文档列表）。
    fn workspace_info(&mut self) -> WorkspaceInfo {
        WorkspaceInfo {
            root: Some(self.default_cwd().display().to_string()),
            name: self
                .default_cwd()
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            open_documents: self.open_documents(),
            ..WorkspaceInfo::default()
        }
    }

    /// 当前工作区索引状态（P2-A，供上下文条轻量展示，不扫描文件系统）。
    fn workspace_index_info(&mut self) -> WorkspaceIndexInfo {
        WorkspaceIndexInfo {
            supported: true,
            enabled: false,
            status: "off".into(),
            ..WorkspaceIndexInfo::default()
        }
    }

    /// 检索本地工作区索引（P2-A）。索引未启用时必须返回可读错误，
    /// 不得静默退化为全盘扫描。
    fn workspace_search(
        &mut self,
        _query: &str,
        _limit: usize,
        _path_glob: Option<&str>,
        _tag: Option<&str>,
    ) -> Result<WorkspaceSearchResult, String> {
        Err("WORKSPACE_INDEX_DISABLED: 当前宿主未启用或暂不支持本地工作区索引".to_string())
    }

    /// 预检工作区级多文档提案（P2-B）。默认宿主不支持，返回可读错误。
    fn propose_workspace_change_set(
        &mut self,
        _change: &WorkspaceChangeSet,
    ) -> Result<WorkspacePreview, String> {
        Err(
            "当前宿主不支持跨文档工作区提案，请升级 Markd 或改用单文档 markd_apply_changeset"
                .into(),
        )
    }

    /// 应用工作区级变更（由用户逐篇确认后调用；逐篇报告，不回滚已成功项）。
    fn apply_workspace_change_set(
        &mut self,
        _change: &WorkspaceChangeSet,
    ) -> Result<WorkspaceChangeResult, String> {
        Err(
            "当前宿主不支持跨文档工作区写入，请升级 Markd 或改用单文档 markd_apply_changeset"
                .into(),
        )
    }

    /// 接受工作区提案中的单篇（默认不支持）。
    fn accept_proposal_item(&mut self, _proposal_id: &str) -> Result<ChangeResult, String> {
        Err("当前宿主不支持按篇接受工作区提案".into())
    }

    /// 撤销整个工作区提案组（逆序校验，被改动的文档跳过并报告）。
    fn undo_workspace_group(&mut self, _group_id: &str) -> Result<WorkspaceUndoResult, String> {
        Err("当前宿主不支持批量撤销工作区提案".into())
    }

    /// 撤销最近一次 Agent 写入批次（P1 变更卡片「撤销本次修改」）。
    fn undo_last_change(&mut self) -> Result<ChangeResult, String> {
        Err("当前宿主不支持撤销最近一次变更".to_string())
    }

    /// 是否支持编辑器内的流式写入动画（逐帧替换、单步撤销、可取消回滚）。
    fn supports_stream_edit(&self) -> bool {
        false
    }

    /// 开始一段流式写入事务：闭合此前尚未提交的用户编辑，后续 `stream_replace`
    /// 累积在同一撤销组里，直到 `commit_stream_edit` 提交或 `rollback_stream_edit` 回滚。
    fn begin_stream_edit(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// 流式事务中的一个局部替换：不单独闭合撤销组，动画期间累计为一步撤销。
    fn stream_replace(
        &mut self,
        start: usize,
        end: usize,
        replacement: &str,
    ) -> Result<(), String> {
        self.apply_source_edit(start, end, replacement)
    }

    /// 提交流式事务：把动画期间的编辑收拢为一步撤销。
    fn commit_stream_edit(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// 取消流式事务：回滚到事务开始前，且不留下撤销记录。
    fn rollback_stream_edit(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// 给刚写入的字节区间加一层短暂的主题色高亮（几秒内淡出）。
    fn highlight_written_range(&mut self, _start: usize, _end: usize) {}
}

/// 测试或独立使用时什么都不做的宿主：只允许在指定目录内读写真实文件。
pub struct FsHost {
    pub cwd: PathBuf,
}

impl FsHost {
    pub fn new(cwd: PathBuf) -> Self {
        Self { cwd }
    }
}

impl HostAccess for FsHost {
    fn read_file(&mut self, path: &Path) -> Result<String, String> {
        std::fs::read_to_string(path).map_err(|e| format!("读取失败 {}：{e}", path.display()))
    }

    fn write_file(&mut self, path: &Path, content: &str) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建目录失败 {}：{e}", parent.display()))?;
        }
        let tmp = path.with_extension("md.acp-tmp");
        std::fs::write(&tmp, content).map_err(|e| format!("写入失败 {}：{e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("写入失败 {}：{e}", path.display())
        })
    }

    fn default_cwd(&mut self) -> PathBuf {
        self.cwd.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(i: usize, kind: &str, source: &str, start: usize) -> BlockInfo {
        BlockInfo {
            block: i,
            id: format!("blk-{i}"),
            kind: kind.to_string(),
            lang: None,
            char_start: start,
            char_end: start + source.chars().count(),
            source_hash: format!("{start:016x}"),
            preview: source.chars().take(120).collect(),
            source: source.to_string(),
        }
    }

    #[test]
    fn envelope_small_document_carries_full_excerpt_selection_and_open_docs() {
        let src = "# 冒泡排序\n正文段落";
        let snapshot = DocumentSnapshot {
            outline: vec![HeadingInfo {
                level: 1,
                title: "冒泡排序".into(),
                line: 1,
                char_offset: 0,
                block: 0,
            }],
            active_block: 1,
            cursor_line: 3,
            cursor_col: 2,
            cursor: CursorInfo {
                block: 1,
                char_offset: 1,
                line: 3,
                col: 2,
            },
            selection: Some(SelectionInfo {
                block: 1,
                start: 0,
                end: 2,
                text: "正文".into(),
            }),
            total_lines: 3,
            total_chars: src.chars().count(),
            block_count: 2,
            revision: 7,
            source_hash: "abcdef0123456789".into(),
            dirty: true,
            has_document: true,
            blocks: vec![
                block(0, "heading", "# 冒泡排序", 0),
                block(1, "paragraph", "正文段落", 6),
            ],
        };
        let docs = vec![
            OpenDocumentInfo {
                id: 11,
                title: "Alpha 笔记".into(),
                path: Some(PathBuf::from("/work/alpha.md")),
                dirty: false,
                revision: 2,
            },
            OpenDocumentInfo {
                id: 12,
                title: "冒泡排序".into(),
                path: Some(PathBuf::from("/work/bubble.md")),
                dirty: true,
                revision: 7,
            },
        ];
        let ctx = EditorContext {
            saved_path: Some(PathBuf::from("/work/bubble.md")),
            has_selection: true,
        };
        let env = AgentContextEnvelope::from_parts(
            &ctx,
            &snapshot,
            &docs,
            Some(12),
            Some(Path::new("/work")),
        );
        let target = env.target_document.as_ref().expect("应有当前目标文档");
        assert_eq!(target.id, Some(12));
        assert_eq!(target.title, "冒泡排序");
        assert_eq!(target.revision, 7);
        assert_eq!(target.source_hash, "abcdef0123456789");
        assert!(target.dirty);
        assert_eq!(target.total_chars, src.chars().count());
        assert_eq!(target.block_count, 2);
        assert_eq!(target.outline, vec!["H1 冒泡排序 [block 0]"]);
        assert_eq!(target.focus.heading.as_deref(), Some("H1 冒泡排序"));
        assert_eq!(target.excerpt, src);
        assert!(!target.excerpt_truncated);
        let sel = target.focus.selection.as_ref().expect("应带选区");
        assert_eq!(sel.text, "正文");
        assert!(!target.focus.selection_truncated);
        assert_eq!(env.open_documents.len(), 2);
        assert!(!env.open_documents[0].target);
        assert!(env.open_documents[1].target);
        assert_eq!(env.open_documents[0].revision, 2);
        assert_eq!(env.open_documents[1].revision, 7);
        assert_eq!(
            env.context_options,
            vec!["current_document", "selection", "open_documents"]
        );
        assert_eq!(env.workspace.root.as_deref(), Some("/work"));
    }

    #[test]
    fn envelope_large_document_crops_to_focused_chapter_and_truncates_selection() {
        let alpha = format!("# 第一章\n\n{}ALPHA_ONLY", "甲".repeat(5000));
        let beta = "# 第二章\n\nBETA_ONLY 代码实现";
        let alpha_block = block(0, "heading", "# 第一章", 0);
        let alpha_body = block(1, "paragraph", &alpha["# 第一章\n\n".len()..], 4);
        let beta_start = alpha.chars().count() + 1;
        let beta_head = block(2, "heading", "# 第二章", beta_start);
        let beta_body = block(3, "paragraph", "BETA_ONLY 代码实现", beta_start + 5);
        let total = alpha.chars().count() + 1 + beta.chars().count();
        let long_sel = "选".repeat(4500);
        let snapshot = DocumentSnapshot {
            outline: vec![
                HeadingInfo {
                    level: 1,
                    title: "第一章".into(),
                    line: 1,
                    char_offset: 0,
                    block: 0,
                },
                HeadingInfo {
                    level: 1,
                    title: "第二章".into(),
                    line: 7,
                    char_offset: beta_start,
                    block: 2,
                },
            ],
            active_block: 3,
            cursor_line: 8,
            cursor_col: 1,
            cursor: CursorInfo {
                block: 3,
                char_offset: 0,
                line: 8,
                col: 1,
            },
            selection: Some(SelectionInfo {
                block: 3,
                start: 0,
                end: 4500,
                text: long_sel,
            }),
            total_lines: 8,
            total_chars: total,
            block_count: 4,
            revision: 9,
            source_hash: "1234567890abcdef".into(),
            dirty: false,
            has_document: true,
            blocks: vec![alpha_block, alpha_body, beta_head, beta_body],
        };
        let ctx = EditorContext::default();
        let env = AgentContextEnvelope::from_parts(&ctx, &snapshot, &[], None, None);
        let target = env.target_document.as_ref().unwrap();
        assert_eq!(target.focus.heading.as_deref(), Some("H1 第二章"));
        assert!(target.excerpt_truncated);
        assert!(target.excerpt.chars().count() <= 4000);
        assert!(target.excerpt.contains("BETA_ONLY"));
        assert!(!target.excerpt.contains("ALPHA_ONLY"));
        let sel = target.focus.selection.as_ref().unwrap();
        assert!(target.focus.selection_truncated);
        assert_eq!(sel.text.chars().count(), 4000);
    }

    #[test]
    fn change_set_target_selector_accepts_number_and_string() {
        let by_num = ChangeSet {
            target_document: Some(serde_json::json!(12)),
            ..Default::default()
        };
        assert_eq!(by_num.target_selector().as_deref(), Some("12"));
        let by_str = ChangeSet {
            target_document: Some(serde_json::json!("  bubble.md ")),
            ..Default::default()
        };
        assert_eq!(by_str.target_selector().as_deref(), Some("bubble.md"));
        let empty = ChangeSet::default();
        assert_eq!(empty.target_selector(), None);
    }
}
