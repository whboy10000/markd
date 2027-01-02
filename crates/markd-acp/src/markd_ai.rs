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
    /// 写作与审阅偏好（P1）。
    pub review: ReviewSettings,
    /// 终端 / Shell 执行策略（P1）。
    pub shell: ShellSettings,
    /// 文档技能设置（P1）。
    pub skills: SkillSettings,
    /// 显式记忆设置（P1）。
    pub memory: MemorySettings,
    /// MCP 连接器（P1）。
    pub mcp: McpSettings,
    /// 文档工作流设置（P1）。
    pub workflows: WorkflowSettings,
    /// 本地工作区索引设置（P2-A，默认关闭）。
    pub workspace_index: WorkspaceIndexSettings,
}

/// 写作与审阅偏好。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ReviewSettings {
    pub auto_apply_small: bool,
    pub max_auto_changed_chars: usize,
    pub propose_destructive: bool,
    pub locate_after_apply: bool,
}

impl Default for ReviewSettings {
    fn default() -> Self {
        Self {
            auto_apply_small: true,
            max_auto_changed_chars: 2000,
            propose_destructive: true,
            locate_after_apply: true,
        }
    }
}

/// 终端执行策略。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ShellSettings {
    /// ask / session / workspace / full。
    pub policy: String,
    pub allow_in_session: bool,
    pub block_dangerous: bool,
}

impl Default for ShellSettings {
    fn default() -> Self {
        Self {
            policy: "ask".to_string(),
            allow_in_session: true,
            block_dangerous: true,
        }
    }
}

/// 文档技能设置。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SkillSettings {
    pub disabled: Vec<String>,
    pub workspace_dir: bool,
    pub recent: Vec<String>,
}

impl Default for SkillSettings {
    fn default() -> Self {
        Self {
            disabled: Vec::new(),
            workspace_dir: true,
            recent: Vec::new(),
        }
    }
}

/// 记忆设置。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MemorySettings {
    pub enabled: bool,
    pub mode: String,
    pub max_entries: usize,
}

impl Default for MemorySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: "manual_only".to_string(),
            max_entries: 12,
        }
    }
}

/// 单个 MCP Server 配置。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct McpServerSettings {
    pub name: String,
    /// stdio 启动命令；HTTP 连接填 url 时可为空。
    pub command: String,
    pub args: Vec<String>,
    pub env: std::collections::BTreeMap<String, String>,
    /// Streamable HTTP URL。
    pub url: String,
    pub enabled: bool,
    /// 只读连接器：仅用于查询资料，不向外部写入。
    pub readonly: bool,
}

impl Default for McpServerSettings {
    fn default() -> Self {
        Self {
            name: String::new(),
            command: String::new(),
            args: Vec::new(),
            env: std::collections::BTreeMap::new(),
            url: String::new(),
            enabled: true,
            readonly: true,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct McpSettings {
    pub servers: Vec<McpServerSettings>,
}

/// 本地工作区索引设置（P2-A）。
///
/// 每个工作区单独启用，默认全部关闭；索引文件放在用户目录，不写工作区。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WorkspaceIndexSettings {
    /// 已启用索引的工作区根目录（规范化后的路径字符串）。
    pub enabled_roots: Vec<String>,
    /// 用户排除的路径模式（gitignore 风格的 glob，例如 `私密/**`）。
    pub excluded: Vec<String>,
}

impl WorkspaceIndexSettings {
    fn normalized_root(root: &std::path::Path) -> String {
        let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        canonical.display().to_string()
    }

    pub fn is_enabled_for(&self, root: &std::path::Path) -> bool {
        let root = Self::normalized_root(root);
        self.enabled_roots.iter().any(|r| r == &root)
    }

    pub fn set_enabled_for(&mut self, root: &std::path::Path, enabled: bool) {
        let root = Self::normalized_root(root);
        self.enabled_roots.retain(|r| r != &root);
        if enabled {
            self.enabled_roots.push(root);
        }
    }
}

/// 一次文档工作流的运行记录。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WorkflowRunRecord {
    pub id: String,
    pub workflow_id: String,
    pub workflow_name: String,
    pub document_title: String,
    #[serde(default)]
    pub document_path: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    /// 提交时间（本地时间字符串 `YYYY-MM-DD HH:MM:SS`）。
    pub started_at: String,
    /// running / completed / failed。
    pub status: String,
    pub summary: String,
    /// 本次运行期间生成的提案 id，可在历史记录里重新定位。
    #[serde(default)]
    pub proposal_ids: Vec<String>,
}

/// 文档工作流设置与最近运行记录。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WorkflowSettings {
    pub run_before_export: bool,
    pub last_run: Option<String>,
    #[serde(default)]
    pub history: Vec<WorkflowRunRecord>,
}

