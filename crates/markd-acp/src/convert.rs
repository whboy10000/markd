//! SDK schema 类型 -> 对外 DTO 的转换。

use crate::types::{
    AcpUpdate, AuthMethodInfo, PermissionOptionInfo, PlanItem, SessionConfigKindInfo,
    SessionConfigOptionInfo, SessionConfigSelectOptionInfo, ToolCallInfo,
};
use agent_client_protocol::schema::v1::{
    AuthMethod, ContentBlock, PermissionOption, PermissionOptionKind, SessionConfigKind,
    SessionConfigOption, SessionConfigOptionCategory, SessionConfigSelectOptions, SessionUpdate,
    ToolCall, ToolCallContent, ToolCallStatus, ToolCallUpdate, ToolKind,
};


fn config_category_str(category: Option<&SessionConfigOptionCategory>) -> Option<String> {
    category.map(|c| match c {
        SessionConfigOptionCategory::Mode => "mode".to_string(),
        SessionConfigOptionCategory::Model => "model".to_string(),
        SessionConfigOptionCategory::ModelConfig => "model_config".to_string(),
        SessionConfigOptionCategory::ThoughtLevel => "thought_level".to_string(),
        SessionConfigOptionCategory::Other(s) => s.clone(),
        _ => "other".to_string(),
    })
}

pub(crate) fn session_config_options_to_info(
    options: &[SessionConfigOption],
) -> Vec<SessionConfigOptionInfo> {
    options
        .iter()
        .map(|opt| SessionConfigOptionInfo {
            id: opt.id.0.to_string(),
            name: opt.name.clone(),
            description: opt.description.clone(),
            category: config_category_str(opt.category.as_ref()),
            kind: match &opt.kind {
                SessionConfigKind::Select(select) => {
                    let options = match &select.options {
                        SessionConfigSelectOptions::Ungrouped(items) => items
                            .iter()
                            .map(|o| SessionConfigSelectOptionInfo {
                                value: o.value.0.to_string(),
                                name: o.name.clone(),
                                description: o.description.clone(),
                            })
                            .collect(),
                        SessionConfigSelectOptions::Grouped(groups) => {
                            let mut items = Vec::new();
                            for group in groups {
                                for o in &group.options {
                                    items.push(SessionConfigSelectOptionInfo {
                                        value: o.value.0.to_string(),
                                        name: format!("{} / {}", group.name, o.name),
                                        description: o.description.clone(),
                                    });
                                }
                            }
                            items
                        }
                        _ => Vec::new(),
                    };
                    SessionConfigKindInfo::Select {
                        current_value: select.current_value.0.to_string(),
                        options,
                    }
                }
                SessionConfigKind::Boolean(boolean) => SessionConfigKindInfo::Boolean {
                    current_value: boolean.current_value,
                },
                _ => SessionConfigKindInfo::Select {
                    current_value: String::new(),
                    options: Vec::new(),
                },
            },
        })
        .collect()
}

pub(crate) fn auth_method_info(method: &AuthMethod) -> AuthMethodInfo {
    AuthMethodInfo {
        id: method.id().0.to_string(),
        name: method.name().to_string(),
        description: method.description().map(str::to_string),
        terminal: matches!(method, AuthMethod::Terminal(_)),
    }
}

pub(crate) fn content_block_text(block: &ContentBlock) -> String {
    match block {
        ContentBlock::Text(t) => t.text.clone(),
        ContentBlock::ResourceLink(link) => {
            let title = link.title.as_deref().unwrap_or(&link.name);
            format!("[{}]({})", title, link.uri)
        }
        ContentBlock::Resource(_) => "[嵌入资源]".to_string(),
        ContentBlock::Image(_) => "[图片]".to_string(),
        ContentBlock::Audio(_) => "[音频]".to_string(),
        _ => "[内容]".to_string(),
    }
}

fn tool_kind_str(kind: ToolKind) -> String {
    match kind {
        ToolKind::Read => "read",
        ToolKind::Edit => "edit",
        ToolKind::Delete => "delete",
        ToolKind::Move => "move",
        ToolKind::Search => "search",
        ToolKind::Execute => "execute",
        ToolKind::Think => "think",
        ToolKind::Fetch => "fetch",
        ToolKind::SwitchMode => "switch_mode",
        _ => "other",
    }
    .to_string()
}

fn tool_status_str(status: ToolCallStatus) -> String {
    match status {
        ToolCallStatus::Pending => "pending",
        ToolCallStatus::InProgress => "in_progress",
        ToolCallStatus::Completed => "completed",
        ToolCallStatus::Failed => "failed",
        _ => "pending",
    }
    .to_string()
}

fn tool_content_lines(content: &[ToolCallContent]) -> Vec<String> {
    content
        .iter()
        .map(|c| match c {
            ToolCallContent::Content(inner) => content_block_text(&inner.content),
            ToolCallContent::Diff(diff) => {
                let mut s = format!("修改文件：{}", diff.path.display());
                if let Some(old) = &diff.old_text {
                    s.push_str(&format!("\n--- 原内容 ---\n{old}"));
                }
                s.push_str(&format!("\n+++ 新内容 +++\n{}", diff.new_text));
                s
            }
            ToolCallContent::Terminal(term) => format!("[终端 {}]", term.terminal_id.0),
            _ => "[其他内容]".to_string(),
        })
        .collect()
}

