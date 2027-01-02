//! Markd 的 ACP Agent 右侧面板（egui 组件）。
//!
//! 外壳实现 [`HostAccess`] 后调用 [`AcpPanel::show`] 即可；面板负责连接/配置
//! ACP Agent、会话与流式时间线、权限确认以及把文件读写请求转发给宿主。
//! [`bridge`] 额外提供本机 MCP 桥，让任意支持 MCP 的 Agent 直接把 Markdown
//! 写入当前编辑器。
#![recursion_limit = "512"]

pub mod bridge;
pub mod capabilities;
mod edit;
pub mod host;
mod panel;

pub use host::{
    AgentContextEnvelope, AgentFocus, AgentOpenDocument, AgentTargetDocument,
    AgentWorkspaceContext, BlockInfo, ChangeMode, ChangeOp, ChangePreview, ChangeResult, ChangeSet,
    ChangeSummary, ComponentRequest, CursorInfo, DocumentChangeSet, DocumentSnapshot,
    EditorContext, FsHost, HOST_PROTOCOL_VERSION, HeadingInfo, HostAccess, HostCapabilities,
    HostFeatures, OpenDocumentInfo, RevealResult, SelectionInfo, WorkspaceChangeItemResult,
    WorkspaceChangeResult, WorkspaceChangeSet, WorkspaceIndexInfo, WorkspaceInfo, WorkspacePreview,
    WorkspacePreviewItem, WorkspaceRecentFile, WorkspaceSearchHit, WorkspaceSearchResult,
    WorkspaceSummary, WorkspaceUndoResult, WorkspaceUndoSkip, WriteTarget, revision_conflict_error,
};
pub use panel::{
    AcpPanel, AgentShellEvent, ProposalDiffKind, ProposalDiffLine, ProposalItem, ProposalStatus,
    ShellEntry, ShowOutcome, TaskOverview,
};
