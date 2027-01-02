//! Extension methods injected into the agent by the host, named as the agent matches them.

#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::EnumIter)]
pub(crate) enum InternalMethod {
    AuthCleared,
    EvictSessions,
    ReloadAllMcpServers,
    ReloadModels,
    ReloadModelsCache,
    ReloadProjectMcpServers,
    ReloadSkills,
    ReloadWorkflows,
}

impl InternalMethod {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::AuthCleared => "x.ai/internal/auth_cleared",
            Self::EvictSessions => "x.ai/internal/evict_sessions",
            Self::ReloadAllMcpServers => "x.ai/internal/reload_all_mcp_servers",
            Self::ReloadModels => "x.ai/internal/reload_models",
            Self::ReloadModelsCache => "x.ai/internal/reload_models_cache",
            Self::ReloadProjectMcpServers => "x.ai/internal/reload_project_mcp_servers",
            Self::ReloadSkills => "x.ai/internal/reload_skills",
            Self::ReloadWorkflows => "x.ai/internal/reload_workflows",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<Self> {
        use strum::IntoEnumIterator;

        Self::iter().find(|method| method.name() == name)
    }

    /// The decoder routes a custom method to `ext_method` or `ext_notification` only when it carries the `_` prefix, and rejects the bare name.
    fn wire_name(self) -> String {
        format!("_{}", self.name())
    }
}

/// Not newline-terminated: the `acp_tx` forwarding loop appends the terminator.
#[allow(dead_code)]
pub(crate) fn internal_notification(method: InternalMethod, params: serde_json::Value) -> String {
    serde_json::json!({
        "jsonrpc": "2.0",
        "method": method.wire_name(),
        "params": params,
    })
    .to_string()
}

/// Newline-terminated for direct injection.
#[allow(dead_code)]
pub(crate) fn internal_request_line(
    id: &str,
    method: InternalMethod,
    params: serde_json::Value,
) -> String {
    let msg = serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method.wire_name(),
        "params": params,
    });
    format!("{msg}\n")
}
