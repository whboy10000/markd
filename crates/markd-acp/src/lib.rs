//! Markd 的 ACP 客户端核心：纯协议/运行时，不依赖 egui。
//!
//! 结构：
//! - [`types`]：配置、命令、事件与面向 UI 的 DTO；
//! - [`runtime`]：后台线程 + tokio current_thread + ACP SDK 连接；
//! - [`paths`]：会话工作区路径校验、文件 URI 与行切片；
//! - [`transcript`]：`~/.markd/acp/sessions/*.jsonl` 会话记录。
//!
//! UI 侧（`markd-ui-acp`）只通过 [`AcpRuntime`]、[`AcpHandle`] 与 [`types`] 交互。

pub mod agent_test;
pub mod audit;
pub mod cloud_completion;
mod convert;
pub mod local_completion;
pub mod markd_ai;
pub mod mcp_probe;
pub mod paths;
pub mod registry;
mod registry_icons;
mod runtime;
pub mod transcript;
pub mod types;

pub use agent_test::{AgentTestReport, test_agent};
pub use markd_ai::MarkdAiSettings;
pub use runtime::{AcpHandle, AcpRuntime};
pub use transcript::TranscriptWriter;
pub use types::{
    AcpCommand, AcpConfig, AcpEvent, AcpUpdate, AgentConfig, AuthMethodInfo, ConnectionState,
    HostReply, HostRequest, McpServerSpec, PermissionMode, PermissionOptionInfo, PlanItem,
    SessionConfigKindInfo, SessionConfigOptionInfo, SessionConfigSelectOptionInfo,
    SessionConfigValue, ToolCallInfo, default_config_path, default_sessions_dir,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_contains_opencode_and_roundtrips() {
        let dir = std::env::temp_dir().join(format!("markd-acp-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("config.json");
        let mut cfg = AcpConfig::load(&path);
        assert_eq!(cfg.agents.len(), 4);
        assert_eq!(cfg.agents[0].id, "opencode");
        assert_eq!(cfg.agents[0].args, vec!["acp".to_string()]);
        assert_eq!(cfg.agents[1].id, "copilot");
        assert_eq!(cfg.agents[1].command, "copilot");
        assert_eq!(cfg.agents[1].args, vec!["--acp".to_string()]);
        assert_eq!(cfg.agents[2].id, "codebuddy");
        assert_eq!(cfg.agents[2].command, "codebuddy");
        assert_eq!(cfg.agents[2].args, vec!["--acp".to_string()]);
        assert_eq!(cfg.agents[3].id, "qoder");
        assert_eq!(cfg.agents[3].command, "qoderclicn");
        assert_eq!(cfg.agents[3].args, vec!["--acp".to_string()]);
        assert_eq!(cfg.default_agent_id().as_deref(), Some("codebuddy"));
        cfg.last_agent_id = None;
        cfg.save(&path).unwrap();
        let loaded = AcpConfig::load(&path);
        assert_eq!(loaded.default_agent_id().as_deref(), Some("codebuddy"));
        assert!(loaded.agent("opencode").is_some());
        assert!(loaded.agent("copilot").is_some());
        assert!(loaded.agent("codebuddy").is_some());
        assert!(loaded.agent("qoder").is_some());
        assert!(loaded.agent("missing").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preferences_roundtrip_and_drive_default_agent_and_permissions() {
        let dir = std::env::temp_dir().join(format!("markd-acp-prefs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("config.json");
        let mut cfg = AcpConfig::default();
        cfg.default_agent_id = Some("codebuddy".to_string());
        cfg.permission_mode = PermissionMode::FullAccess;
        cfg.agents[0].permission_mode = Some(PermissionMode::AutoApprove);
        cfg.agents[0].enabled = false;
        cfg.save(&path).unwrap();
        let loaded = AcpConfig::load(&path);
        assert_eq!(loaded.default_agent_id().as_deref(), Some("codebuddy"));
        assert_eq!(loaded.permission_mode, PermissionMode::FullAccess);
        assert_eq!(
            loaded.agents[0].permission_mode,
            Some(PermissionMode::AutoApprove)
        );
        assert!(!loaded.agents[0].enabled);
        // 默认智能体被禁用后回落到上次使用或第一个启用的。
        let mut fallback = loaded.clone();
        fallback
            .agents
            .iter_mut()
            .find(|a| a.id == "codebuddy")
            .unwrap()
            .enabled = false;
        assert_ne!(fallback.default_agent_id().as_deref(), Some("codebuddy"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn completion_agent_prefers_custom_then_codebuddy_then_fallback() {
        let mut cfg = AcpConfig::default();
        // 默认走 CodeBuddy（国内响应更快）。
        assert_eq!(cfg.completion_agent_id().as_deref(), Some("codebuddy"));
        // 用户自定义续写模型后按自定义走。
        cfg.completion_agent_id = Some("qoder".into());
        assert_eq!(cfg.completion_agent_id().as_deref(), Some("qoder"));
        // 自定义的智能体被禁用时自动回落到 CodeBuddy。
        cfg.agents
            .iter_mut()
            .find(|a| a.id == "qoder")
            .unwrap()
            .enabled = false;
        assert_eq!(cfg.completion_agent_id().as_deref(), Some("codebuddy"));
        // CodeBuddy 也被禁用时回落到默认智能体。
        cfg.agents
            .iter_mut()
            .find(|a| a.id == "codebuddy")
            .unwrap()
            .enabled = false;
        assert_eq!(cfg.completion_agent_id().as_deref(), Some("opencode"));
    }

    #[test]
    fn broken_config_falls_back_to_default() {
        let dir = std::env::temp_dir().join(format!("markd-acp-broken-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, "{ not json").unwrap();
        let cfg = AcpConfig::load(&path);
        assert_eq!(cfg.agents[0].id, "opencode");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 没有运行中的 Agent 时发送命令不会 panic，错误以事件形式返回。
    #[test]
    fn spawn_runtime_reports_command_on_disconnected_agent() {
        let runtime = AcpRuntime::spawn();
        assert!(runtime.handle().new_session(std::env::temp_dir()));
        let mut saw_error = false;
        for _ in 0..50 {
            for event in runtime.drain_events() {
                if matches!(event, AcpEvent::Error { .. }) {
                    saw_error = true;
                }
            }
            if saw_error {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(saw_error, "未连接时应返回 Error 事件");
    }
}
