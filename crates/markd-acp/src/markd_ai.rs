//! Markd 自有智能体（`markd-agent`）的 Markd 侧配置与凭据存储。
//!
//! 设计见 `grok-build-main/docs/MARKD_AGENT_DESIGN.md` §6.2 / §6.3 / §7：
//! - 用户面配置（provider 协议 / base_url / 模型 / 上下文 / 联网搜索）存在
//!   `~/.markd/agent/markd_ai_settings.json`，并同时生成 `~/.markd/agent/config.toml`；
//! - API Key 不进 `config.toml`，也不进 acp 配置 JSON：保存在 `markd-auth` 的本机加密文件
//!   `~/.markd/agent/api_key.enc`（macOS，不弹系统钥匙串）；拉起 `markd-agent` 时再由
//!   `runtime` 以 `env_key` 环境变量注入子进程；
//! - 内置 ACP 配置只有 `markd-ai` 一个智能体，供 MarkdAI 标签页内的 `AcpPanel` 使用。

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Markd 自有智能体的 ACP agent id（内置、不可删除）。
pub const MARKD_AI_AGENT_ID: &str = "markd-ai";
/// 固定模型条目 key（`[model.markd-main]`）与 `[models].default`。
const MODEL_SLUG: &str = "markd-main";
/// `api_key` 加密文件里的 identifier 标记。
const KEY_IDENTIFIER: &str = "markd-ai";

/// MarkdAI 设置（Markd 侧唯一真源，保存时同步生成 agent 的 `config.toml`）。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MarkdAiSettings {
    /// 预设 id：`kimi` / `openai` / `anthropic` / `deepseek` / `custom`。
    pub preset: String,
    /// 协议：`openai-chat` | `openai-responses` | `anthropic-messages`。
    pub protocol: String,
    pub base_url: String,
    /// 注入 API Key 的环境变量名。
    pub env_key: String,
    pub model: String,
    pub context_window: u32,
    pub max_completion_tokens: u32,
    /// 是否启用 provider 原生联网搜索（hosted web_search）。
    pub web_search: bool,
}

impl Default for MarkdAiSettings {
    fn default() -> Self {
        Self {
            preset: "kimi".to_string(),
            protocol: "openai-responses".to_string(),
            base_url: "https://api.moonshot.cn/v1".to_string(),
            env_key: "KIMI_API_KEY".to_string(),
            model: "kimi-k3.2-flash".to_string(),
            context_window: 256_000,
            max_completion_tokens: 4096,
            web_search: true,
        }
    }
}

/// 可选 Provider 预设：`(id, 显示名, 默认设置)`。
pub fn provider_presets() -> Vec<(&'static str, &'static str, MarkdAiSettings)> {
    let base = |preset: &str,
                protocol: &str,
                base_url: &str,
                env_key: &str,
                model: &str,
                ctx: u32,
                max_out: u32,
                web: bool| MarkdAiSettings {
        preset: preset.to_string(),
        protocol: protocol.to_string(),
        base_url: base_url.to_string(),
        env_key: env_key.to_string(),
        model: model.to_string(),
        context_window: ctx,
        max_completion_tokens: max_out,
        web_search: web,
    };
    vec![
        (
            "kimi",
            "Kimi（月之暗面）",
            base(
                "kimi",
                "openai-responses",
                "https://api.moonshot.cn/v1",
                "KIMI_API_KEY",
                "kimi-k3.2-flash",
                256_000,
                4096,
                true,
            ),
        ),
        (
            "openai",
            "OpenAI",
            base(
                "openai",
                "openai-responses",
                "https://api.openai.com/v1",
                "OPENAI_API_KEY",
                "gpt-5.2",
                400_000,
                16384,
                true,
            ),
        ),
        (
            "anthropic",
            "Anthropic Claude",
            base(
                "anthropic",
                "anthropic-messages",
                "https://api.anthropic.com/v1",
                "ANTHROPIC_API_KEY",
                "claude-sonnet-4-6",
                200_000,
                16384,
                false,
            ),
        ),
        (
            "deepseek",
            "DeepSeek",
            base(
                "deepseek",
                "openai-chat",
                "https://api.deepseek.com/v1",
                "DEEPSEEK_API_KEY",
                "deepseek-chat",
                128_000,
                8192,
                false,
            ),
        ),
        (
            "custom",
            "自定义（OpenAI / Anthropic 兼容）",
            base(
                "custom",
                "openai-chat",
                "",
                "MARKD_AI_COMPAT_KEY",
                "",
                128_000,
                4096,
                false,
            ),
        ),
    ]
}

/// 切换预设：保留用户已填的 API Key（Key 单独存放），覆盖协议 / 地址 / 模型等字段。
pub fn apply_preset(settings: &mut MarkdAiSettings, preset: &str) {
    if let Some((_, _, defaults)) = provider_presets()
        .into_iter()
        .find(|(id, _, _)| *id == preset)
    {
        *settings = defaults;
    }
}

