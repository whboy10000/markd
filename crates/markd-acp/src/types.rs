//! ACP 客户端公共数据类型：配置、命令、事件与面向 UI 的协议 DTO。
//!
//! 这里刻意不暴露 `agent_client_protocol` 的 schema 类型，UI 只依赖本文件的
//! 普通结构体；SDK 升级时只需要改 `runtime.rs` / `convert.rs` 的适配层。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// 智能体执行操作时的权限策略。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// 每次需要权限时都弹出确认卡片。
    #[default]
    Ask,
    /// 自动替用户批准（优先 allow_once）。
    AutoApprove,
    /// 完全访问：自动批准并优先选择 allow_always。
    FullAccess,
    /// 按各智能体自己的权限设置，未单独设置时回退为请求批准。
    PerAgent,
}

impl PermissionMode {
    pub fn label(self) -> &'static str {
        match self {
            PermissionMode::Ask => "请求批准",
            PermissionMode::AutoApprove => "替我批准",
            PermissionMode::FullAccess => "完全访问",
            PermissionMode::PerAgent => "各智能体自己的设置",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            PermissionMode::Ask => "智能体每执行需要授权操作前都会询问你。",
            PermissionMode::AutoApprove => "自动替用户批准单次操作，不再逐条询问。",
            PermissionMode::FullAccess => "智能体无需询问即可执行操作，请谨慎使用。",
            PermissionMode::PerAgent => "在下方为单个智能体单独设置权限。",
        }
    }
}

/// 一个可连接的 ACP Agent 配置。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentConfig {
    pub id: String,
    pub name: String,
    /// 可执行文件名（走 PATH）或绝对路径。
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// 新建会话时默认的 cwd；为空时使用当前打开文档所在目录或用户主目录。
    #[serde(default)]
    pub default_cwd: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 单个智能体的权限覆盖；为空时跟随全局设置。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_mode: Option<PermissionMode>,
}

fn default_true() -> bool {
    true
}

impl AgentConfig {
    /// 本机已验证的 OpenCode ACP 预设（`opencode acp`）。
    pub fn opencode() -> Self {
        Self {
            id: "opencode".to_string(),
            name: "OpenCode".to_string(),
            command: "opencode".to_string(),
            args: vec!["acp".to_string()],
            env: BTreeMap::new(),
            default_cwd: None,
            enabled: true,
            permission_mode: None,
        }
    }

    /// GitHub Copilot CLI 的 ACP 预设（`copilot --acp`）。
    pub fn copilot() -> Self {
        Self {
            id: "copilot".to_string(),
            name: "GitHub Copilot".to_string(),
            command: "copilot".to_string(),
            args: vec!["--acp".to_string()],
            env: BTreeMap::new(),
            default_cwd: None,
            enabled: true,
            permission_mode: None,
        }
    }

    /// 腾讯 CodeBuddy Code CLI 的 ACP 预设（`codebuddy --acp`）。
    pub fn codebuddy() -> Self {
        Self {
            id: "codebuddy".to_string(),
            name: "CodeBuddy".to_string(),
            command: "codebuddy".to_string(),
            args: vec!["--acp".to_string()],
            env: BTreeMap::new(),
            default_cwd: None,
            enabled: true,
            permission_mode: None,
        }
    }

    /// Qoder CLI 的 ACP 预设（`qoderclicn --acp`）。
    pub fn qoder() -> Self {
        Self {
            id: "qoder".to_string(),
            name: "Qoder CLI".to_string(),
            command: "qoderclicn".to_string(),
            args: vec!["--acp".to_string()],
            env: BTreeMap::new(),
            default_cwd: None,
            enabled: true,
            permission_mode: None,
        }
    }

    /// 内置预设列表：新配置默认包含全部，已有配置缺哪个补哪个。
    pub fn builtin_presets() -> Vec<AgentConfig> {
        vec![
            AgentConfig::opencode(),
            AgentConfig::copilot(),
            AgentConfig::codebuddy(),
            AgentConfig::qoder(),
        ]
    }

    /// 启动命令当前是否仍在本机可用（绝对路径看文件，否则查 PATH 与常见 bin 目录）。
    ///
    /// 智能体被卸载后配置条目不会消失（内置预设在每次载入时还会补齐），
    /// UI 必须据此把已卸载的智能体从「已安装 / 对话窗口」里过滤掉。
    pub fn is_installed(&self) -> bool {
        let cmd = self.command.trim();
        !cmd.is_empty() && crate::registry::command_on_path(cmd)
    }
}