impl Default for WorkflowSettings {
    fn default() -> Self {
        Self {
            run_before_export: false,
            last_run: None,
            history: Vec::new(),
        }
    }
}

/// 最多保留最近多少次工作流运行记录。
pub const WORKFLOW_HISTORY_LIMIT: usize = 20;

/// 追加一条工作流运行记录并同步 `last_run` 摘要（保留最近 20 条）。
pub fn push_workflow_run(settings: &mut MarkdAiSettings, record: WorkflowRunRecord) {
    let summary = format!(
        "{} · {} · {}",
        record.workflow_name, record.document_title, record.started_at
    );
    settings.workflows.last_run = Some(summary);
    settings.workflows.history.push(record);
    if settings.workflows.history.len() > WORKFLOW_HISTORY_LIMIT {
        let cut = settings.workflows.history.len() - WORKFLOW_HISTORY_LIMIT;
        settings.workflows.history.drain(0..cut);
    }
}

/// 把工作流运行记录写入用户配置（仅生产路径调用；测试使用隔离目录辅助函数）。
pub fn record_workflow_run(record: WorkflowRunRecord) -> Result<(), String> {
    let mut settings = MarkdAiSettings::load();
    push_workflow_run(&mut settings, record);
    settings.save_files()
}

pub fn record_workflow_run_to(
    dir: &std::path::Path,
    record: WorkflowRunRecord,
) -> Result<(), String> {
    let mut settings = load_settings_from(dir);
    push_workflow_run(&mut settings, record);
    save_settings_files_to(dir, &settings)
}

/// 更新一次工作流运行记录的状态 / 摘要 / 关联提案（仅改动传入的字段）。
pub fn update_workflow_run_to(
    dir: &std::path::Path,
    run_id: &str,
    status: Option<&str>,
    summary: Option<&str>,
    proposal_ids: Option<&[String]>,
) -> Result<bool, String> {
    let mut settings = load_settings_from(dir);
    let Some(rec) = settings
        .workflows
        .history
        .iter_mut()
        .find(|r| r.id == run_id)
    else {
        return Ok(false);
    };
    if let Some(status) = status {
        rec.status = status.to_string();
    }
    if let Some(summary) = summary {
        rec.summary = summary.to_string();
    }
    if let Some(ids) = proposal_ids {
        rec.proposal_ids = ids.to_vec();
    }
    save_settings_files_to(dir, &settings)?;
    Ok(true)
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
            review: ReviewSettings::default(),
            shell: ShellSettings::default(),
            skills: SkillSettings::default(),
            memory: MemorySettings::default(),
            mcp: McpSettings::default(),
            workflows: WorkflowSettings::default(),
            workspace_index: WorkspaceIndexSettings::default(),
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
        review: ReviewSettings::default(),
        shell: ShellSettings::default(),
        skills: SkillSettings::default(),
        memory: MemorySettings::default(),
        mcp: McpSettings::default(),
        workflows: WorkflowSettings::default(),
        workspace_index: WorkspaceIndexSettings::default(),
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

/// 显式记忆存储目录（位于隔离的 Markd agent home 下）。
pub fn memory_store_path() -> PathBuf {
    home_dir().join("memory").join("memories.json")
}

/// 本地导入技能目录（全局）；工作区技能放在 `<workspace>/.markd/skills`。
pub fn skills_store_dir() -> PathBuf {
    home_dir().join("skills")
}

/// 会话与文档/工作区绑定索引。
pub fn session_bindings_path() -> PathBuf {
    home_dir().join("session_bindings.json")
}

fn key_store_file() -> PathBuf {
    home_dir().join("api_key.json")
}

/// MCP 凭据（连接器的敏感环境变量）加密存储文件。
pub fn mcp_credentials_file() -> PathBuf {
    home_dir().join("mcp_credentials.json")
}

fn is_secret_env_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    [
        "TOKEN",
        "KEY",
        "SECRET",
        "PASSWORD",
        "PASSWD",
        "AUTH",
        "CREDENTIAL",
        "COOKIE",
    ]
    .iter()
    .any(|needle| upper.contains(needle))
}