/// 协议显示名与取值列表。
pub const PROTOCOLS: &[(&str, &str)] = &[
    ("openai-responses", "OpenAI Responses"),
    ("openai-chat", "OpenAI Chat Completions"),
    ("anthropic-messages", "Anthropic Messages"),
];

/// Markd 的 MarkdAI 数据目录：`~/.markd/agent`。
pub fn home_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".markd").join("agent")
}

pub fn settings_json_path() -> PathBuf {
    home_dir().join("markd_ai_settings.json")
}

pub fn config_toml_path() -> PathBuf {
    home_dir().join("config.toml")
}

pub fn acp_config_path() -> PathBuf {
    home_dir().join("acp").join("config.json")
}

pub fn acp_sessions_dir() -> PathBuf {
    home_dir().join("acp").join("sessions")
}

fn key_store_file() -> PathBuf {
    home_dir().join("api_key.json")
}

impl MarkdAiSettings {
    /// 从 `markd_ai_settings.json` 读取；不存在/损坏时回退默认（Kimi 预设）。
    pub fn load() -> Self {
        std::fs::read_to_string(settings_json_path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// 写入 settings JSON + 生成 agent 的 `config.toml`（不含明文 Key）。
    pub fn save_files(&self) -> Result<(), String> {
        let dir = home_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建目录失败：{e}"))?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(settings_json_path(), json).map_err(|e| format!("写入设置失败：{e}"))?;
        std::fs::write(config_toml_path(), self.render_config_toml())
            .map_err(|e| format!("写入 agent 配置失败：{e}"))?;
        Ok(())
    }

    /// 生成 `markd-agent` 使用的 `config.toml`。
    pub fn render_config_toml(&self) -> String {
        // 三种协议都支持 provider 原生 hosted 联网搜索：
        // - openai-responses: `web_search` hosted tool + backend tool events
        // - anthropic-messages: `web_search_20250305` + server_tool_use/web_search_tool_result 回放
        // - openai-chat: `web_search_options` + url_citation annotations
        let web_hosted_ok = self.web_search;
        let mut out = String::new();
        out.push_str("# 由 MarkdAI 设置页自动生成，请勿手动写入明文 API Key。\n");
        out.push_str("# API Key 保存在 Markd 本机加密凭据库，启动时以环境变量注入。\n\n");
        out.push_str("[models]\n");
        out.push_str(&format!("default = \"{}\"\n\n", MODEL_SLUG));
        out.push_str("[model_providers.markd]\n");
        out.push_str(&format!("protocol = \"{}\"\n", toml_escape(&self.protocol)));
        out.push_str(&format!("base_url = \"{}\"\n", toml_escape(&self.base_url)));
        out.push_str(&format!("env_key = \"{}\"\n\n", toml_escape(&self.env_key)));
        out.push_str(&format!("[model.{}]\n", MODEL_SLUG));
        out.push_str("model_provider = \"markd\"\n");
        out.push_str(&format!("model = \"{}\"\n", toml_escape(&self.model)));
        out.push_str(&format!("name = \"{}\"\n", toml_escape(&self.model)));
        out.push_str(&format!("context_window = {}\n", self.context_window.max(1024)));
        out.push_str(&format!(
            "max_completion_tokens = {}\n",
            self.max_completion_tokens.max(256)
        ));
        out.push_str(&format!(
            "supports_backend_search = {}\n",
            if web_hosted_ok { "true" } else { "false" }
        ));
        // 关闭 xAI 遥测 / 托管配置 / 远端公告与 xAI 专属媒体生成，保证智能体完全由本地配置驱动。
        out.push_str("\n[features]\ntelemetry = false\nmanaged_config = false\nimage_gen = false\nvideo_gen = false\n");
        out
    }
}

fn toml_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// 读取保存的 API Key（macOS 走本机加密文件；其它平台 0600 JSON 文件）。
pub fn load_api_key() -> String {
    markd_auth::RememberStore::secure(key_store_file())
        .load()
        .filter(|login| login.identifier == KEY_IDENTIFIER)
        .map(|login| login.password)
        .unwrap_or_default()
}

/// 保存 API Key；空字符串等价于清空。
pub fn save_api_key(key: &str) -> Result<(), String> {
    let store = markd_auth::RememberStore::secure(key_store_file());
    let key = key.trim();
    if key.is_empty() {
        store.clear();
        return Ok(());
    }
    store.save(&markd_auth::RememberedLogin {
        identifier: KEY_IDENTIFIER.to_string(),
        password: key.to_string(),
    })
}

/// `markd-agent` 的可执行路径：优先环境变量 `MARKD_AGENT_BIN`，其次应用包资源目录 / 同目录 /
/// `~/.markd/agent/bin`，最后回落到 PATH 里的 `markd-agent`。
pub fn resolve_agent_command() -> String {
    if let Ok(p) = std::env::var("MARKD_AGENT_BIN") {
        let p = p.trim();
        if !p.is_empty() {
            return p.to_string();
        }
    }
    let exe_name = if cfg!(windows) {
        "markd-agent.exe"
    } else {
        "markd-agent"
    };
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(exe_name));
            // Windows 安装包 / Linux tar.gz：<exe_dir>/agent/markd-agent
            candidates.push(dir.join("agent").join(exe_name));
            // macOS .app/Contents/MacOS/markd → .app/Contents/Resources/agent/markd-agent
            if let Some(contents) = dir.parent() {
                candidates.push(contents.join("Resources").join("agent").join(exe_name));
                if let Some(resources) = contents.parent() {
                    candidates.push(resources.join("Resources").join("agent").join(exe_name));
                }
            }
        }
    }
    // Linux 系统包：/usr/lib/markd/agent/markd-agent、/usr/local/lib/markd/agent/markd-agent
    candidates.push(PathBuf::from("/usr/lib/markd/agent").join(exe_name));
    candidates.push(PathBuf::from("/usr/local/lib/markd/agent").join(exe_name));
    candidates.push(home_dir().join("bin").join(exe_name));
    for c in candidates {
        if c.is_file() {
            return c.to_string_lossy().into_owned();
        }
    }
    "markd-agent".to_string()
}