fn json_to_string(value: &serde_json::Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

pub(crate) fn tool_call_info(call: &ToolCall) -> ToolCallInfo {
    ToolCallInfo {
        id: call.tool_call_id.0.to_string(),
        title: call.title.clone(),
        kind: tool_kind_str(call.kind),
        status: tool_status_str(call.status),
        content: tool_content_lines(&call.content),
        raw_input: call.raw_input.as_ref().map(json_to_string),
        raw_output: call.raw_output.as_ref().map(json_to_string),
    }
}

pub(crate) fn tool_call_update_info(call: &ToolCallUpdate) -> (String, Option<String>, Option<String>, Option<String>, Option<Vec<String>>, Option<String>, Option<String>) {
    let f = &call.fields;
    (
        call.tool_call_id.0.to_string(),
        f.title.clone(),
        f.kind.map(tool_kind_str),
        f.status.map(tool_status_str),
        f.content.as_ref().map(|c| tool_content_lines(c)),
        f.raw_input.as_ref().map(json_to_string),
        f.raw_output.as_ref().map(json_to_string),
    )
}

pub(crate) fn tool_call_update_to_info(call: &ToolCallUpdate) -> ToolCallInfo {
    let f = &call.fields;
    ToolCallInfo {
        id: call.tool_call_id.0.to_string(),
        title: f
            .title
            .clone()
            .unwrap_or_else(|| "工具调用".to_string()),
        kind: f.kind.map(tool_kind_str).unwrap_or_else(|| "other".to_string()),
        status: f
            .status
            .map(tool_status_str)
            .unwrap_or_else(|| "pending".to_string()),
        content: f
            .content
            .as_ref()
            .map(|c| tool_content_lines(c))
            .unwrap_or_default(),
        raw_input: f.raw_input.as_ref().map(json_to_string),
        raw_output: f.raw_output.as_ref().map(json_to_string),
    }
}

pub(crate) fn stop_reason_str(reason: &agent_client_protocol::schema::v1::StopReason) -> String {
    use agent_client_protocol::schema::v1::StopReason;
    match reason {
        StopReason::EndTurn => "end_turn",
        StopReason::MaxTokens => "max_tokens",
        StopReason::MaxTurnRequests => "max_turn_requests",
        StopReason::Refusal => "refusal",
        StopReason::Cancelled => "cancelled",
        _ => "other",
    }
    .to_string()
}

pub(crate) fn permission_option_info(option: &PermissionOption) -> PermissionOptionInfo {
    PermissionOptionInfo {
        option_id: option.option_id.0.to_string(),
        name: option.name.clone(),
        kind: match option.kind {
            PermissionOptionKind::AllowOnce => "allow_once",
            PermissionOptionKind::AllowAlways => "allow_always",
            PermissionOptionKind::RejectOnce => "reject_once",
            PermissionOptionKind::RejectAlways => "reject_always",
            _ => "reject_once",
        }
        .to_string(),
    }
}

pub(crate) fn session_update_to_acp(update: SessionUpdate) -> AcpUpdate {
    match update {
        SessionUpdate::UserMessageChunk(chunk) => {
            AcpUpdate::UserMessage(content_block_text(&chunk.content))
        }
        SessionUpdate::AgentMessageChunk(chunk) => {
            AcpUpdate::AgentMessage(content_block_text(&chunk.content))
        }
        SessionUpdate::AgentThoughtChunk(chunk) => {
            AcpUpdate::AgentThought(content_block_text(&chunk.content))
        }
        SessionUpdate::ToolCall(call) => AcpUpdate::ToolCall(tool_call_info(&call)),
        SessionUpdate::ToolCallUpdate(call) => {
            let (id, title, kind, status, content, raw_input, raw_output) =
                tool_call_update_info(&call);
            AcpUpdate::ToolCallUpdate {
                id,
                title,
                kind,
                status,
                content,
                raw_input,
                raw_output,
            }
        }
        SessionUpdate::Plan(plan) => AcpUpdate::Plan(
            plan.entries
                .iter()
                .map(|e| PlanItem {
                    content: e.content.clone(),
                    priority: format!("{:?}", e.priority).to_lowercase(),
                    status: format!("{:?}", e.status).to_lowercase(),
                })
                .collect(),
        ),
        SessionUpdate::AvailableCommandsUpdate(update) => AcpUpdate::AvailableCommands(
            update
                .available_commands
                .iter()
                .map(|c| c.name.clone())
                .collect(),
        ),
        SessionUpdate::CurrentModeUpdate(update) => {
            AcpUpdate::CurrentMode(update.current_mode_id.0.to_string())
        }
        SessionUpdate::ConfigOptionUpdate(update) => {
            AcpUpdate::ConfigOptionsUpdated(session_config_options_to_info(&update.config_options))
        }
        SessionUpdate::SessionInfoUpdate(update) => AcpUpdate::SessionInfo(
            update
                .title
                .value()
                .cloned()
                .unwrap_or_default(),
        ),
        SessionUpdate::UsageUpdate(usage) => {
            AcpUpdate::Usage(format!("{}/{} tokens", usage.used, usage.size))
        }
        other => AcpUpdate::Other(format!("{other:?}")),
    }
}