/// 把 MCP 连接器里敏感的 env 值从设置结构中拆出（key 形如 `server::ENV`）。
fn split_mcp_credentials(
    settings: &MarkdAiSettings,
) -> (MarkdAiSettings, std::collections::BTreeMap<String, String>) {
    let mut clean = settings.clone();
    let mut creds = std::collections::BTreeMap::new();
    for server in &mut clean.mcp.servers {
        let name = server.name.trim().to_string();
        let mut moved = Vec::new();
        for (k, v) in &server.env {
            if is_secret_env_key(k) {
                creds.insert(format!("{name}::{k}"), v.clone());
                moved.push(k.clone());
            }
        }
        for k in moved {
            server.env.remove(&k);
        }
    }
    (clean, creds)
}

fn merge_mcp_credentials(
    settings: &mut MarkdAiSettings,
    creds: &std::collections::BTreeMap<String, String>,
) {
    for server in &mut settings.mcp.servers {
        let name = server.name.trim().to_string();
        for (env_key, value) in creds {
            if let Some((server_name, key)) = env_key.split_once("::")
                && server_name == name
            {
                server
                    .env
                    .entry(key.to_string())
                    .or_insert_with(|| value.clone());
            }
        }
    }
}

fn load_mcp_credentials_at(path: &std::path::Path) -> std::collections::BTreeMap<String, String> {
    markd_auth::RememberStore::secure(path)
        .load()
        .filter(|login| login.identifier == "mcp-credentials")
        .and_then(|login| serde_json::from_str(&login.password).ok())
        .unwrap_or_default()
}

fn save_mcp_credentials_at(
    path: &std::path::Path,
    creds: &std::collections::BTreeMap<String, String>,
) -> Result<(), String> {
    let store = markd_auth::RememberStore::secure(path);
    if creds.is_empty() {
        store.clear();
        return Ok(());
    }
    let payload = serde_json::to_string(creds).map_err(|e| e.to_string())?;
    store.save(&markd_auth::RememberedLogin {
        identifier: "mcp-credentials".to_string(),
        password: payload,
    })
}

#[cfg(unix)]
fn write_private(path: &std::path::Path, content: &str) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, content).map_err(|e| format!("写入文件失败：{e}"))?;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    Ok(())
}

#[cfg(not(unix))]
fn write_private(path: &std::path::Path, content: &str) -> Result<(), String> {
    std::fs::write(path, content).map_err(|e| format!("写入文件失败：{e}"))
}

