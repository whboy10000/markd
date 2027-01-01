use std::path::PathBuf;

pub mod info;

pub use info::Info;

// Re-export shared feedback wire types used by downstream crates (e.g. xai-grok-pager-render).
pub use markd_ai_chat_proxy_types::feedback_types::FeedbackTerminalInfo;

pub fn session_dir(info: &Info) -> PathBuf {
    markd_ai_config::sessions_cwd_dir(&info.cwd).join(info.id.to_string())
}
