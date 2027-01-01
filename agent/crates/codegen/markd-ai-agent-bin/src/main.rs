//! Markd 自有智能体入口：以 ACP（Agent Client Protocol）stdio 服务端模式运行。
//!
//! 由 Markd 的 ACP 客户端以子进程方式拉起，消息走 stdin/stdout，日志走 stderr。
//! 旧的 xAI 富文本终端（pager/TUI）已全部移除，本二进制只保留 Agent 运行时。

use clap::Parser;
use std::path::PathBuf;
use markd_ai_shell::agent::app::run_stdio_agent;
use markd_ai_shell::agent::config::{Config, RuntimeResolutionContext};

#[derive(Debug, Parser)]
#[command(name = "markd-agent", version = markd_ai_version::VERSION, about = "Markd 自有智能体（ACP stdio 服务端）")]
struct Cli {
    /// 工作目录（默认当前目录）
    #[arg(long)]
    cwd: Option<PathBuf>,
    /// 关闭联网搜索（等价 [web_search] mode = "off"）
    #[arg(long)]
    disable_web_search: bool,
}

fn init_tracing() {
    use tracing_subscriber::{EnvFilter, fmt};
    let filter = EnvFilter::try_from_env("MARKD_AGENT_LOG")
        .or_else(|_| EnvFilter::try_from_default_env())
        .unwrap_or_else(|_| EnvFilter::new("warn"));
    let _ = fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_env_filter(filter)
        .try_init();
}

/// 数据目录：优先 `GROK_HOME`（兼容既有约定），其次 `MARKD_AI_HOME`，否则 `~/.markd/agent`。
fn prepare_home() {
    if std::env::var_os("GROK_HOME").map_or(true, |v| v.is_empty()) {
        if let Ok(markd_home) = std::env::var("MARKD_AI_HOME") {
            if !markd_home.is_empty() {
                unsafe { std::env::set_var("GROK_HOME", markd_home) };
                return;
            }
        }
        if let Some(home) = std::env::home_dir() {
            let dir = home.join(".markd").join("agent");
            let _ = std::fs::create_dir_all(&dir);
            unsafe { std::env::set_var("GROK_HOME", dir) };
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();
    let cli = Cli::parse();
    prepare_home();
    if let Some(cwd) = &cli.cwd {
        std::env::set_current_dir(cwd)?;
    }

    let raw = markd_ai_shell::config::load_effective_config()
        .map_err(|e| anyhow::anyhow!("读取配置失败: {e}"))?;
    let mut config = Config::new_from_toml_cfg(&raw).map_err(|e| anyhow::anyhow!(e))?;
    // P4 清理：Markd 内置智能体不向 xAI 发送遥测、不拉取 xAI 托管配置，也不启用需要 xAI 后端的图像/视频生成。
    config.features.telemetry = Some(markd_ai_shell::agent::config::TelemetryMode::Disabled);
    config.features.managed_config = Some(false);
    config.features.image_gen = Some(false);
    config.features.video_gen = Some(false);
    config.resolve_runtime_fields(&RuntimeResolutionContext {
        raw_config: &raw,
        remote_settings: None,
        is_headless: true,
        cli_subagents: None,
        cli_web_search_model: None,
        cli_session_summary_model: None,
        memory_enabled_override: None,
        disable_web_search: cli.disable_web_search,
        todo_gate: false,
        laziness_debug_log: None,
        storage_mode: None,
    });

    run_stdio_agent(&config, None, config.memory_config.clone()).await?;
    Ok(())
}