/// 从指定目录加载设置（供 `home_dir()` 与隔离测试共用）。
pub fn load_settings_from(dir: &std::path::Path) -> MarkdAiSettings {
    let mut settings = std::fs::read_to_string(dir.join("markd_ai_settings.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<MarkdAiSettings>(&text).ok())
        .unwrap_or_default();
    let creds = load_mcp_credentials_at(&dir.join("mcp_credentials.json"));
    merge_mcp_credentials(&mut settings, &creds);
    settings
}

/// 写入设置到指定目录：settings JSON 不含敏感 env，敏感值单独加密保存；
/// 生成的 `config.toml` 供 agent 启动 MCP 使用，文件权限收紧为 0600。
pub fn save_settings_files_to(
    dir: &std::path::Path,
    settings: &MarkdAiSettings,
) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("创建目录失败：{e}"))?;
    let (mut clean, creds) = split_mcp_credentials(settings);
    let json = serde_json::to_string_pretty(&clean).map_err(|e| e.to_string())?;
    write_private(&dir.join("markd_ai_settings.json"), &json)
        .map_err(|e| format!("写入设置失败：{e}"))?;
    save_mcp_credentials_at(&dir.join("mcp_credentials.json"), &creds)?;
    // 生成 agent 配置时需要把解密后的 env 值填回去，agent 才能启动 MCP 子进程。
    merge_mcp_credentials(&mut clean, &creds);
    write_private(&dir.join("config.toml"), &clean.render_config_toml())
        .map_err(|e| format!("写入 agent 配置失败：{e}"))?;
    Ok(())
}

impl MarkdAiSettings {
    /// 从 `markd_ai_settings.json` 读取（并合并加密保存的 MCP 凭据）；
    /// 不存在/损坏时回退默认（Kimi 预设）。
    pub fn load() -> Self {
        load_settings_from(&home_dir())
    }