/// `~/.markd/acp/config.json` 的结构。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AcpConfig {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub agents: Vec<AgentConfig>,
    #[serde(default)]
    pub last_agent_id: Option<String>,
    /// 用户明确设置的默认智能体。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_agent_id: Option<String>,
    /// 续写（云端 ACP）使用的智能体；None 表示自动（优先 CodeBuddy）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_agent_id: Option<String>,
    /// 全局权限策略。
    #[serde(default)]
    pub permission_mode: PermissionMode,
    /// 启动时在后台静默连接默认智能体（供文章自动补全使用，不弹出面板）。
    /// 默认关闭：只有用户主动开启续写 / 云端模型后才在后台连接。
    #[serde(default)]
    pub auto_connect: bool,
    /// 是否启用基于当前上下文的文章自动补全（光标停顿后显示幽灵文字）。
    /// 默认关闭：只有用户主动打开续写功能后才生效。
    #[serde(default)]
    pub auto_complete: bool,
    /// 是否启用「下一个编辑建议」：按 Tab 接受续写后立刻在下一位置继续给出建议。
    #[serde(default = "default_true")]
    pub next_edit_suggestion: bool,
    /// 自动补全防抖延迟（毫秒），默认 420ms；启用本地模型时会自动压到约 140ms。
    #[serde(default = "default_completion_delay_ms")]
    pub completion_delay_ms: u64,
    /// 是否启用本地补全模型（Ollama HTTP，不经 ACP）。
    #[serde(default)]
    pub local_completion: bool,
    /// Ollama 服务地址。
    #[serde(default = "default_local_base_url")]
    pub local_base_url: String,
    /// 本地补全模型名（需通过 `ollama pull` 安装）。
    #[serde(default = "default_local_model")]
    pub local_model: String,
    /// 是否启用直连云端补全 API（OpenAI 兼容流式接口，不走 ACP）。
    #[serde(default)]
    pub cloud_api_enabled: bool,
    /// 云端补全 API 基础地址（如 `https://dashscope.aliyuncs.com/compatible-mode/v1`）。
    #[serde(default = "default_cloud_api_base_url")]
    pub cloud_api_base_url: String,
    /// 云端补全 API Key（保存在本机 `~/.markd/acp/config.json`）。
    #[serde(default)]
    pub cloud_api_key: String,
    /// 云端补全模型名（默认 qwen-flash，国内极速）。
    #[serde(default = "default_cloud_api_model")]
    pub cloud_api_model: String,
    /// 专用配置（MarkdAI 标签页）：只允许内置 MarkdAI，不合并外部智能体预设 / 官方注册表。
    #[serde(default)]
    pub markd_ai_only: bool,
}

fn default_version() -> u32 {
    2
}

fn default_completion_delay_ms() -> u64 {
    420
}

fn default_local_base_url() -> String {
    crate::local_completion::DEFAULT_LOCAL_BASE_URL.to_string()
}

fn default_local_model() -> String {
    crate::local_completion::DEFAULT_LOCAL_MODEL.to_string()
}

fn default_cloud_api_base_url() -> String {
    crate::cloud_completion::DEFAULT_CLOUD_API_BASE_URL.to_string()
}

fn default_cloud_api_model() -> String {
    crate::cloud_completion::DEFAULT_CLOUD_API_MODEL.to_string()
}

impl Default for AcpConfig {
    fn default() -> Self {
        Self {
            version: 2,
            agents: AgentConfig::builtin_presets(),
            // 默认使用国内的 CodeBuddy 作为续写 / 对话智能体，通常响应更快。
            last_agent_id: Some("codebuddy".to_string()),
            default_agent_id: Some("codebuddy".to_string()),
            completion_agent_id: None,
            permission_mode: PermissionMode::Ask,
            auto_connect: false,
            auto_complete: false,
            next_edit_suggestion: true,
            completion_delay_ms: default_completion_delay_ms(),
            local_completion: false,
            local_base_url: default_local_base_url(),
            local_model: default_local_model(),
            cloud_api_enabled: false,
            cloud_api_base_url: default_cloud_api_base_url(),
            cloud_api_key: String::new(),
            cloud_api_model: default_cloud_api_model(),
            markd_ai_only: false,
        }
    }
}