/// MarkdAI 内置 ACP 智能体条目（命令每次动态解析，避免安装包升级后路径失效）。
pub fn markd_ai_agent_config() -> crate::AgentConfig {
    let mut env = std::collections::BTreeMap::new();
    env.insert(
        "GROK_HOME".to_string(),
        home_dir().to_string_lossy().into_owned(),
    );
    env.insert(
        "MARKD_AI_HOME".to_string(),
        home_dir().to_string_lossy().into_owned(),
    );
    env.insert("MARKD_AGENT_LOG".to_string(), "warn".to_string());
    crate::AgentConfig {
        id: MARKD_AI_AGENT_ID.to_string(),
        name: "MarkdAI".to_string(),
        command: resolve_agent_command(),
        args: Vec::new(),
        env,
        default_cwd: None,
        enabled: true,
        permission_mode: None,
    }
}

/// 构造只含 MarkdAI 的内置 ACP 配置（供 MarkdAI 标签页的 AcpPanel 使用）。
pub fn markd_ai_acp_config() -> crate::AcpConfig {
    let mut cfg = crate::AcpConfig::default();
    cfg.markd_ai_only = true;
    cfg.agents = vec![markd_ai_agent_config()];
    cfg.last_agent_id = Some(MARKD_AI_AGENT_ID.to_string());
    cfg.default_agent_id = Some(MARKD_AI_AGENT_ID.to_string());
    // 默认不自动连接，由用户点击或页面进入后连接；权限沿用 Ask。
    cfg.auto_connect = false;
    cfg
}

/// 首次使用准备：写默认 settings / config.toml / 仅含 MarkdAI 的 acp 配置。
pub fn ensure_initialized() {
    let settings_path = settings_json_path();
    if !settings_path.exists() {
        let _ = MarkdAiSettings::default().save_files();
    } else if !config_toml_path().exists() {
        let _ = MarkdAiSettings::load().save_files();
    }
    let acp_path = acp_config_path();
    let need_write = match std::fs::read_to_string(&acp_path) {
        Ok(text) => serde_json::from_str::<crate::AcpConfig>(&text)
            .map(|c| {
                !c.markd_ai_only
                    || c.agents.len() != 1
                    || c.agents.first().map(|a| a.id.as_str()) != Some(MARKD_AI_AGENT_ID)
                    || c.agents.first().map(|a| a.command.clone())
                        != Some(resolve_agent_command())
            })
            .unwrap_or(true),
        Err(_) => true,
    };
    if need_write {
        let _ = markd_ai_acp_config().save(&acp_path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_toml_enables_hosted_search_for_all_protocols_and_disables_xai_features() {
        for (protocol, _) in PROTOCOLS {
            let settings = MarkdAiSettings {
                protocol: protocol.to_string(),
                web_search: true,
                ..MarkdAiSettings::default()
            };
            let toml = settings.render_config_toml();
            assert!(
                toml.contains("supports_backend_search = true"),
                "protocol {protocol} should enable hosted web search: {toml}"
            );
            assert!(toml.contains("[features]"));
            assert!(toml.contains("telemetry = false"));
            assert!(toml.contains("managed_config = false"));
            // 关闭联网搜索时不声明 hosted 搜索能力
            let off = MarkdAiSettings {
                protocol: protocol.to_string(),
                web_search: false,
                ..MarkdAiSettings::default()
            };
            assert!(off.render_config_toml().contains("supports_backend_search = false"));
        }
    }
}