    /// 写入 settings JSON + 加密凭据 + 生成 agent 的 `config.toml`（不含 provider Key）。
    pub fn save_files(&self) -> Result<(), String> {
        save_settings_files_to(&home_dir(), self)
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
        out.push_str(&format!(
            "context_window = {}\n",
            self.context_window.max(1024)
        ));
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
        // MCP 连接器写入 agent 原生支持的 `[mcp_servers.<name>]` 配置段。
        for server in &self.mcp.servers {
            let name = server.name.trim();
            if name.is_empty() || !server.enabled {
                continue;
            }
            let key = name.replace(
                |c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'),
                "-",
            );
            if key.is_empty() {
                continue;
            }
            out.push_str(&format!("\n[mcp_servers.{}]\n", key));
            out.push_str(&format!("enabled = {}\n", server.enabled));
            if !server.url.trim().is_empty() {
                out.push_str(&format!("url = \"{}\"\n", toml_escape(server.url.trim())));
            } else if !server.command.trim().is_empty() {
                out.push_str(&format!(
                    "command = \"{}\"\n",
                    toml_escape(server.command.trim())
                ));
                if !server.args.is_empty() {
                    let args = server
                        .args
                        .iter()
                        .map(|a| format!("\"{}\"", toml_escape(a)))
                        .collect::<Vec<_>>()
                        .join(", ");
                    out.push_str(&format!("args = [{}]\n", args));
                }
            }
            if !server.env.is_empty() {
                out.push_str(&format!("\n[mcp_servers.{}.env]\n", key));
                for (k, v) in &server.env {
                    out.push_str(&format!("{} = \"{}\"\n", k, toml_escape(v)));
                }
            }
        }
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
                    || c.agents.first().map(|a| a.command.clone()) != Some(resolve_agent_command())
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
            assert!(
                off.render_config_toml()
                    .contains("supports_backend_search = false")
            );
        }
    }

    #[test]
    fn workflow_history_appends_limits_and_persists() {
        let dir =
            std::env::temp_dir().join(format!("markd-ai-workflow-history-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..(WORKFLOW_HISTORY_LIMIT + 3) {
            record_workflow_run_to(
                &dir,
                WorkflowRunRecord {
                    id: format!("run-{i}"),
                    workflow_id: "prepublish".into(),
                    workflow_name: "发布前检查".into(),
                    document_title: format!("文档 {i}"),
                    document_path: Some(format!("/work/doc-{i}.md")),
                    session_id: Some("s1".into()),
                    started_at: "2027-01-02 10:00:00".into(),
                    status: "running".into(),
                    summary: "已提交".into(),
                    proposal_ids: vec![format!("p-{i}")],
                },
            )
            .unwrap();
        }
        let loaded = load_settings_from(&dir);
        assert_eq!(loaded.workflows.history.len(), WORKFLOW_HISTORY_LIMIT);
        let last = loaded.workflows.history.last().unwrap();
        assert_eq!(last.id, format!("run-{}", WORKFLOW_HISTORY_LIMIT + 2));
        assert_eq!(last.document_title, "文档 22");
        assert_eq!(last.proposal_ids, vec!["p-22".to_string()]);
        assert!(
            loaded
                .workflows
                .last_run
                .as_deref()
                .unwrap_or("")
                .contains("发布前检查"),
            "{:?}",
            loaded.workflows.last_run
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mcp_secret_env_goes_to_encrypted_store_not_settings_json() {
        let dir =
            std::env::temp_dir().join(format!("markd-ai-mcp-credentials-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut settings = MarkdAiSettings::default();
        let mut env = std::collections::BTreeMap::new();
        env.insert("TEAM_API_TOKEN".to_string(), "super-secret-token".into());
        env.insert("LOG_LEVEL".to_string(), "info".into());
        settings.mcp.servers.push(McpServerSettings {
            name: "team-docs".into(),
            command: "npx".into(),
            args: vec!["-y".into(), "mcp-docs".into()],
            env,
            url: String::new(),
            enabled: true,
            readonly: true,
        });
        save_settings_files_to(&dir, &settings).unwrap();

        let settings_json = std::fs::read_to_string(dir.join("markd_ai_settings.json")).unwrap();
        assert!(
            !settings_json.contains("super-secret-token"),
            "settings JSON 不应保存明文 token：{settings_json}"
        );
        assert!(
            settings_json.contains("LOG_LEVEL"),
            "非敏感 env 仍留在设置里"
        );
        let cred_path = if cfg!(target_os = "macos") {
            dir.join("mcp_credentials.enc")
        } else {
            dir.join("mcp_credentials.json")
        };
        assert!(
            cred_path.exists(),
            "应写入独立凭据文件 {}",
            cred_path.display()
        );
        #[cfg(target_os = "macos")]
        {
            let bytes = std::fs::read(&cred_path).unwrap();
            assert!(
                !String::from_utf8_lossy(&bytes).contains("super-secret-token"),
                "macOS 凭据文件应加密存储"
            );
        }
        let toml = std::fs::read_to_string(dir.join("config.toml")).unwrap();
        assert!(
            toml.contains("super-secret-token"),
            "agent 配置需要可用的 env 值"
        );
        let loaded = load_settings_from(&dir);
        let server = loaded
            .mcp
            .servers
            .iter()
            .find(|s| s.name == "team-docs")
            .unwrap();
        assert_eq!(
            server.env.get("TEAM_API_TOKEN").map(String::as_str),
            Some("super-secret-token")
        );
        assert_eq!(
            server.env.get("LOG_LEVEL").map(String::as_str),
            Some("info")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_toml_writes_enabled_mcp_servers_only() {
        let mut team = McpServerSettings {
            name: "team-docs".to_string(),
            command: "npx".to_string(),
            args: vec!["-y".to_string(), "@example/mcp".to_string()],
            ..Default::default()
        };
        team.env.insert("TOKEN".to_string(), "abc".to_string());
        let disabled = McpServerSettings {
            name: "disabled-one".to_string(),
            command: "echo".to_string(),
            enabled: false,
            ..Default::default()
        };
        let settings = MarkdAiSettings {
            mcp: McpSettings {
                servers: vec![team, disabled],
            },
            ..MarkdAiSettings::default()
        };
        let toml = settings.render_config_toml();
        assert!(toml.contains("[mcp_servers.team-docs]"), "{toml}");
        assert!(toml.contains("command = \"npx\""), "{toml}");
        assert!(toml.contains("args = [\"-y\", \"@example/mcp\"]"), "{toml}");
        assert!(toml.contains("[mcp_servers.team-docs.env]"), "{toml}");
        assert!(toml.contains("TOKEN = \"abc\""), "{toml}");
        assert!(!toml.contains("disabled-one"), "{toml}");
    }
}