impl AcpConfig {
    /// 读取配置；不存在时返回包含 OpenCode 预设的默认配置。
    /// 文件损坏时也回退默认配置，不阻断应用启动。
    pub fn load(path: &std::path::Path) -> Self {
        let mut config: Self = match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => return Self::default(),
        };
        // v1 时代的配置把续写开关默认写成了开启；升级到 v2 后统一改回「默认关闭」，
        // 需要用户主动在设置里打开。
        if config.version < 2 {
            config.auto_connect = false;
            config.auto_complete = false;
            config.local_completion = false;
            config.version = 2;
        }
        // 旧界面把总开关「自动补全」放在页面底部，用户只打开云端 API / 本地模型 /
        // ACP 通道时容易漏掉总开关，导致配置里通道已启用但 auto_complete 仍为 false。
        // 通道已主动开启即视为用户意图开启续写，载入时归一化补开总开关。
        if !config.auto_complete
            && (config.cloud_api_enabled || config.local_completion || config.auto_connect)
        {
            config.auto_complete = true;
        }
        if config.markd_ai_only {
            // MarkdAI 专用配置：只保留内置 MarkdAI 条目，并动态刷新其启动命令。
            config.agents.retain(|a| a.id == crate::markd_ai::MARKD_AI_AGENT_ID);
            if config.agents.is_empty() {
                config.agents.push(crate::markd_ai::markd_ai_agent_config());
            } else {
                config.agents[0].command = crate::markd_ai::resolve_agent_command();
            }
            config.last_agent_id = Some(crate::markd_ai::MARKD_AI_AGENT_ID.to_string());
            config.default_agent_id = Some(crate::markd_ai::MARKD_AI_AGENT_ID.to_string());
            return config;
        }
        // 老版本配置里只有 OpenCode，载入时补齐后来新增的内置预设。
        for preset in AgentConfig::builtin_presets() {
            if !config
                .agents
                .iter()
                .any(|a| a.id == preset.id || a.command == preset.command)
            {
                config.agents.push(preset);
            }
        }
        config
    }

    /// 原子写回配置（临时文件 + rename）。
    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }

    /// 扫描本机 PATH，把已安装的官方注册表智能体并入配置（已存在/已配置的跳过）。
    /// 返回是否新增了条目；应用启动、打开设置或点刷新时调用。
    pub fn merge_detected_registry_agents(&mut self) -> bool {
        let mut added = false;
        for reg in crate::registry::installable_registry_agents() {
            if self.agents.iter().any(|a| reg.matches_config(a)) {
                continue;
            }
            if let Some(cmd) = reg
                .detect_commands
                .iter()
                .find(|cmd| crate::registry::command_on_path(cmd))
            {
                self.agents.push(reg.to_agent_config(Some(cmd.as_str())));
                added = true;
            }
        }
        added
    }

    pub fn agent(&self, id: &str) -> Option<&AgentConfig> {
        self.agents.iter().find(|a| a.enabled && a.id == id)
    }

    /// 续写底层智能体：优先用户自定义的续写智能体，其次默认 CodeBuddy（国内响应更快），
    /// 再回落到默认 / 上次使用 / 第一个启用的智能体。被禁用或不存在时自动跳过。
    pub fn completion_agent_id(&self) -> Option<String> {
        self.completion_agent_id
            .as_deref()
            .and_then(|id| self.agent(id).map(|a| a.id.clone()))
            .or_else(|| self.agent("codebuddy").map(|a| a.id.clone()))
            .or_else(|| self.default_agent_id())
    }

    /// 默认选中的 Agent：优先用户设置的默认值，其次上次使用的，最后第一个启用的。
    pub fn default_agent_id(&self) -> Option<String> {
        self.default_agent_id
            .as_deref()
            .and_then(|id| self.agent(id).map(|a| a.id.clone()))
            .or_else(|| {
                self.last_agent_id
                    .as_deref()
                    .and_then(|id| self.agent(id).map(|a| a.id.clone()))
            })
            .or_else(|| self.agents.iter().find(|a| a.enabled).map(|a| a.id.clone()))
    }
}

/// 默认配置路径 `~/.markd/acp/config.json`。
pub fn default_config_path() -> PathBuf {
    home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".markd")
        .join("acp")
        .join("config.json")
}

/// 对话记录目录 `~/.markd/acp/sessions`。
pub fn default_sessions_dir() -> PathBuf {
    home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".markd")
        .join("acp")
        .join("sessions")
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| directories_home())
}

fn directories_home() -> Option<PathBuf> {
    // 避免为这一个路径引入 directories：Windows 用 USERPROFILE，其它系统用 HOME。
    std::env::var_os("USERPROFILE").map(PathBuf::from)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Initializing,
    Ready,
}

impl ConnectionState {
    pub fn is_ready(self) -> bool {
        matches!(self, ConnectionState::Ready)
    }
}

/// 随 `session/new` 一起交给 Agent 的 MCP 服务器（ACP 标准 `mcpServers` 字段）。
/// stdio 是协议规定所有 Agent 必须支持的传输；少数 Agent（如 Copilot CLI）
/// 会拒绝客户端传来的 stdio，只接受本机 HTTP 服务。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum McpServerSpec {
    Stdio {
        name: String,
        /// 可执行文件的绝对路径。
        command: PathBuf,
        args: Vec<String>,
        env: Vec<(String, String)>,
    },
    Http {
        name: String,
        url: String,
        headers: Vec<(String, String)>,
    },
}

