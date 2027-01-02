//! Minimal conversation/workspace shapes kept for the unified session list types.

#[derive(Debug, Clone, Default)]
pub struct Conversation {
    pub conversation_id: String,
    pub title: String,
    pub create_time: Option<String>,
    pub modify_time: Option<String>,
    pub starred: bool,
    pub workspaces: Vec<Workspace>,
}

#[derive(Debug, Clone, Default)]
pub struct Workspace {
    pub workspace_id: String,
}