/// UI -> 后台 runtime 的命令。
#[derive(Clone, Debug)]
pub enum AcpCommand {
    Connect(AgentConfig),
    NewSession {
        cwd: PathBuf,
        /// ACP 标准 `mcpServers`：Agent 会为这个会话启动这些 stdio MCP 服务。
        mcp_servers: Vec<McpServerSpec>,
    },
    Prompt {
        session_id: String,
        text: String,
        /// 作为 `resource_link` 附加到提示词的文件（绝对路径）。
        context_files: Vec<PathBuf>,
    },
    /// 切换会话配置项（模型、思考强度、模式等）。
    SetConfigOption {
        session_id: String,
        config_id: String,
        value: SessionConfigValue,
    },
    Cancel {
        session_id: String,
    },
    Disconnect,
    Shutdown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthMethodInfo {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    /// true 表示由客户端运行终端命令完成认证（terminal 类型）。
    pub terminal: bool,
}

/// 设置会话配置项时提交的值。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionConfigValue {
    /// 下拉选项的值 ID（例如模型 `opencode/deepseek-v4.1-flash-free`）。
    ValueId(String),
    /// 布尔开关。
    Boolean(bool),
}

/// 单个会话配置项下拉选项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionConfigSelectOptionInfo {
    pub value: String,
    pub name: String,
    pub description: Option<String>,
}

/// 会话配置项的可选值形态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionConfigKindInfo {
    Select {
        current_value: String,
        options: Vec<SessionConfigSelectOptionInfo>,
    },
    Boolean {
        current_value: bool,
    },
}

/// 一个会话配置项（模型 / 思考强度 / 模式等），代理新建会话时会下发当前值与可选项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionConfigOptionInfo {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    /// `mode` / `model` / `model_config` / `thought_level` 或自定义字符串。
    pub category: Option<String>,
    pub kind: SessionConfigKindInfo,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AcpEvent {
    Connection {
        state: ConnectionState,
        message: Option<String>,
    },
    Ready {
        agent_name: String,
        agent_version: String,
        load_session: bool,
        auth_methods: Vec<AuthMethodInfo>,
    },
    AuthRequired {
        methods: Vec<AuthMethodInfo>,
    },
    SessionCreated {
        session_id: String,
        cwd: PathBuf,
        config_options: Vec<SessionConfigOptionInfo>,
    },
    Update {
        session_id: String,
        update: AcpUpdate,
    },
    HostRequest {
        request_id: u64,
        request: HostRequest,
    },
    TurnFinished {
        session_id: String,
        stop_reason: String,
    },
    Error {
        message: String,
        fatal: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum AcpUpdate {
    UserMessage(String),
    AgentMessage(String),
    AgentThought(String),
    ToolCall(ToolCallInfo),
    ToolCallUpdate {
        id: String,
        title: Option<String>,
        kind: Option<String>,
        status: Option<String>,
        content: Option<Vec<String>>,
        raw_input: Option<String>,
        raw_output: Option<String>,
    },
    Plan(Vec<PlanItem>),
    AvailableCommands(Vec<String>),
    CurrentMode(String),
    ConfigOptionsUpdated(Vec<SessionConfigOptionInfo>),
    SessionInfo(String),
    Usage(String),
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanItem {
    pub content: String,
    pub priority: String,
    pub status: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolCallInfo {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub status: String,
    pub content: Vec<String>,
    pub raw_input: Option<String>,
    pub raw_output: Option<String>,
}

/// Agent 反向请求（由后台转给 UI 处理）。
#[derive(Clone, Debug, PartialEq)]
pub enum HostRequest {
    ReadTextFile {
        session_id: String,
        path: PathBuf,
        line: Option<u32>,
        limit: Option<u32>,
    },
    WriteTextFile {
        session_id: String,
        path: PathBuf,
        content: String,
    },
    Permission {
        session_id: String,
        tool_call: ToolCallInfo,
        options: Vec<PermissionOptionInfo>,
    },
}

/// UI 对 HostRequest 的回复。
#[derive(Clone, Debug)]
pub enum HostReply {
    ReadFile(Result<String, String>),
    WriteFile(Result<(), String>),
    /// `Some(option_id)` 表示选中某个选项；`None` 表示取消/拒绝。
    Permission(Option<String>),
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionOptionInfo {
    pub option_id: String,
    pub name: String,
    /// `allow_once` / `allow_always` / `reject_once` / `reject_always`
    pub kind: String,
}
