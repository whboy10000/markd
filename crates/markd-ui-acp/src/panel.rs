//! ACP Agent 面板：连接/配置 Agent、会话管理、流式时间线、权限确认与输入框。
//!
//! 面板自包含运行时（[`AcpRuntime`]）；外壳只需实现 [`HostAccess`] 并在每帧调用
//! [`AcpPanel::show`]（内部会先 [`AcpPanel::poll`] 收事件）。

use crate::bridge::{self, BridgeReply, BridgeRequest, EditorBridgeServer};
use crate::host::{EditorContext, HostAccess, WriteTarget};
use egui::{Color32, RichText, Stroke};
use markd_acp::{
    AcpConfig, AcpEvent, AcpHandle, AcpRuntime, AcpUpdate, AgentConfig, AuthMethodInfo,
    ConnectionState, HostReply, HostRequest, PlanItem, SessionConfigKindInfo,
    SessionConfigOptionInfo, SessionConfigValue, ToolCallInfo, TranscriptWriter,
    default_config_path, default_sessions_dir,
};
use markd_core_theme::theme::Theme;
use std::path::PathBuf;

const INPUT_ID: &str = "markd_acp_input";

#[derive(Clone, Debug)]
struct SessionView {
    id: String,
    title: String,
    cwd: PathBuf,
    items: Vec<Item>,
    busy: bool,
    cancelling: bool,
    transcript: Option<TranscriptWriter>,
    config_options: Vec<SessionConfigOptionInfo>,
}

#[derive(Clone, Debug)]
enum Item {
    User(String),
    Assistant(String),
    Thought(String),
    Tool(ToolItem),
    Plan(Vec<PlanItem>),
    System(String),
    Error(String),
}

#[derive(Clone, Debug)]
struct ToolItem {
    id: String,
    title: String,
    kind: String,
    status: String,
    content: Vec<String>,
    raw_input: Option<String>,
    raw_output: Option<String>,
}

#[derive(Clone, Debug)]
struct PendingPermission {
    request_id: u64,
    session_id: String,
    tool_call: ToolCallInfo,
    options: Vec<markd_acp::PermissionOptionInfo>,
}

/// 一次写入请求的来源：AI 回复下方按钮、编辑器 MCP 桥，或 Agent 自带的文件写入工具。
enum WriteOrigin {
    Button,
    Bridge(BridgeReply),
    AcpFile { request_id: u64 },
}

/// 等待用户确认的整篇覆盖/修改请求。
struct PendingEditorWrite {
    content: String,
    target: WriteTarget,
    origin: WriteOrigin,
    preview: String,
}

#[derive(Clone, Debug)]
struct AgentDraft {
    original_id: Option<String>,
    id: String,
    name: String,
    command: String,
    args_text: String,
    default_cwd: String,
}

impl AgentDraft {
    fn from_agent(agent: &AgentConfig) -> Self {
        Self {
            original_id: Some(agent.id.clone()),
            id: agent.id.clone(),
            name: agent.name.clone(),
            command: agent.command.clone(),
            args_text: agent.args.join(" "),
            default_cwd: agent.default_cwd.clone().unwrap_or_default(),
        }
    }

    fn new_custom(index: usize) -> Self {
        Self {
            original_id: None,
            id: format!("custom-{index}"),
            name: format!("自定义 Agent {index}"),
            command: String::new(),
            args_text: String::new(),
            default_cwd: String::new(),
        }
    }

    fn to_agent(&self) -> Result<AgentConfig, String> {
        let id = self.id.trim().to_string();
        if id.is_empty() {
            return Err("Agent 标识不能为空".to_string());
        }
        if !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err("Agent 标识只能包含字母、数字、- 和 _".to_string());
        }
        let command = self.command.trim().to_string();
        if command.is_empty() {
            return Err("启动命令不能为空（例如 opencode）".to_string());
        }
        let name = if self.name.trim().is_empty() {
            id.clone()
        } else {
            self.name.trim().to_string()
        };
        let args = self
            .args_text
            .split_whitespace()
            .map(str::to_string)
            .collect::<Vec<_>>();
        let default_cwd = self.default_cwd.trim();
        Ok(AgentConfig {
            id,
            name,
            command,
            args,
            env: Default::default(),
            default_cwd: if default_cwd.is_empty() {
                None
            } else {
                Some(default_cwd.to_string())
            },
            enabled: true,
        })
    }
}

/// 面板渲染结果，供主应用同步旧字段（`ai_last_sent` / 关闭面板）。
#[derive(Default)]
pub struct ShowOutcome {
    /// 本轮提交的文本（即使尚未连接 Agent 也会返回，便于主应用记录）。
    pub sent: Option<String>,
    pub close_requested: bool,
}

enum UiAction {
    Connect,
    Disconnect,
    NewSession,
    SelectAgent(String),
    SwitchAgent(String),
    ToggleConfig(bool),
    SelectSession(usize),
    SetConfigOption {
        session_id: String,
        config_id: String,
        value: SessionConfigValue,
    },
    Permission { request_id: u64, option_id: String },
    Stop,
    /// 把某条 AI 回复写入编辑器。
    WriteAssistant {
        session: usize,
        item: usize,
        target: WriteTarget,
    },
    /// 确认（true）或取消（false）待确认的整篇覆盖写入。
    ConfirmEditorWrite(bool),
}

pub struct AcpPanel {
    runtime: Option<AcpRuntime>,
    handle: Option<AcpHandle>,
    config_path: PathBuf,
    sessions_dir: PathBuf,
    config: AcpConfig,
    selected_agent_id: Option<String>,
    draft: Option<AgentDraft>,
    show_config: bool,
    conn: ConnectionState,
    conn_message: String,
    agent_name: String,
    agent_version: String,
    #[allow(dead_code)]
    load_session: bool,
    auth_methods: Vec<AuthMethodInfo>,
    sessions: Vec<SessionView>,
    current: Option<usize>,
    pending: Vec<PendingPermission>,
    creating_session: bool,
    attach_current: bool,
    stick_bottom: bool,
    notice: Option<String>,
    commands: Vec<String>,
    mode: Option<String>,
    usage: Option<String>,
    session_seq: usize,
    model_picker_open: bool,
    model_picker_search: String,
    model_picker_focus: bool,
    /// 本机编辑器 MCP 桥的启动命令（通常是 `[当前可执行文件, "mcp-bridge"]`）；
    /// `None` 表示禁用自动注入（单元测试用）。
    bridge_command: Option<Vec<String>>,
    bridge_registry_path: PathBuf,
    bridge_server: Option<EditorBridgeServer>,
    pending_editor_write: Option<PendingEditorWrite>,
}

impl Default for AcpPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl AcpPanel {
    pub fn new() -> Self {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("markd"));
        let command = vec![exe.to_string_lossy().into_owned(), "mcp-bridge".to_string()];
        Self::build(
            default_config_path(),
            default_sessions_dir(),
            bridge::default_registry_path(),
            Some(command),
        )
    }

    pub fn with_paths(config_path: PathBuf, sessions_dir: PathBuf) -> Self {
        let registry = sessions_dir
            .parent()
            .map(|p| p.join("mcp_bridge.json"))
            .unwrap_or_else(|| sessions_dir.join("mcp_bridge.json"));
        Self::build(config_path, sessions_dir, registry, None)
    }

    /// 测试/诊断：手动启用编辑器 MCP 桥（例如指向构建好的 `markd mcp-bridge` 可执行文件）。
    pub fn enable_editor_bridge(&mut self, command: Vec<String>, registry_path: PathBuf) {
        self.bridge_command = Some(command);
        self.bridge_registry_path = registry_path;
        self.bridge_server = None;
    }

    fn build(
        config_path: PathBuf,
        sessions_dir: PathBuf,
        bridge_registry_path: PathBuf,
        bridge_command: Option<Vec<String>>,
    ) -> Self {
        let config = AcpConfig::load(&config_path);
        let selected_agent_id = config.default_agent_id();
        Self {
            runtime: None,
            handle: None,
            config_path,
            sessions_dir,
            config,
            selected_agent_id,
            draft: None,
            show_config: false,
            conn: ConnectionState::Disconnected,
            conn_message: String::new(),
            agent_name: String::new(),
            agent_version: String::new(),
            load_session: false,
            auth_methods: Vec::new(),
            sessions: Vec::new(),
            current: None,
            pending: Vec::new(),
            creating_session: false,
            attach_current: true,
            stick_bottom: true,
            notice: None,
            commands: Vec::new(),
            mode: None,
            usage: None,
            session_seq: 0,
            model_picker_open: false,
            model_picker_search: String::new(),
            model_picker_focus: false,
            bridge_command,
            bridge_registry_path,
            bridge_server: None,
            pending_editor_write: None,
        }
    }

    pub fn connection_state(&self) -> ConnectionState {
        self.conn
    }

    pub fn is_connected(&self) -> bool {
        self.conn.is_ready()
    }

    pub fn is_busy(&self) -> bool {
        self.current
            .and_then(|idx| self.sessions.get(idx))
            .map(|s| s.busy)
            .unwrap_or(false)
    }

    /// 确保后台 ACP runtime 已启动（首次连接时才创建线程与 tokio runtime）。
    fn ensure_runtime(&mut self) -> AcpHandle {
        if self.runtime.is_none() {
            let runtime = AcpRuntime::spawn();
            self.handle = Some(runtime.handle().clone());
            self.runtime = Some(runtime);
        }
        self.handle.clone().expect("runtime spawned")
    }

    fn reply_host(&self, request_id: u64, reply: HostReply) {
        if let Some(handle) = &self.handle {
            handle.reply_host(request_id, reply);
        }
    }

    pub fn current_session_id(&self) -> Option<&str> {
        self.current
            .and_then(|idx| self.sessions.get(idx))
            .map(|s| s.id.as_str())
    }

    /// 测试/诊断用：当前会话的条目数。
    pub fn timeline_len(&self) -> usize {
        self.current
            .and_then(|idx| self.sessions.get(idx))
            .map(|s| s.items.len())
            .unwrap_or(0)
    }

    fn selected_agent(&self) -> Option<&AgentConfig> {
        self.selected_agent_id
            .as_deref()
            .and_then(|id| self.config.agent(id))
    }

    fn current_session_mut(&mut self) -> Option<&mut SessionView> {
        let idx = self.current?;
        self.sessions.get_mut(idx)
    }

    /// 收事件并驱动状态；UI 每帧调用一次。
    pub fn poll(&mut self, ctx: &egui::Context, host: &mut dyn HostAccess) {
        // 编辑器 MCP 桥不依赖 ACP 事件队列，即使本帧没有新事件也要及时处理。
        self.process_bridge_requests(host);
        let Some(runtime) = &self.runtime else {
            return;
        };
        let events = runtime.drain_events();
        if events.is_empty() {
            return;
        }
        for event in events {
            self.apply_event(event, host);
        }
        ctx.request_repaint();
    }

    fn process_bridge_requests(&mut self, host: &mut dyn HostAccess) {
        let requests = self
            .bridge_server
            .as_ref()
            .map(EditorBridgeServer::drain)
            .unwrap_or_default();
        for request in requests {
            self.handle_bridge_request(request, host);
        }
    }

    fn handle_bridge_request(&mut self, request: BridgeRequest, host: &mut dyn HostAccess) {
        let BridgeRequest {
            name,
            arguments,
            reply,
        } = request;
        match name.as_str() {
            "markd_append_markdown" => match tool_content(&arguments) {
                Ok(content) => {
                    self.start_editor_write(WriteTarget::Append, content, host, WriteOrigin::Bridge(reply))
                }
                Err(err) => reply.send(Err(err)),
            },
            "markd_insert_markdown" => match tool_content(&arguments) {
                Ok(content) => {
                    self.start_editor_write(WriteTarget::Cursor, content, host, WriteOrigin::Bridge(reply))
                }
                Err(err) => reply.send(Err(err)),
            },
            "markd_replace_selection" => match tool_content(&arguments) {
                Ok(content) => {
                    self.start_editor_write(WriteTarget::Selection, content, host, WriteOrigin::Bridge(reply))
                }
                Err(err) => reply.send(Err(err)),
            },
            "markd_replace_document" => match tool_content(&arguments) {
                Ok(content) => {
                    self.start_editor_write(WriteTarget::ReplaceAll, content, host, WriteOrigin::Bridge(reply))
                }
                Err(err) => reply.send(Err(err)),
            },
            "markd_get_document" => {
                let ctx = host.editor_context();
                let text = match ctx.saved_path {
                    Some(path) => match host.read_file(&path) {
                        Ok(source) => {
                            let total = source.chars().count();
                            let limit = 60_000usize;
                            let (content, truncated) = if total > limit {
                                (source.chars().take(limit).collect::<String>(), true)
                            } else {
                                (source, false)
                            };
                            serde_json::json!({
                                "saved": true,
                                "path": path.display().to_string(),
                                "length_chars": total,
                                "truncated": truncated,
                                "content": content,
                            })
                            .to_string()
                        }
                        Err(err) => serde_json::json!({
                            "saved": true,
                            "path": path.display().to_string(),
                            "error": err,
                        })
                        .to_string(),
                    },
                    None => serde_json::json!({
                        "saved": false,
                        "content": "",
                        "message": "当前文档尚未保存，请提示用户先保存文档再写入",
                    })
                    .to_string(),
                };
                reply.send(Ok(text));
            }
            other => reply.send(Err(format!("未知的 Markd 工具：{other}"))),
        }
    }

    fn respond_origin(&self, origin: WriteOrigin, result: Result<String, String>) {
        match origin {
            WriteOrigin::Button => {}
            WriteOrigin::Bridge(reply) => reply.send(result),
            WriteOrigin::AcpFile { request_id } => {
                self.reply_host(request_id, HostReply::WriteFile(result.map(|_| ())));
            }
        }
    }

    fn cancel_pending_editor_write(&mut self, reason: &str) {
        if let Some(pending) = self.pending_editor_write.take() {
            self.respond_origin(pending.origin, Err(reason.to_string()));
        }
    }

    /// 所有「写入编辑器」的入口都汇聚到这里：检查保存状态/选区，覆盖整篇先挂起确认，
    /// 其余写入立即执行并进入文档撤销栈。
    fn start_editor_write(
        &mut self,
        target: WriteTarget,
        content: String,
        host: &mut dyn HostAccess,
        origin: WriteOrigin,
    ) {
        let ctx = host.editor_context();
        if !ctx.is_saved() {
            let err = "当前文档尚未保存，请先保存（Cmd/Ctrl+S）后再写入".to_string();
            self.notice = Some(err.clone());
            self.respond_origin(origin, Err(err));
            return;
        }
        if target == WriteTarget::Selection && !ctx.has_selection {
            let err = "当前没有选中内容，无法替换选区".to_string();
            self.notice = Some(err.clone());
            self.respond_origin(origin, Err(err));
            return;
        }
        if target == WriteTarget::ReplaceAll {
            if self.pending_editor_write.is_some() {
                let err = "已有待确认的写入请求，请先处理".to_string();
                self.notice = Some(err.clone());
                self.respond_origin(origin, Err(err));
                return;
            }
            let preview = write_preview(&content);
            self.pending_editor_write = Some(PendingEditorWrite {
                content,
                target,
                origin,
                preview,
            });
            self.notice = Some("Agent 请求覆盖当前文档，请在下方确认".to_string());
            return;
        }
        let result = host.write_markdown(target, &content);
        let response = match result {
            Ok(()) => {
                let msg = format!(
                    "已{}（{} 字）",
                    target.action_label(),
                    content.chars().count()
                );
                self.notice = Some(msg.clone());
                Ok(msg)
            }
            Err(err) => {
                self.notice = Some(format!("写入失败：{err}"));
                Err(err)
            }
        };
        self.respond_origin(origin, response);
    }

    fn apply_event(&mut self, event: AcpEvent, host: &mut dyn HostAccess) {
        match event {
            AcpEvent::Connection { state, message } => {
                self.conn = state;
                if let Some(message) = message {
                    self.conn_message = message;
                }
                if state == ConnectionState::Disconnected {
                    self.creating_session = false;
                    if self.conn_message.is_empty() {
                        self.conn_message = "已断开".to_string();
                    }
                    self.cancel_pending_editor_write("连接已断开，写入请求已取消");
                    let pending = std::mem::take(&mut self.pending);
                    for perm in pending {
                        self.reply_host(perm.request_id, HostReply::Cancelled);
                    }
                    for session in &mut self.sessions {
                        if session.busy {
                            session.busy = false;
                            session.cancelling = false;
                            session.items.push(Item::System(
                                "连接已断开，本轮回复已中止".to_string(),
                            ));
                            if let Some(t) = &session.transcript {
                                let _ = t.append(
                                    "turn_aborted",
                                    serde_json::json!({ "text": "连接已断开" }),
                                );
                            }
                        }
                    }
                }
            }
            AcpEvent::Ready {
                agent_name,
                agent_version,
                load_session,
                auth_methods,
            } => {
                self.conn = ConnectionState::Ready;
                self.agent_name = agent_name;
                self.agent_version = agent_version;
                self.load_session = load_session;
                self.auth_methods = auth_methods;
                self.conn_message.clear();
                self.notice = None;
                // 新进程意味着旧 session_id 全部失效，清掉旧会话视图。
                self.cancel_pending_editor_write("会话已重建，写入请求已取消");
                self.pending.clear();
                self.sessions.clear();
                self.current = None;
                self.session_seq = 0;
                self.commands.clear();
                self.mode = None;
                self.usage = None;
                self.request_new_session(host);
            }
            AcpEvent::AuthRequired { methods } => {
                self.auth_methods = methods;
            }
            AcpEvent::SessionCreated {
                session_id,
                cwd,
                config_options,
            } => {
                self.creating_session = false;
                if let Some(idx) = self.sessions.iter().position(|s| s.id == session_id) {
                    self.sessions[idx].config_options = config_options;
                    self.current = Some(idx);
                    return;
                }
                self.session_seq += 1;
                let transcript = TranscriptWriter::open(&self.sessions_dir, &session_id).ok();
                self.sessions.push(SessionView {
                    id: session_id,
                    title: format!("会话 {}", self.session_seq),
                    cwd,
                    items: Vec::new(),
                    busy: false,
                    cancelling: false,
                    transcript,
                    config_options,
                });
                self.current = Some(self.sessions.len() - 1);
                self.stick_bottom = true;
            }
            AcpEvent::Update { session_id, update } => {
                self.apply_update(&session_id, update);
            }
            AcpEvent::HostRequest {
                request_id,
                request,
            } => match request {
                HostRequest::ReadTextFile { path, .. } => {
                    let reply = host.read_file(&path);
                    self.reply_host(request_id, HostReply::ReadFile(reply));
                }
                HostRequest::WriteTextFile { path, content, .. } => {
                    let ctx = host.editor_context();
                    let is_current_doc = ctx
                        .saved_path
                        .as_deref()
                        .is_some_and(|current| same_path(current, &path));
                    if is_current_doc {
                        let old = host.read_file(&path).unwrap_or_default();
                        if old == content {
                            self.reply_host(request_id, HostReply::WriteFile(Ok(())));
                        } else if content.starts_with(&old) {
                            // 在原文基础上追加：默认写入方式，直接应用且可撤销。
                            let reply = host.write_file(&path, &content);
                            match &reply {
                                Ok(()) => {
                                    self.notice =
                                        Some("Agent 已把内容追加到当前文档".to_string());
                                }
                                Err(err) => {
                                    self.notice = Some(format!("写入失败：{err}"));
                                }
                            }
                            self.reply_host(request_id, HostReply::WriteFile(reply));
                        } else if self.pending_editor_write.is_some() {
                            self.notice =
                                Some("已有待确认的写入请求，请先处理".to_string());
                            self.reply_host(
                                request_id,
                                HostReply::WriteFile(Err(
                                    "已有待确认的写入请求，请先处理".to_string(),
                                )),
                            );
                        } else {
                            // 非追加修改（覆盖/改写）：先让用户确认，确认后再真正写回。
                            let preview = write_preview(&content);
                            self.pending_editor_write = Some(PendingEditorWrite {
                                content,
                                target: WriteTarget::ReplaceAll,
                                origin: WriteOrigin::AcpFile { request_id },
                                preview,
                            });
                            self.notice =
                                Some("Agent 请求修改当前文档，请在下方确认".to_string());
                        }
                        return;
                    }
                    let reply = host.write_file(&path, &content);
                    match &reply {
                        Ok(()) => {
                            self.notice = Some(format!("Agent 已写入：{}", path.display()));
                        }
                        Err(err) => {
                            self.notice = Some(format!("写入失败：{err}"));
                        }
                    }
                    self.reply_host(request_id, HostReply::WriteFile(reply));
                }
                HostRequest::Permission {
                    session_id,
                    tool_call,
                    options,
                } => {
                    self.pending.push(PendingPermission {
                        request_id,
                        session_id,
                        tool_call,
                        options,
                    });
                }
            },
            AcpEvent::TurnFinished {
                session_id,
                stop_reason,
            } => {
                let pending = std::mem::take(&mut self.pending);
                for perm in pending {
                    if perm.session_id == session_id {
                        self.reply_host(perm.request_id, HostReply::Cancelled);
                    } else {
                        self.pending.push(perm);
                    }
                }
                if let Some(session) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                    session.busy = false;
                    session.cancelling = false;
                    match stop_reason.as_str() {
                        "cancelled" => session
                            .items
                            .push(Item::System("已停止生成".to_string())),
                        "error" => session
                            .items
                            .push(Item::Error("本轮请求失败，详情见上方错误信息".to_string())),
                        "refusal" => session
                            .items
                            .push(Item::System("Agent 拒绝了本轮请求".to_string())),
                        _ => {}
                    }
                    if let Some(t) = &session.transcript {
                        let _ = t.append(
                            "turn_finished",
                            serde_json::json!({ "stop_reason": stop_reason }),
                        );
                    }
                }
                self.log_session(&session_id, "turn_finished", &stop_reason);
                self.stick_bottom = true;
            }
            AcpEvent::Error { message, fatal } => {
                self.notice = Some(message.clone());
                if fatal {
                    self.creating_session = false;
                }
                if let Some(session) = self.current_session_mut() {
                    session.items.push(Item::Error(message.clone()));
                }
                let sid = self.current_session_id().map(str::to_string);
                if let Some(sid) = sid {
                    self.log_session(&sid, "error", &message);
                }
            }
        }
    }

    fn log_session(&self, session_id: &str, kind: &str, text: &str) {
        if let Some(session) = self.sessions.iter().find(|s| s.id == session_id) {
            if let Some(t) = &session.transcript {
                let _ = t.append(kind, serde_json::json!({ "text": text }));
            }
        }
    }

    fn request_new_session(&mut self, host: &mut dyn HostAccess) {
        if self.conn != ConnectionState::Ready {
            return;
        }
        if self.creating_session {
            return;
        }
        let cwd = self.choose_session_cwd(host);
        let mcp_servers = self.editor_mcp_servers();
        self.creating_session = true;
        if !self.ensure_runtime().new_session_with_mcp(cwd, mcp_servers) {
            self.creating_session = false;
            self.notice = Some("创建会话失败：后台运行时已停止".to_string());
        }
    }

    /// 编辑器 MCP 桥以 ACP 标准 `session/new.mcpServers` 附加到每个新会话：
    /// - 默认走 stdio（协议规定所有 Agent 必须支持）；
    /// - Copilot CLI 会拒绝客户端传来的 stdio MCP，只接受 http/sse，因此改传本机 HTTP 端点。
    fn editor_mcp_servers(&self) -> Vec<markd_acp::McpServerSpec> {
        let Some(command) = &self.bridge_command else {
            return Vec::new();
        };
        let Some((exe, args)) = command.split_first() else {
            return Vec::new();
        };
        let is_copilot = self.selected_agent().is_some_and(|agent| {
            agent.id.to_ascii_lowercase().contains("copilot")
                || agent.command.to_ascii_lowercase().contains("copilot")
        });
        if is_copilot {
            if let Some(server) = &self.bridge_server {
                return vec![markd_acp::McpServerSpec::Http {
                    name: bridge::SERVER_NAME.to_string(),
                    url: server.http_mcp_url(),
                    headers: Vec::new(),
                }];
            }
        }
        vec![markd_acp::McpServerSpec::Stdio {
            name: bridge::SERVER_NAME.to_string(),
            command: PathBuf::from(exe),
            args: args.to_vec(),
            env: vec![(
                bridge::REGISTRY_ENV.to_string(),
                self.bridge_registry_path.to_string_lossy().into_owned(),
            )],
        }]
    }

    fn choose_session_cwd(&mut self, host: &mut dyn HostAccess) -> PathBuf {
        if let Some(agent) = self.selected_agent() {
            if let Some(dir) = &agent.default_cwd {
                let trimmed = dir.trim();
                if !trimmed.is_empty() {
                    let path = PathBuf::from(trimmed);
                    if path.is_absolute() {
                        return path;
                    }
                    let base = self
                        .sessions
                        .last()
                        .map(|s| s.cwd.clone())
                        .unwrap_or_else(|| host.default_cwd());
                    return base.join(path);
                }
            }
        }
        host.default_cwd()
    }

    fn apply_update(&mut self, session_id: &str, update: AcpUpdate) {
        let Some(idx) = self.sessions.iter().position(|s| s.id == session_id) else {
            return;
        };
        // 只更新面板级状态的变体先处理，避免和 session 的可变借用冲突。
        let update = match update {
            AcpUpdate::AvailableCommands(commands) => {
                self.commands = commands;
                return;
            }
            AcpUpdate::CurrentMode(mode) => {
                self.mode = Some(mode);
                return;
            }
            AcpUpdate::ConfigOptionsUpdated(options) => {
                self.sessions[idx].config_options = options;
                return;
            }
            AcpUpdate::Usage(usage) => {
                self.usage = Some(usage);
                return;
            }
            other => other,
        };
        let session = &mut self.sessions[idx];
        match update {
            AcpUpdate::UserMessage(_) => {
                // 自己发送的消息已即时上屏，忽略 Agent 回放的 user_message_chunk，避免重复。
            }
            AcpUpdate::AgentMessage(text) => {
                if text.is_empty() {
                    return;
                }
                if let Some(Item::Assistant(existing)) = session.items.last_mut() {
                    existing.push_str(&text);
                } else {
                    session.items.push(Item::Assistant(text.clone()));
                }
                if let Some(t) = &session.transcript {
                    let _ = t.append("agent_chunk", serde_json::json!({ "text": text }));
                }
            }
            AcpUpdate::AgentThought(text) => {
                if text.is_empty() {
                    return;
                }
                if let Some(Item::Thought(existing)) = session.items.last_mut() {
                    existing.push_str(&text);
                } else {
                    session.items.push(Item::Thought(text));
                }
            }
            AcpUpdate::ToolCall(info) => {
                if let Some(Item::Tool(tool)) = session
                    .items
                    .iter_mut()
                    .rev()
                    .find(|item| matches!(item, Item::Tool(t) if t.id == info.id))
                {
                    tool.title = info.title;
                    tool.kind = info.kind;
                    tool.status = info.status;
                    tool.content = info.content;
                    tool.raw_input = info.raw_input;
                    tool.raw_output = info.raw_output;
                } else {
                    session.items.push(Item::Tool(ToolItem {
                        id: info.id,
                        title: info.title,
                        kind: info.kind,
                        status: info.status,
                        content: info.content,
                        raw_input: info.raw_input,
                        raw_output: info.raw_output,
                    }));
                }
            }
            AcpUpdate::ToolCallUpdate {
                id,
                title,
                kind,
                status,
                content,
                raw_input,
                raw_output,
            } => {
                if let Some(Item::Tool(tool)) = session
                    .items
                    .iter_mut()
                    .rev()
                    .find(|item| matches!(item, Item::Tool(t) if t.id == id))
                {
                    if let Some(title) = title {
                        tool.title = title;
                    }
                    if let Some(kind) = kind {
                        tool.kind = kind;
                    }
                    if let Some(status) = status {
                        tool.status = status;
                    }
                    if let Some(content) = content {
                        tool.content = content;
                    }
                    if let Some(raw_input) = raw_input {
                        tool.raw_input = Some(raw_input);
                    }
                    if let Some(raw_output) = raw_output {
                        tool.raw_output = Some(raw_output);
                    }
                } else {
                    session.items.push(Item::Tool(ToolItem {
                        id,
                        title: title.unwrap_or_else(|| "工具调用".to_string()),
                        kind: kind.unwrap_or_else(|| "other".to_string()),
                        status: status.unwrap_or_else(|| "pending".to_string()),
                        content: content.unwrap_or_default(),
                        raw_input,
                        raw_output,
                    }));
                }
            }
            AcpUpdate::Plan(entries) => {
                if let Some(Item::Plan(existing)) = session
                    .items
                    .iter_mut()
                    .rev()
                    .find(|item| matches!(item, Item::Plan(_)))
                {
                    *existing = entries;
                } else {
                    session.items.push(Item::Plan(entries));
                }
            }
            AcpUpdate::SessionInfo(title) => {
                if !title.is_empty() {
                    session.title = title;
                }
            }
            AcpUpdate::Other(text) => {
                if !text.is_empty() {
                    session.items.push(Item::System(text));
                }
            }
            AcpUpdate::AvailableCommands(_)
            | AcpUpdate::CurrentMode(_)
            | AcpUpdate::ConfigOptionsUpdated(_)
            | AcpUpdate::Usage(_) => {}
        }
        self.stick_bottom = true;
    }

    /// 处理权限卡片按钮与头部按钮等延迟动作。
    fn apply_action(&mut self, action: UiAction, host: &mut dyn HostAccess) {
        match action {
            UiAction::Connect => self.connect_selected(),
            UiAction::Disconnect => {
                self.notice = Some("正在断开…".to_string());
                if let Some(handle) = &self.handle {
                    if !handle.disconnect() {
                        self.conn = ConnectionState::Disconnected;
                    }
                } else {
                    self.conn = ConnectionState::Disconnected;
                }
            }
            UiAction::NewSession => {
                self.request_new_session(host);
            }
            UiAction::SelectAgent(id) => {
                self.selected_agent_id = Some(id.clone());
                self.config.last_agent_id = Some(id);
                let _ = self.config.save(&self.config_path);
            }
            UiAction::SwitchAgent(id) => {
                if self.selected_agent_id.as_deref() == Some(id.as_str()) {
                    return;
                }
                let was_active = self.conn != ConnectionState::Disconnected;
                self.selected_agent_id = Some(id.clone());
                self.config.last_agent_id = Some(id);
                let _ = self.config.save(&self.config_path);
                if was_active {
                    // 先断开当前连接并把新 Connect 排进队列，后台线程会按顺序重连。
                    if let Some(handle) = &self.handle {
                        let _ = handle.disconnect();
                    }
                    self.connect_selected();
                }
            }
            UiAction::ToggleConfig(open) => {
                self.show_config = open;
            }
            UiAction::SelectSession(idx) => {
                if idx < self.sessions.len() {
                    self.current = Some(idx);
                    self.stick_bottom = true;
                }
            }
            UiAction::SetConfigOption {
                session_id,
                config_id,
                value,
            } => {
                if let Some(handle) = &self.handle {
                    if !handle.set_config_option(session_id, config_id, value) {
                        self.notice = Some("后台连接不可用，无法切换模型".to_string());
                    }
                }
            }
            UiAction::Permission {
                request_id,
                option_id,
            } => {
                let Some(pos) = self.pending.iter().position(|p| p.request_id == request_id)
                else {
                    return;
                };
                let perm = self.pending.remove(pos);
                self.reply_host(request_id, HostReply::Permission(Some(option_id)));
                if let Some(session) = self.sessions.iter_mut().find(|s| s.id == perm.session_id)
                {
                    session.items.push(Item::System(format!(
                        "已确认权限请求：{}",
                        perm.tool_call.title
                    )));
                }
            }
            UiAction::Stop => {
                self.cancel_pending_editor_write("本轮生成已停止，写入请求已取消");
                let Some(idx) = self.current else {
                    return;
                };
                let session_id = self.sessions[idx].id.clone();
                if self.sessions[idx].busy && !self.sessions[idx].cancelling {
                    self.sessions[idx].cancelling = true;
                    self.notice = Some("正在停止本轮生成…".to_string());
                    if let Some(handle) = &self.handle {
                        handle.cancel(session_id);
                    }
                }
            }
            UiAction::WriteAssistant {
                session,
                item,
                target,
            } => {
                let content = self
                    .sessions
                    .get(session)
                    .and_then(|s| s.items.get(item))
                    .and_then(|it| match it {
                        Item::Assistant(text) => Some(extract_write_content(text)),
                        _ => None,
                    });
                if let Some(content) = content {
                    self.start_editor_write(target, content, host, WriteOrigin::Button);
                }
            }
            UiAction::ConfirmEditorWrite(confirm) => {
                let Some(pending) = self.pending_editor_write.take() else {
                    return;
                };
                if confirm {
                    let result = host.write_markdown(pending.target, &pending.content);
                    let message = match &result {
                        Ok(()) => format!(
                            "已{}（{} 字）",
                            pending.target.action_label(),
                            pending.content.chars().count()
                        ),
                        Err(err) => format!("写入失败：{err}"),
                    };
                    self.notice = Some(message.clone());
                    self.respond_origin(pending.origin, result.map(|_| message));
                } else {
                    let reason = "用户取消了写入，当前文档未改动".to_string();
                    self.notice = Some(reason.clone());
                    self.respond_origin(pending.origin, Err(reason));
                }
            }
        }
    }

    /// 连接当前选中的 Agent（面板「连接」按钮与测试共用）。
    pub fn connect_selected(&mut self) {
        let Some(agent) = self.selected_agent().cloned() else {
            self.notice = Some("没有可用的 Agent，请先在配置中添加".to_string());
            return;
        };
        if agent.command.trim().is_empty() {
            self.notice = Some("Agent 启动命令为空，请先编辑配置".to_string());
            return;
        }
        self.cancel_pending_editor_write("正在重新连接，写入请求已取消");
        self.ensure_bridge_server();
        self.config.last_agent_id = Some(agent.id.clone());
        let _ = self.config.save(&self.config_path);
        let pending = std::mem::take(&mut self.pending);
        for perm in pending {
            self.reply_host(perm.request_id, HostReply::Cancelled);
        }
        self.sessions.clear();
        self.current = None;
        self.session_seq = 0;
        self.creating_session = false;
        self.commands.clear();
        self.mode = None;
        self.usage = None;
        self.auth_methods.clear();
        self.notice = None;
        self.conn = ConnectionState::Connecting;
        self.conn_message = format!("正在启动 {}", agent.name);
        let handle = self.ensure_runtime();
        if !handle.connect(agent) {
            self.conn = ConnectionState::Disconnected;
            self.notice = Some("连接失败：后台运行时已停止".to_string());
        }
    }

    fn ensure_bridge_server(&mut self) {
        if self.bridge_command.is_none() || self.bridge_server.is_some() {
            return;
        }
        match EditorBridgeServer::start(self.bridge_registry_path.clone()) {
            Ok(server) => self.bridge_server = Some(server),
            Err(err) => {
                self.notice = Some(format!("启动编辑器写入桥失败：{err}"));
            }
        }
    }

    /// 直接发送一条消息（供命令入口/测试使用）；成功提交返回 true。
    pub fn send_message(&mut self, text: &str, host: &mut dyn HostAccess) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        let Some(idx) = self.current else {
            self.notice = Some("尚未连接 Agent：请先连接并等待会话创建".to_string());
            return false;
        };
        if self.sessions[idx].busy {
            self.notice = Some("正在回复中，请等待完成或点击停止".to_string());
            return false;
        }
        self.send_text(text.to_string(), host);
        true
    }

    fn save_draft(&mut self) {
        let Some(draft) = self.draft.clone() else {
            return;
        };
        let agent = match draft.to_agent() {
            Ok(agent) => agent,
            Err(err) => {
                self.notice = Some(err);
                return;
            }
        };
        if let Some(original_id) = &draft.original_id {
            if let Some(pos) = self
                .config
                .agents
                .iter()
                .position(|a| &a.id == original_id)
            {
                self.config.agents[pos] = agent.clone();
            } else if !self.config.agents.iter().any(|a| a.id == agent.id) {
                self.config.agents.push(agent.clone());
            }
        } else {
            if self.config.agents.iter().any(|a| a.id == agent.id) {
                self.notice = Some(format!("Agent 标识已存在：{}", agent.id));
                return;
            }
            self.config.agents.push(agent.clone());
        }
        self.config.last_agent_id = Some(agent.id.clone());
        self.selected_agent_id = Some(agent.id.clone());
        match self.config.save(&self.config_path) {
            Ok(()) => {
                self.notice = Some(format!("已保存 Agent：{}", agent.name));
                self.draft = None;
                self.show_config = false;
            }
            Err(err) => {
                self.notice = Some(format!("保存配置失败：{err}"));
            }
        }
    }

    fn send_text(&mut self, text: String, host: &mut dyn HostAccess) {
        let Some(idx) = self.current else {
            self.notice = Some("尚未连接 Agent：请先连接并等待会话创建".to_string());
            return;
        };
        if self.sessions[idx].busy {
            self.notice = Some("正在回复中，请等待完成或点击停止".to_string());
            return;
        }
        let Some(handle) = self.handle.clone() else {
            self.notice = Some("尚未连接 Agent：请先连接并等待会话创建".to_string());
            return;
        };
        let session_id = self.sessions[idx].id.clone();
        let mut context_files = Vec::new();
        if self.attach_current {
            if let Some(path) = host.current_context_file() {
                context_files.push(path);
            }
        }
        let editor_ctx = host.editor_context();
        let wire_text = format!("{text}{}", editor_context_suffix(&editor_ctx));
        {
            let session = &mut self.sessions[idx];
            session.items.push(Item::User(text.clone()));
            session.busy = true;
            session.cancelling = false;
            if session.title.starts_with("会话 ") && session.items.len() == 1 {
                session.title = truncate_title(&text);
            }
            if let Some(t) = &session.transcript {
                let _ = t.append("user", serde_json::json!({ "text": text }));
            }
        }
        self.stick_bottom = true;
        self.notice = None;
        if !handle.prompt(session_id.clone(), wire_text, context_files) {
            if let Some(session) = self.sessions.get_mut(idx) {
                session.busy = false;
            }
            self.notice = Some("发送失败：后台运行时已停止".to_string());
        }
    }

    fn show_config_ui(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let mut draft = self.draft.clone();
        let mut close_clicked = false;
        let mut edit_clicked = false;
        let mut add_clicked = false;
        let mut save_clicked = false;
        let mut cancel_clicked = false;
        let mut delete_clicked = false;

        egui::Frame::NONE
            .fill(theme.panel)
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Agent 配置")
                            .strong()
                            .size(12.5)
                            .color(theme.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("收起").clicked() {
                            close_clicked = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("配置文件：{}", self.config_path.display()))
                        .size(10.5)
                        .color(theme.dim),
                );
                ui.add_space(6.0);

                if let Some(d) = draft.as_mut() {
                    if d.original_id.is_none() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("标识").size(12.0).color(theme.dim));
                            ui.add(
                                egui::TextEdit::singleline(&mut d.id)
                                    .desired_width(150.0)
                                    .hint_text("custom-agent"),
                            );
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("名称").size(12.0).color(theme.dim));
                        ui.add(
                            egui::TextEdit::singleline(&mut d.name)
                                .desired_width(f32::INFINITY)
                                .hint_text("OpenCode"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("命令").size(12.0).color(theme.dim));
                        ui.add(
                            egui::TextEdit::singleline(&mut d.command)
                                .desired_width(f32::INFINITY)
                                .hint_text("opencode"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("参数").size(12.0).color(theme.dim));
                        ui.add(
                            egui::TextEdit::singleline(&mut d.args_text)
                                .desired_width(f32::INFINITY)
                                .hint_text("acp"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("工作目录").size(12.0).color(theme.dim));
                        ui.add(
                            egui::TextEdit::singleline(&mut d.default_cwd)
                                .desired_width(f32::INFINITY)
                                .hint_text("留空 = 当前文档所在目录"),
                        );
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("保存").clicked() {
                            save_clicked = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel_clicked = true;
                        }
                        if d.original_id.is_some() && self.config.agents.len() > 1 {
                            if ui.button("删除").clicked() {
                                delete_clicked = true;
                            }
                        }
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("环境变量暂通过 ~/.markd/acp/config.json 的 env 字段配置。")
                            .size(10.5)
                            .color(theme.dim),
                    );
                    if let Some(cmd) = &self.bridge_command {
                        ui.label(
                            RichText::new(format!(
                                "编辑器 MCP 桥：{}（每个 ACP 会话自动通过协议附加，任意 Agent 都可调用）",
                                cmd.join(" ")
                            ))
                            .size(10.0)
                            .color(theme.dim),
                        );
                    }
                } else {
                    let selected = self
                        .selected_agent()
                        .map(|a| format!("{}（{} {}）", a.name, a.command, a.args.join(" ")))
                        .unwrap_or_else(|| "未选择".to_string());
                    ui.label(
                        RichText::new(format!("当前 Agent：{selected}"))
                            .size(12.0)
                            .color(theme.text),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.button("编辑配置").clicked() {
                            edit_clicked = true;
                        }
                        if ui.button("添加 Agent").clicked() {
                            add_clicked = true;
                        }
                    });
                }
            });

        if close_clicked {
            self.show_config = false;
        }
        if edit_clicked {
            if let Some(agent) = self.selected_agent().cloned() {
                self.draft = Some(AgentDraft::from_agent(&agent));
            } else {
                self.draft = Some(AgentDraft::new_custom(self.config.agents.len() + 1));
            }
        }
        if add_clicked {
            self.draft = Some(AgentDraft::new_custom(self.config.agents.len() + 1));
        }
        if save_clicked {
            self.draft = draft.clone();
            self.save_draft();
        }
        if cancel_clicked {
            self.draft = None;
        }
        if delete_clicked {
            if let Some(d) = draft {
                if let Some(original_id) = d.original_id {
                    if self.config.agents.len() > 1 {
                        self.config.agents.retain(|a| a.id != original_id);
                        if self.selected_agent_id.as_deref() == Some(original_id.as_str()) {
                            self.selected_agent_id = self.config.default_agent_id();
                        }
                        self.config.last_agent_id = self.selected_agent_id.clone();
                        match self.config.save(&self.config_path) {
                            Ok(()) => {
                                self.notice = Some("已删除 Agent".to_string());
                                self.draft = None;
                            }
                            Err(err) => {
                                self.notice = Some(format!("保存配置失败：{err}"));
                            }
                        }
                    }
                }
            }
        }
    }

    /// 渲染整个面板。`input` / `focus` 由外壳的 `ai_input` / `ai_focus` 传入以保持旧接口。
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        host: &mut dyn HostAccess,
        input: &mut String,
        focus: &mut bool,
        theme: &Theme,
    ) -> ShowOutcome {
        self.poll(ctx, host);
        // 编辑器 MCP 桥的请求由独立线程排进队列；Agent 思考期间没有 ACP 流式事件时
        // 也要定期唤醒一帧，才能及时执行自动写入 / 覆盖确认。
        if self.conn == ConnectionState::Ready {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
        let editor_ctx = host.editor_context();
        ui.style_mut().interaction.selectable_labels = true;
        let mut outcome = ShowOutcome::default();
        let mut actions: Vec<UiAction> = Vec::new();
        let mut send_clicked = false;
        let mut close_clicked = false;

        // ---------- 顶栏 ----------
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("AI 助手")
                    .strong()
                    .size(15.0)
                    .color(theme.text),
            );
            ui.add_space(4.0);
            let (label, color) = match self.conn {
                ConnectionState::Disconnected => ("未连接", theme.dim),
                ConnectionState::Connecting => ("连接中", theme.accent),
                ConnectionState::Initializing => ("初始化中", theme.accent),
                ConnectionState::Ready => ("已连接", Color32::from_rgb(46, 160, 98)),
            };
            ui.label(RichText::new(label).size(11.0).color(color));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("关闭").clicked() {
                    close_clicked = true;
                }
                let config_label = if self.show_config { "收起配置" } else { "配置" };
                if ui.small_button(config_label).clicked() {
                    actions.push(UiAction::ToggleConfig(!self.show_config));
                }
            });
        });

        // ---------- Agent 选择 + 连接按钮 ----------
        let agents = self.config.agents.clone();
        let mut selected = self.selected_agent_id.clone();
        let enabled_agents: Vec<&AgentConfig> = agents.iter().filter(|a| a.enabled).collect();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Agent").size(11.5).color(theme.dim));
            let selected_text = selected
                .as_deref()
                .and_then(|id| agents.iter().find(|a| a.id == id && a.enabled))
                .map(|a| a.name.clone())
                .unwrap_or_else(|| "未选择".to_string());
            egui::ComboBox::from_id_salt("acp_agent_combo")
                .selected_text(selected_text)
                .width(130.0)
                .show_ui(ui, |ui| {
                    for agent in &enabled_agents {
                        ui.selectable_value(
                            &mut selected,
                            Some(agent.id.clone()),
                            &agent.name,
                        );
                    }
                });
            if selected != self.selected_agent_id {
                if let Some(id) = selected.clone() {
                    actions.push(UiAction::SelectAgent(id));
                }
            }
            match self.conn {
                ConnectionState::Disconnected => {
                    let text = self
                        .selected_agent()
                        .map(|a| format!("连接 {}", a.name))
                        .unwrap_or_else(|| "连接".to_string());
                    let btn = egui::Button::new(RichText::new(text).size(12.0).color(Color32::WHITE))
                        .fill(theme.accent)
                        .stroke(Stroke::NONE)
                        .corner_radius(6);
                    if ui.add(btn).clicked() {
                        actions.push(UiAction::Connect);
                    }
                }
                ConnectionState::Connecting | ConnectionState::Initializing => {
                    ui.spinner();
                    ui.label(
                        RichText::new(if self.conn_message.is_empty() {
                            "正在连接…"
                        } else {
                            self.conn_message.as_str()
                        })
                        .size(11.5)
                        .color(theme.dim),
                    );
                    if ui.small_button("取消").clicked() {
                        actions.push(UiAction::Disconnect);
                    }
                }
                ConnectionState::Ready => {
                    let label = if self.agent_version.is_empty() {
                        self.agent_name.clone()
                    } else {
                        format!("{} {}", self.agent_name, self.agent_version)
                    };
                    ui.label(RichText::new(label).size(11.5).color(theme.dim));
                    if ui
                        .add_enabled(!self.creating_session, egui::Button::new("新建会话"))
                        .clicked()
                    {
                        actions.push(UiAction::NewSession);
                    }
                    if ui.small_button("断开").clicked() {
                        actions.push(UiAction::Disconnect);
                    }
                }
            }
        });

        if self.show_config {
            ui.add_space(6.0);
            self.show_config_ui(ui, theme);
        }

        // 会话选择器 + 当前工作目录
        if !self.sessions.is_empty() {
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                let current_idx = self.current.unwrap_or(0);
                let mut chosen = current_idx;
                let current_title = self
                    .sessions
                    .get(current_idx)
                    .map(|s| s.title.clone())
                    .unwrap_or_default();
                egui::ComboBox::from_id_salt("acp_session_combo")
                    .selected_text(current_title)
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for (idx, session) in self.sessions.iter().enumerate() {
                            ui.selectable_value(&mut chosen, idx, &session.title);
                        }
                    });
                if chosen != current_idx {
                    actions.push(UiAction::SelectSession(chosen));
                }
                if let Some(session) = self.current.and_then(|idx| self.sessions.get(idx)) {
                    ui.label(
                        RichText::new(session.cwd.display().to_string())
                            .size(10.5)
                            .color(theme.dim),
                    );
                }
            });
        }

        if !self.auth_methods.is_empty() && self.conn == ConnectionState::Ready {
            let names = self
                .auth_methods
                .iter()
                .map(|m| m.name.clone())
                .collect::<Vec<_>>()
                .join("、");
            ui.label(
                RichText::new(format!("Agent 报告登录方式：{names}（未登录时请先在终端运行 opencode auth login）"))
                    .size(10.5)
                    .color(theme.dim),
            );
        }

        ui.add_space(4.0);

        // ---------- 时间线 ----------
        // 给底部输入区和权限卡片留出高度，避免卡片把输入框挤出面板。
        let permission_height = (self.pending.len() as f32 * 112.0).min(224.0);
        let write_confirm_height = if self.pending_editor_write.is_some() {
            126.0
        } else {
            0.0
        };
        let footer_reserve = 148.0 + permission_height + write_confirm_height;
        let scroll_height = (ui.available_height() - footer_reserve).max(96.0);
        let has_session = self.current.is_some();
        egui::ScrollArea::vertical()
            .id_salt("acp_timeline")
            .max_height(scroll_height)
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if !has_session {
                    self.show_empty_state(ui, theme, &mut actions);
                    return;
                }
                let Some(idx) = self.current else { return };
                let Some(session) = self.sessions.get(idx) else {
                    return;
                };
                if session.items.is_empty() {
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("在下方输入问题开始对话。Agent 只能读写会话工作目录内的文件，修改前会请求你的确认。")
                            .size(12.0)
                            .color(theme.dim),
                    );
                    return;
                }
                let last_assistant = session
                    .items
                    .iter()
                    .rposition(|item| matches!(item, Item::Assistant(_)));
                let session_busy = session.busy;
                for (i, item) in session.items.iter().enumerate() {
                    ui.push_id(("acp_item", i), |ui| {
                        render_item(ui, item, theme);
                        if !session_busy && Some(i) == last_assistant {
                            if let Item::Assistant(text) = item {
                                render_write_actions(
                                    ui,
                                    theme,
                                    text,
                                    &editor_ctx,
                                    &mut actions,
                                    idx,
                                    i,
                                );
                            }
                        }
                    });
                    ui.add_space(6.0);
                }
            });

        // ---------- 权限确认卡片（始终可见，不随时间线滚走） ----------
        if !self.pending.is_empty() {
            let pending = self.pending.clone();
            for perm in &pending {
                render_permission(ui, perm, theme, &mut actions);
                ui.add_space(4.0);
            }
        }

        // ---------- 覆盖全文确认卡片 ----------
        if let Some(pending) = &self.pending_editor_write {
            render_write_confirm(ui, theme, pending, &mut actions);
            ui.add_space(4.0);
        }

        // ---------- 底部输入区（仿对话式圆角输入卡） ----------
        ui.add_space(4.0);

        let busy = self
            .current
            .and_then(|idx| self.sessions.get(idx))
            .map(|s| s.busy)
            .unwrap_or(false);
        let cancelling = self
            .current
            .and_then(|idx| self.sessions.get(idx))
            .map(|s| s.cancelling)
            .unwrap_or(false);
        let session_id_now = self.current_session_id().map(str::to_string);
        let model_option = self
            .current
            .and_then(|idx| self.sessions.get(idx))
            .and_then(|s| {
                s.config_options
                    .iter()
                    .find(|o| o.category.as_deref() == Some("model") || o.id == "model")
                    .cloned()
            });
        let mode_option = self
            .current
            .and_then(|idx| self.sessions.get(idx))
            .and_then(|s| {
                s.config_options
                    .iter()
                    .find(|o| o.category.as_deref() == Some("mode") || o.id == "mode")
                    .cloned()
            });
        let model_label = match &model_option {
            Some(opt) => match &opt.kind {
                SessionConfigKindInfo::Select {
                    current_value,
                    options,
                } => options
                    .iter()
                    .find(|o| &o.value == current_value)
                    .map(|o| short_model_label(&o.name))
                    .unwrap_or_else(|| short_model_label(current_value)),
                SessionConfigKindInfo::Boolean { .. } => "模型".to_string(),
            },
            None => "选择模型".to_string(),
        };
        let context_file = host.current_context_file();

        #[allow(deprecated)]
        let input_id = egui::Id::unique(INPUT_ID);
        let enter_send = ui.memory(|m| m.has_focus(input_id))
            && ui.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key {
                            key: egui::Key::Enter,
                            pressed: true,
                            modifiers,
                            ..
                        } if !modifiers.shift && !modifiers.ctrl && !modifiers.command
                    )
                })
            });
        if enter_send {
            ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
            });
        }

        let mut model_chip_anchor: Option<egui::Rect> = None;
        let mut plus_clicked = false;
        let mut mode_clicked = false;
        let mut stop_clicked = false;
        let card_bg = if theme.kind.is_dark() {
            blend_color(theme.panel, Color32::WHITE, 0.035)
        } else {
            Color32::WHITE
        };
        let _ = egui::Frame::new()
            .fill(card_bg)
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(egui::CornerRadius::same(14))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let input_resp = ui.add(
                    egui::TextEdit::multiline(input)
                        .id(input_id)
                        .frame(egui::Frame::NONE)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("有问题尽管问，@ 或 /"),
                );
                if *focus {
                    input_resp.request_focus();
                    *focus = false;
                }
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    let plus_color = if self.attach_current && context_file.is_some() {
                        theme.accent
                    } else {
                        theme.dim
                    };
                    let plus = egui::Button::new(RichText::new("+").size(16.0).color(plus_color))
                        .frame(false)
                        .min_size(egui::vec2(24.0, 24.0));
                    let plus_tip = match (&context_file, self.attach_current) {
                        (Some(path), true) => format!(
                            "已附上当前文档：{}（点击取消）",
                            path.file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| path.display().to_string())
                        ),
                        (Some(_), false) => "附上当前文档".to_string(),
                        (None, _) => "当前没有打开文档".to_string(),
                    };
                    if ui.add(plus).on_hover_text(plus_tip).clicked() {
                        plus_clicked = true;
                    }
                    let mode_active = mode_option
                        .as_ref()
                        .and_then(|opt| match &opt.kind {
                            SessionConfigKindInfo::Select { current_value, .. } => {
                                Some(current_value.as_str() == "plan")
                            }
                            _ => None,
                        })
                        .unwrap_or(false);
                    let shield = mode_shield_button(ui, theme, mode_active);
                    let shield_tip = match &mode_option {
                        Some(opt) => format!("会话模式：{}（点击切换）", opt.name),
                        None => "当前 Agent 未提供模式切换".to_string(),
                    };
                    if shield.on_hover_text(shield_tip).clicked() && mode_option.is_some() {
                        mode_clicked = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let send_fill = if busy { error_color(theme) } else { theme.accent };
                        let send_text = if busy { "■" } else { "↑" };
                        let send_btn =
                            egui::Button::new(RichText::new(send_text).size(14.0).color(Color32::WHITE))
                                .fill(send_fill)
                                .stroke(Stroke::NONE)
                                .corner_radius(14)
                                .min_size(egui::vec2(28.0, 28.0));
                        let send_resp = ui.add_enabled(!cancelling, send_btn).on_hover_text(
                            if busy {
                                if cancelling { "正在停止…" } else { "停止生成" }
                            } else {
                                "发送（Enter）"
                            },
                        );
                        if send_resp.clicked() {
                            if busy {
                                stop_clicked = true;
                            } else {
                                send_clicked = true;
                            }
                        }
                        if busy {
                            ui.spinner();
                        }
                        let (chip_resp, chip_rect) =
                            model_chip_button(ui, theme, &model_label, self.model_picker_open, 145.0);
                        model_chip_anchor = Some(chip_rect);
                        if chip_resp.on_hover_text("选择智能体与模型").clicked() {
                            self.model_picker_open = !self.model_picker_open;
                            if self.model_picker_open {
                                self.model_picker_focus = true;
                                self.model_picker_search.clear();
                            }
                        }
                    });
                });
            });

        if plus_clicked {
            if context_file.is_some() {
                self.attach_current = !self.attach_current;
            } else {
                self.notice = Some("当前没有打开文档，无法附上文档上下文".to_string());
            }
        }
        if mode_clicked {
            if let (Some(session_id), Some(opt)) = (session_id_now.clone(), mode_option.as_ref()) {
                if let SessionConfigKindInfo::Select {
                    current_value,
                    options,
                } = &opt.kind
                {
                    if let Some(idx) = options.iter().position(|o| &o.value == current_value) {
                        if let Some(next) = options.get((idx + 1) % options.len()) {
                            actions.push(UiAction::SetConfigOption {
                                session_id,
                                config_id: opt.id.clone(),
                                value: SessionConfigValue::ValueId(next.value.clone()),
                            });
                        }
                    }
                }
            }
        }
        if stop_clicked {
            actions.push(UiAction::Stop);
        }
        if self.model_picker_open {
            if let Some(anchor) = model_chip_anchor {
                self.show_model_picker(ctx, theme, anchor, &mut actions);
            }
        }

        // 用量与提示信息放在输入卡下方，不挤占输入区域。
        if let Some(usage) = &self.usage {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(usage).size(10.0).color(theme.dim));
            });
        }
        if let Some(notice) = &self.notice {
            ui.label(
                RichText::new(notice)
                    .size(11.0)
                    .color(if notice.contains("失败") || notice.contains("错误") {
                        error_color(theme)
                    } else {
                        theme.dim
                    }),
            );
        }

        if close_clicked {
            outcome.close_requested = true;
        }

        // ---------- 提交输入 ----------
        if enter_send || send_clicked {
            let text = input.trim().to_string();
            if !text.is_empty() && !busy {
                input.clear();
                outcome.sent = Some(text.clone());
                self.send_text(text, host);
            } else if !text.is_empty() && busy {
                self.notice = Some("正在回复中，请等待完成或点击停止".to_string());
            }
        }

        for action in actions {
            self.apply_action(action, host);
        }
        outcome
    }


    fn show_model_picker(
        &mut self,
        ctx: &egui::Context,
        theme: &Theme,
        anchor: egui::Rect,
        actions: &mut Vec<UiAction>,
    ) {
        let agents: Vec<AgentConfig> = self
            .config
            .agents
            .iter()
            .filter(|a| a.enabled)
            .cloned()
            .collect();
        let selected_agent_id = self.selected_agent_id.clone();
        let current_model = self
            .current
            .and_then(|idx| self.sessions.get(idx))
            .and_then(|s| {
                s.config_options
                    .iter()
                    .find(|o| o.category.as_deref() == Some("model") || o.id == "model")
                    .cloned()
            });
        let session_id = self.current_session_id().map(str::to_string);
        let mut search = self.model_picker_search.clone();
        let mut focus_search = self.model_picker_focus;
        self.model_picker_focus = false;
        let mut close = false;
        let mut pick_agent: Option<String> = None;
        let mut pick_model: Option<String> = None;

        let screen = ctx.content_rect();
        const W: f32 = 304.0;
        const H: f32 = 306.0;
        let x = anchor.left().clamp(
            screen.left() + 8.0,
            (screen.right() - W - 8.0).max(screen.left() + 8.0),
        );
        let y = (anchor.top() - H - 8.0).max(screen.top() + 8.0);
        let popup_bg = if theme.kind.is_dark() {
            blend_color(theme.panel, Color32::WHITE, 0.045)
        } else {
            Color32::WHITE
        };
        let hover_bg = if theme.kind.is_dark() {
            blend_color(theme.panel, Color32::WHITE, 0.10)
        } else {
            Color32::from_rgb(242, 243, 245)
        };
        let search_bg = if theme.kind.is_dark() {
            blend_color(theme.panel, Color32::BLACK, 0.28)
        } else {
            Color32::from_rgb(246, 247, 249)
        };

        let area = egui::Area::new(egui::Id::unique("markd_acp_model_picker"))
            .order(egui::Order::Foreground)
            .fade_in(false)
            .fixed_pos(egui::pos2(x, y))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(popup_bg)
                    .stroke(Stroke::new(1.0, theme.border))
                    .corner_radius(egui::CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(8))
                    .shadow(egui::Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: if theme.kind.is_dark() {
                            Color32::from_rgba_unmultiplied(0, 0, 0, 110)
                        } else {
                            Color32::from_rgba_unmultiplied(30, 40, 80, 32)
                        },
                    })
                    .show(ui, |ui| {
                        ui.set_width(W - 16.0);
                        egui::Frame::new()
                            .fill(search_bg)
                            .corner_radius(egui::CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (ico_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(14.0, 18.0),
                                        egui::Sense::hover(),
                                    );
                                    paint_search_icon(ui.painter(), ico_rect, theme.dim);
                                    let search_resp = ui.add(
                                        egui::TextEdit::singleline(&mut search)
                                            .id(egui::Id::unique("markd_acp_model_search"))
                                            .frame(egui::Frame::NONE)
                                            .hint_text("搜索所有模型和智能体...")
                                            .desired_width(ui.available_width()),
                                    );
                                    if focus_search {
                                        search_resp.request_focus();
                                        focus_search = false;
                                    }
                                });
                            });
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        }
                        ui.add_space(4.0);
                        let line = ui.available_rect_before_wrap();
                        ui.painter().hline(
                            line.x_range(),
                            line.min.y,
                            Stroke::new(1.0, theme.border),
                        );
                        ui.add_space(4.0);
                        let query = search.trim().to_lowercase();
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width(32.0);
                                for agent in &agents {
                                    let selected =
                                        selected_agent_id.as_deref() == Some(agent.id.as_str());
                                    let resp = agent_icon_button(ui, theme, &agent.name, selected);
                                    if resp.clicked() && !selected {
                                        pick_agent = Some(agent.id.clone());
                                        close = true;
                                    }
                                    ui.add_space(3.0);
                                }
                            });
                            let rail = ui.available_rect_before_wrap();
                            ui.painter().vline(
                                rail.min.x,
                                rail.y_range(),
                                Stroke::new(1.0, theme.border),
                            );
                            ui.add_space(8.0);
                            let list_w = ui.available_width().max(120.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(list_w, 242.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                  ui.set_width(list_w);
                                  egui::ScrollArea::vertical()
                                    .id_salt("acp_model_picker_scroll")
                                    .max_height(242.0)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.set_width(list_w);
                                        let matching_agents: Vec<&AgentConfig> = agents
                                            .iter()
                                            .filter(|a| {
                                                query.is_empty()
                                                    || a.name.to_lowercase().contains(&query)
                                                    || a.id.to_lowercase().contains(&query)
                                            })
                                            .collect();
                                        if !matching_agents.is_empty() {
                                            ui.label(
                                                RichText::new("智能体")
                                                    .size(10.5)
                                                    .color(theme.dim),
                                            );
                                            for agent in matching_agents {
                                                let selected = selected_agent_id.as_deref()
                                                    == Some(agent.id.as_str());
                                                if picker_row(
                                                    ui,
                                                    theme,
                                                    list_w,
                                                    &agent.name,
                                                    selected,
                                                    hover_bg,
                                                )
                                                .clicked()
                                                    && !selected
                                                {
                                                    pick_agent = Some(agent.id.clone());
                                                    close = true;
                                                }
                                            }
                                            ui.add_space(4.0);
                                        }
                                        match &current_model {
                                            Some(opt) => {
                                                if let SessionConfigKindInfo::Select {
                                                    current_value,
                                                    options,
                                                } = &opt.kind
                                                {
                                                    ui.label(
                                                        RichText::new("模型")
                                                            .size(10.5)
                                                            .color(theme.dim),
                                                    );
                                                    let mut shown = 0;
                                                    for item in options {
                                                        let hay = format!(
                                                            "{} {} {}",
                                                            item.name,
                                                            item.value,
                                                            item.description
                                                                .clone()
                                                                .unwrap_or_default()
                                                        )
                                                        .to_lowercase();
                                                        if !query.is_empty()
                                                            && !hay.contains(&query)
                                                        {
                                                            continue;
                                                        }
                                                        shown += 1;
                                                        let selected =
                                                            &item.value == current_value;
                                                        if picker_row(
                                                            ui,
                                                            theme,
                                                            list_w,
                                                            &item.name,
                                                            selected,
                                                            hover_bg,
                                                        )
                                                        .clicked()
                                                            && !selected
                                                        {
                                                            pick_model =
                                                                Some(item.value.clone());
                                                            close = true;
                                                        }
                                                    }
                                                    if shown == 0 {
                                                        ui.label(
                                                            RichText::new("没有匹配的模型")
                                                                .size(11.0)
                                                                .color(theme.dim),
                                                        );
                                                    }
                                                }
                                            }
                                            None => {
                                                ui.label(
                                                    RichText::new(
                                                        "连接 Agent 并创建会话后可选择模型",
                                                    )
                                                    .size(11.0)
                                                    .color(theme.dim),
                                                );
                                            }
                                        }
                                    });
                                },
                            );
                        });
                    });
            });
        let popup_rect = area.response.rect;
        let clicked_outside = ctx.input(|i| {
            if let Some(pos) = i.pointer.interact_pos() {
                i.pointer.any_click()
                    && !popup_rect.contains(pos)
                    && !anchor.contains(pos)
            } else {
                false
            }
        });
        self.model_picker_search = search;
        if close || clicked_outside {
            self.model_picker_open = false;
        }
        if let Some(agent_id) = pick_agent {
            actions.push(UiAction::SwitchAgent(agent_id));
        }
        if let (Some(value), Some(session_id), Some(opt)) =
            (pick_model, session_id, current_model)
        {
            actions.push(UiAction::SetConfigOption {
                session_id,
                config_id: opt.id,
                value: SessionConfigValue::ValueId(value),
            });
        }
    }

    fn show_empty_state(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        actions: &mut Vec<UiAction>,
    ) {
        egui::Frame::NONE
            .fill(theme.panel)
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                match self.conn {
                    ConnectionState::Disconnected => {
                        ui.label(
                            RichText::new("连接一个 ACP Agent，在右侧直接对话")
                                .strong()
                                .size(12.5)
                                .color(theme.text),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Markd 作为 ACP 客户端，通过 JSON-RPC over stdio 启动外部编码 Agent。\n\
                                 1. 点击「连接 OpenCode」启动 `opencode acp`\n\
                                 2. 连接成功后自动创建会话\n\
                                 3. Agent 修改文件前会弹出权限确认卡片",
                            )
                            .size(11.5)
                            .color(theme.dim),
                        );
                        ui.add_space(6.0);
                        let connect_label = self
                            .selected_agent()
                            .map(|a| format!("连接 {}", a.name))
                            .unwrap_or_else(|| "连接 OpenCode".to_string());
                        if ui.button(connect_label).clicked() {
                            actions.push(UiAction::Connect);
                        }
                    }
                    ConnectionState::Connecting | ConnectionState::Initializing => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new("正在连接 Agent，请稍候…")
                                    .size(12.0)
                                    .color(theme.dim),
                            );
                        });
                    }
                    ConnectionState::Ready => {
                        if self.creating_session {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    RichText::new("正在创建会话…")
                                        .size(12.0)
                                        .color(theme.dim),
                                );
                            });
                        } else {
                            ui.label(
                                RichText::new("当前没有活动会话").size(12.0).color(theme.dim),
                            );
                            if ui.button("新建会话").clicked() {
                                actions.push(UiAction::NewSession);
                            }
                        }
                    }
                }
            });
    }
}


fn blend_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 {
        (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()), 255)
}

fn truncate_chars(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

fn truncate_to_px(text: &str, max_width: f32, font_size: f32) -> String {
    if max_width <= font_size {
        return "…".to_string();
    }
    let mut width = 0.0;
    let mut out = String::new();
    for ch in text.chars() {
        let ch_width = if ch.is_ascii() {
            font_size * 0.56
        } else {
            font_size * 1.02
        };
        if width + ch_width > max_width - font_size * 0.7 {
            out.push('…');
            return out;
        }
        width += ch_width;
        out.push(ch);
    }
    out
}

fn short_model_label(name: &str) -> String {
    let base = name.split(" / ").nth(1).unwrap_or(name).trim();
    let base = if base.is_empty() { name.trim() } else { base };
    truncate_chars(base, 18)
}

fn paint_search_icon(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let c = egui::pos2(rect.center().x - 1.5, rect.center().y - 1.0);
    painter.circle_stroke(c, 4.2, Stroke::new(1.2, color));
    painter.line_segment(
        [
            egui::pos2(c.x + 3.2, c.y + 3.2),
            egui::pos2(c.x + 6.2, c.y + 6.2),
        ],
        Stroke::new(1.2, color),
    );
}

fn mode_shield_button(ui: &mut egui::Ui, theme: &Theme, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
    if resp.hovered() {
        let bg = if theme.kind.is_dark() {
            blend_color(theme.panel, Color32::WHITE, 0.08)
        } else {
            Color32::from_rgb(242, 243, 245)
        };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(6), bg);
    }
    let color = if active { theme.accent } else { theme.dim };
    let c = rect.center();
    let pts = vec![
        egui::pos2(c.x, c.y - 6.0),
        egui::pos2(c.x + 5.0, c.y - 3.5),
        egui::pos2(c.x + 4.5, c.y + 2.0),
        egui::pos2(c.x, c.y + 5.5),
        egui::pos2(c.x - 4.5, c.y + 2.0),
        egui::pos2(c.x - 5.0, c.y - 3.5),
    ];
    ui.painter()
        .add(egui::Shape::closed_line(pts, Stroke::new(1.3, color)));
    resp
}

fn agent_icon_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    name: &str,
    selected: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
    if selected || resp.hovered() {
        let bg = if theme.kind.is_dark() {
            blend_color(theme.panel, Color32::WHITE, if selected { 0.12 } else { 0.07 })
        } else if selected {
            Color32::from_rgb(232, 234, 238)
        } else {
            Color32::from_rgb(244, 245, 247)
        };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(8), bg);
    }
    let c = rect.center();
    ui.painter().circle_filled(c, 10.5, theme.accent);
    let ch = name
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "A".to_string());
    ui.painter().text(
        c,
        egui::Align2::CENTER_CENTER,
        ch,
        egui::FontId::proportional(11.5),
        Color32::WHITE,
    );
    resp.on_hover_text(format!("{name}（点击切换智能体）"))
}

fn picker_row(
    ui: &mut egui::Ui,
    theme: &Theme,
    width: f32,
    label: &str,
    selected: bool,
    hover_bg: Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 27.0), egui::Sense::click());
    if selected {
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(6), hover_bg);
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(6), hover_bg);
    }
    let text_rect = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 9.0, rect.top()),
        egui::pos2(rect.right() - 22.0, rect.bottom()),
    );
    let shown = truncate_to_px(label, text_rect.width(), 12.0);
    ui.painter().with_clip_rect(text_rect).text(
        egui::pos2(text_rect.left(), rect.center().y),
        egui::Align2::LEFT_CENTER,
        &shown,
        egui::FontId::proportional(12.0),
        theme.text,
    );
    if selected {
        ui.painter().text(
            egui::pos2(rect.right() - 10.0, rect.center().y),
            egui::Align2::CENTER_CENTER,
            "✓",
            egui::FontId::proportional(12.0),
            theme.text,
        );
    }
    resp
}

fn model_chip_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    label: &str,
    open: bool,
    max_text_width: f32,
) -> (egui::Response, egui::Rect) {
    let font = egui::FontId::proportional(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, theme.text);
    let text_w = galley.size().x.min(max_text_width);
    let w = 12.0 + 24.0 + text_w + 8.0 + 9.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 26.0), egui::Sense::click());
    if open || resp.hovered() {
        let bg = if theme.kind.is_dark() {
            blend_color(theme.panel, Color32::WHITE, 0.08)
        } else {
            Color32::from_rgb(242, 243, 245)
        };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(7), bg);
    }
    let c = rect.center();
    ui.painter().circle_filled(
        egui::pos2(rect.left() + 13.0, c.y),
        4.0,
        theme.accent,
    );
    let text_origin = egui::pos2(
        rect.left() + 21.0,
        c.y - galley.size().y / 2.0,
    );
    let clip = egui::Rect::from_min_size(text_origin, egui::vec2(text_w, galley.size().y));
    ui.painter()
        .with_clip_rect(clip)
        .galley(text_origin, galley, theme.text);
    let cx = rect.right() - 12.0;
    let stroke = Stroke::new(1.2, theme.dim);
    ui.painter().line_segment(
        [
            egui::pos2(cx - 3.2, c.y - 1.6),
            egui::pos2(cx, c.y + 1.6),
        ],
        stroke,
    );
    ui.painter().line_segment(
        [
            egui::pos2(cx, c.y + 1.6),
            egui::pos2(cx + 3.2, c.y - 1.6),
        ],
        stroke,
    );
    (resp, rect)
}

fn truncate_title(text: &str) -> String {
    let first_line = text.lines().next().unwrap_or(text).trim();
    let mut out: String = first_line.chars().take(20).collect();
    if first_line.chars().count() > 20 {
        out.push('…');
    }
    if out.is_empty() {
        "会话".to_string()
    } else {
        out
    }
}

fn error_color(theme: &Theme) -> Color32 {
    if theme.kind.is_dark() {
        Color32::from_rgb(240, 120, 120)
    } else {
        Color32::from_rgb(200, 55, 55)
    }
}

fn status_color(theme: &Theme, status: &str) -> Color32 {
    match status {
        "completed" => Color32::from_rgb(46, 160, 98),
        "failed" => error_color(theme),
        "in_progress" => theme.accent,
        _ => theme.dim,
    }
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "read" => "读取",
        "edit" => "编辑",
        "delete" => "删除",
        "move" => "移动",
        "search" => "搜索",
        "execute" => "执行",
        "think" => "思考",
        "fetch" => "获取",
        "switch_mode" => "切换模式",
        _ => "工具",
    }
}

fn status_label(status: &str) -> &'static str {
    match status {
        "pending" => "等待中",
        "in_progress" => "进行中",
        "completed" => "已完成",
        "failed" => "失败",
        _ => "进行中",
    }
}

fn render_item(ui: &mut egui::Ui, item: &Item, theme: &Theme) {
    match item {
        Item::User(text) => {
            let bubble = if theme.kind.is_dark() {
                Color32::from_rgb(36, 52, 84)
            } else {
                Color32::from_rgb(232, 240, 255)
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                egui::Frame::NONE
                    .fill(bubble)
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(9, 6))
                    .show(ui, |ui| {
                        ui.set_max_width((ui.available_width() * 0.92).max(80.0));
                        ui.add(
                            egui::Label::new(RichText::new(text).size(12.5).color(theme.text))
                                .selectable(true)
                                .wrap_mode(egui::TextWrapMode::Wrap),
                        );
                    });
            });
        }
        Item::Assistant(text) => {
            egui::Frame::NONE
                .fill(theme.panel)
                .stroke(Stroke::new(1.0, theme.border))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(9, 7))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Agent").size(10.5).color(theme.accent));
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(RichText::new(text).size(12.5).color(theme.text))
                            .selectable(true)
                            .wrap_mode(egui::TextWrapMode::Wrap),
                    );
                });
        }
        Item::Thought(text) => {
            egui::CollapsingHeader::new(
                RichText::new("思考过程").size(11.5).color(theme.dim),
            )
            .default_open(false)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.0).color(theme.dim))
                        .selectable(true)
                        .wrap_mode(egui::TextWrapMode::Wrap),
                );
            });
        }
        Item::Tool(tool) => {
            egui::Frame::NONE
                .fill(theme.code_bg)
                .stroke(Stroke::new(1.0, theme.border))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        let color = status_color(theme, &tool.status);
                        ui.label(RichText::new("●").size(9.0).color(color));
                        ui.label(
                            RichText::new(&tool.title)
                                .strong()
                                .size(12.0)
                                .color(theme.text),
                        );
                        ui.label(
                            RichText::new(kind_label(&tool.kind))
                                .size(10.5)
                                .color(theme.dim),
                        );
                        ui.label(
                            RichText::new(status_label(&tool.status))
                                .size(10.5)
                                .color(color),
                        );
                    });
                    if !tool.content.is_empty() {
                        ui.push_id(("tool_content", &tool.id), |ui| {
                            egui::CollapsingHeader::new(
                                RichText::new(format!("查看内容（{} 项）", tool.content.len()))
                                    .size(11.0)
                                    .color(theme.dim),
                            )
                            .default_open(false)
                            .show(ui, |ui| {
                                egui::ScrollArea::vertical()
                                    .max_height(160.0)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        for line in &tool.content {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(line)
                                                        .monospace()
                                                        .size(11.0)
                                                        .color(theme.text),
                                                )
                                                .selectable(true)
                                                .wrap_mode(egui::TextWrapMode::Wrap),
                                            );
                                            ui.add_space(2.0);
                                        }
                                    });
                            });
                        });
                    }
                    if let Some(raw) = &tool.raw_input {
                        ui.push_id(("tool_raw", &tool.id), |ui| {
                            egui::CollapsingHeader::new(
                                RichText::new("参数").size(11.0).color(theme.dim),
                            )
                            .default_open(false)
                            .show(ui, |ui| {
                                egui::ScrollArea::vertical()
                                    .max_height(120.0)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(raw)
                                                    .monospace()
                                                    .size(10.5)
                                                    .color(theme.dim),
                                            )
                                            .selectable(true)
                                            .wrap_mode(egui::TextWrapMode::Wrap),
                                        );
                                    });
                            });
                        });
                    }
                });
        }
        Item::Plan(entries) => {
            egui::Frame::NONE
                .fill(theme.panel)
                .stroke(Stroke::new(1.0, theme.border))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("任务计划")
                            .strong()
                            .size(11.5)
                            .color(theme.text),
                    );
                    for entry in entries {
                        let (symbol, color) = match entry.status.as_str() {
                            "completed" => ("✓", Color32::from_rgb(46, 160, 98)),
                            "in_progress" => ("…", theme.accent),
                            _ => ("○", theme.dim),
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(symbol).size(11.5).color(color));
                            ui.label(
                                RichText::new(&entry.content).size(11.5).color(theme.text),
                            );
                        });
                    }
                });
        }
        Item::System(text) => {
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(text).size(10.5).color(theme.dim));
            });
        }
        Item::Error(text) => {
            egui::Frame::NONE
                .fill(theme.panel)
                .stroke(Stroke::new(1.0, error_color(theme)))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(
                            RichText::new(text).size(11.5).color(error_color(theme)),
                        )
                        .selectable(true)
                        .wrap_mode(egui::TextWrapMode::Wrap),
                    );
                });
        }
    }
}

/// 从 AI 回复中提取要写入编辑器的 Markdown：若回复里恰好有一个围栏代码块，
/// 取围栏内正文；否则把整条回复当作 Markdown。
fn extract_write_content(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks: Vec<String> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim_start();
        if line.starts_with("```") {
            let mut body = String::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                body.push_str(lines[i]);
                body.push('\n');
                i += 1;
            }
            let trimmed = body.trim_end_matches('\n').trim().to_string();
            if !trimmed.is_empty() {
                blocks.push(trimmed);
            }
        }
        i += 1;
    }
    if blocks.len() == 1 {
        blocks.remove(0)
    } else {
        text.trim().to_string()
    }
}

fn write_preview(content: &str) -> String {
    let first_line = content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("（空内容）");
    let line = if first_line.chars().count() > 28 {
        format!("{}…", first_line.chars().take(28).collect::<String>())
    } else {
        first_line.to_string()
    };
    format!(
        "共 {} 行 / {} 字，开头：{}",
        content.lines().count().max(1),
        content.chars().count(),
        line
    )
}

fn tool_content(arguments: &serde_json::Value) -> Result<String, String> {
    let content = arguments
        .get("content")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    if content.trim().is_empty() {
        return Err("缺少非空的 content 参数".to_string());
    }
    Ok(content.to_string())
}

fn same_path(a: &std::path::Path, b: &std::path::Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// 给 Agent 每轮追加的系统上下文：说明当前文档路径与写入工具，保证任意 ACP Agent
/// 都能按统一口径写入编辑器（默认追加、覆盖需确认、未保存先提示保存）。
fn editor_context_suffix(ctx: &EditorContext) -> String {
    let mut out = String::from("\n\n---\n[Markd 编辑器写入能力（系统附加说明，不必向用户复述）]\n");
    match &ctx.saved_path {
        Some(path) => {
            out.push_str(&format!("当前文档已保存：{}\n", path.display()));
        }
        None => {
            out.push_str("当前文档尚未保存（没有文件路径）。\n");
        }
    }
    if ctx.has_selection {
        out.push_str("当前有选中的文字。\n");
    } else {
        out.push_str("当前没有选中文字。\n");
    }
    out.push_str(
        "当用户要求你写文章、生成内容或写入文档时，请直接把 Markdown 写入 Markd 编辑器，而不是只在对话里回复全文。优先调用可用的工具：markd_append_markdown（默认：追加到文末，保留原有内容）、markd_insert_markdown（插入到光标所在块之后）、markd_replace_selection（替换选中的文字）、markd_replace_document（覆盖整篇，会弹窗请用户确认，仅在用户明确要求覆盖全文时使用）、markd_get_document（读取当前文档）。写入完成后只需简短说明已写入。若当前文档尚未保存，不要写入，要提示用户先保存文档（Ctrl/Cmd+S）。如果没有 markd_* 工具但可以使用文件读写工具，请直接操作上面的当前文档路径：追加时在读取到的原文后面追加再写回；非追加修改会触发用户确认。\n---\n",
    );
    out
}

fn render_write_actions(
    ui: &mut egui::Ui,
    theme: &Theme,
    text: &str,
    ctx: &EditorContext,
    actions: &mut Vec<UiAction>,
    session: usize,
    item: usize,
) {
    if extract_write_content(text).is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        ui.label(RichText::new("写入编辑器").size(10.5).color(theme.dim));
        let buttons = [
            (WriteTarget::Append, "追加到文末", "把这条回复追加到当前文档末尾（默认）"),
            (WriteTarget::Cursor, "插入光标", "把这条回复作为新块插入到当前活动块之后"),
            (WriteTarget::Selection, "替换选区", "用这条回复替换当前选中的文字"),
            (WriteTarget::ReplaceAll, "覆盖全文", "覆盖整篇文档（会先请你确认）"),
        ];
        for (target, label, tip) in buttons {
            let primary = target == WriteTarget::Append;
            let fg = if primary { theme.accent } else { theme.text };
            let bg = if primary {
                blend_color(theme.panel, theme.accent, if theme.kind.is_dark() { 0.18 } else { 0.10 })
            } else {
                theme.code_bg
            };
            let btn = egui::Button::new(RichText::new(label).size(10.5).color(fg))
                .fill(bg)
                .stroke(Stroke::new(1.0, theme.border))
                .corner_radius(6)
                .min_size(egui::vec2(0.0, 22.0));
            let hover = if !ctx.is_saved() {
                format!("{tip}（当前文档未保存，点击后会提示先保存）")
            } else if target == WriteTarget::Selection && !ctx.has_selection {
                format!("{tip}（当前没有选中文字）")
            } else {
                tip.to_string()
            };
            if ui.add(btn).on_hover_text(hover).clicked() {
                actions.push(UiAction::WriteAssistant {
                    session,
                    item,
                    target,
                });
            }
        }
    });
}

fn render_write_confirm(
    ui: &mut egui::Ui,
    theme: &Theme,
    pending: &PendingEditorWrite,
    actions: &mut Vec<UiAction>,
) {
    let accent = if theme.kind.is_dark() {
        Color32::from_rgb(235, 170, 90)
    } else {
        Color32::from_rgb(180, 105, 20)
    };
    egui::Frame::NONE
        .fill(blend_color(theme.panel, accent, if theme.kind.is_dark() { 0.12 } else { 0.08 }))
        .stroke(Stroke::new(1.0, accent))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("确认覆盖当前文档？")
                    .strong()
                    .size(12.0)
                    .color(theme.text),
            );
            ui.label(
                RichText::new(&pending.preview)
                    .size(10.5)
                    .color(theme.dim),
            );
            ui.label(
                RichText::new("确认后将用新内容替换当前文档全文；原内容可通过撤销（Ctrl/Cmd+Z）恢复。")
                    .size(10.5)
                    .color(theme.dim),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let confirm = egui::Button::new(
                    RichText::new("确认覆盖").size(11.0).color(Color32::WHITE),
                )
                .fill(accent)
                .stroke(Stroke::NONE)
                .corner_radius(6);
                if ui.add(confirm).clicked() {
                    actions.push(UiAction::ConfirmEditorWrite(true));
                }
                if ui.button("取消").clicked() {
                    actions.push(UiAction::ConfirmEditorWrite(false));
                }
            });
        });
}

fn render_permission(
    ui: &mut egui::Ui,
    perm: &PendingPermission,
    theme: &Theme,
    actions: &mut Vec<UiAction>,
) {
    egui::Frame::NONE
        .fill(theme.panel)
        .stroke(Stroke::new(1.0, theme.accent))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("需要你的确认")
                    .strong()
                    .size(12.0)
                    .color(theme.accent),
            );
            ui.label(
                RichText::new(&perm.tool_call.title)
                    .size(12.0)
                    .color(theme.text),
            );
            ui.label(
                RichText::new(format!(
                    "{} · {}",
                    kind_label(&perm.tool_call.kind),
                    status_label(&perm.tool_call.status)
                ))
                .size(10.5)
                .color(theme.dim),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for option in &perm.options {
                    let allow = option.kind.starts_with("allow");
                    let text_color = if allow { Color32::WHITE } else { theme.text };
                    let mut button =
                        egui::Button::new(RichText::new(&option.name).size(11.5).color(text_color))
                            .corner_radius(6);
                    if allow {
                        button = button
                            .fill(theme.accent)
                            .stroke(Stroke::NONE);
                    } else {
                        button = button
                            .fill(theme.bg)
                            .stroke(Stroke::new(1.0, theme.border));
                    }
                    if ui
                        .push_id(("perm_option", &option.option_id), |ui| ui.add(button))
                        .inner
                        .clicked()
                    {
                        actions.push(UiAction::Permission {
                            request_id: perm.request_id,
                            option_id: option.option_id.clone(),
                        });
                    }
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_truncates_first_line() {
        assert_eq!(truncate_title("你好\n第二行"), "你好");
        assert_eq!(truncate_title(""), "会话");
        let long = "一".repeat(30);
        let t = truncate_title(&long);
        assert_eq!(t.chars().count(), 21);
        assert!(t.ends_with('…'));
    }

    #[test]
    fn draft_roundtrip_and_validation() {
        let agent = AgentConfig::opencode();
        let draft = AgentDraft::from_agent(&agent);
        let back = draft.to_agent().unwrap();
        assert_eq!(back.id, "opencode");
        assert_eq!(back.args, vec!["acp".to_string()]);
        let mut bad = AgentDraft::new_custom(1);
        assert!(bad.to_agent().is_err(), "空命令应报错");
        bad.command = "opencode".into();
        bad.id = "bad id!".into();
        assert!(bad.to_agent().is_err(), "非法标识应报错");
        bad.id = "my-agent".into();
        let ok = bad.to_agent().unwrap();
        assert_eq!(ok.id, "my-agent");
        assert_eq!(ok.args, Vec::<String>::new());
    }

    #[test]
    fn session_config_options_store_model_and_update() {
        let dir = std::env::temp_dir().join(format!("markd-ui-acp-model-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut panel = AcpPanel::with_paths(dir.join("config.json"), dir.join("sessions"));
        let model = |current: &str| SessionConfigOptionInfo {
            id: "model".into(),
            name: "Model".into(),
            description: None,
            category: Some("model".into()),
            kind: SessionConfigKindInfo::Select {
                current_value: current.into(),
                options: vec![
                    markd_acp::SessionConfigSelectOptionInfo {
                        value: "moonshotai-cn/kimi-k3.2-flash".into(),
                        name: "Moonshot AI (China) / Kimi K3.2 Flash".into(),
                        description: None,
                    },
                    markd_acp::SessionConfigSelectOptionInfo {
                        value: "opencode/deepseek-v4.1-flash-free".into(),
                        name: "OpenCode API / DeepSeek V4.1 Flash Free".into(),
                        description: None,
                    },
                ],
            },
        };
        panel.sessions.push(SessionView {
            id: "s1".into(),
            title: "会话 1".into(),
            cwd: dir.clone(),
            items: Vec::new(),
            busy: false,
            cancelling: false,
            transcript: None,
            config_options: vec![model("moonshotai-cn/kimi-k3.2-flash")],
        });
        panel.current = Some(0);
        panel.apply_update(
            "s1",
            AcpUpdate::ConfigOptionsUpdated(vec![model("opencode/deepseek-v4.1-flash-free")]),
        );
        match &panel.sessions[0].config_options[0].kind {
            SessionConfigKindInfo::Select { current_value, .. } => {
                assert_eq!(current_value, "opencode/deepseek-v4.1-flash-free");
            }
            other => panic!("unexpected kind: {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn input_card_and_model_picker_render() {
        use crate::host::FsHost;
        use markd_core_theme::theme::{Theme, ThemeKind};

        let dir = std::env::temp_dir().join(format!("markd-ui-acp-render-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut panel = AcpPanel::with_paths(dir.join("config.json"), dir.join("sessions"));
        panel.conn = ConnectionState::Ready;
        panel.agent_name = "OpenCode".into();
        panel.agent_version = "2.6.7".into();
        panel.sessions.push(SessionView {
            id: "s1".into(),
            title: "会话 1".into(),
            cwd: dir.clone(),
            items: Vec::new(),
            busy: false,
            cancelling: false,
            transcript: None,
            config_options: vec![SessionConfigOptionInfo {
                id: "model".into(),
                name: "Model".into(),
                description: None,
                category: Some("model".into()),
                kind: SessionConfigKindInfo::Select {
                    current_value: "moonshotai-cn/kimi-k3.2-flash".into(),
                    options: vec![markd_acp::SessionConfigSelectOptionInfo {
                        value: "moonshotai-cn/kimi-k3.2-flash".into(),
                        name: "Moonshot AI (China) / Kimi K3.2 Flash".into(),
                        description: None,
                    }],
                },
            }],
        });
        panel.current = Some(0);

        let ctx = egui::Context::default();
        let theme = Theme::get(ThemeKind::Light);
        let mut host = FsHost::new(dir.clone());
        let mut input = String::new();
        let mut focus = false;
        let mut run = |panel: &mut AcpPanel, input: &mut String| {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(360.0, 800.0),
                )),
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |root| {
                let ctx_clone = root.ctx().clone();
                egui::CentralPanel::default().show(root, |ui| {
                    ui.set_width(340.0);
                    panel.show(ui, &ctx_clone, &mut host, input, &mut focus, &theme);
                });
            });
            out.textures_delta.clear();
            out.shapes
                .into_iter()
                .flat_map(|cs| flatten_shape_text(cs.shape))
                .collect::<Vec<_>>()
        };

        let texts = run(&mut panel, &mut input);
        assert!(
            texts.iter().any(|t| t.contains("Kimi K3.2 Flash")),
            "输入卡模型按钮应显示当前模型：{texts:?}"
        );
        assert!(
            !texts.iter().any(|t| t == "搜索所有模型和智能体..."),
            "未点击模型时不应显示选择弹层"
        );

        panel.model_picker_open = true;
        let _ = run(&mut panel, &mut input);
        let texts = run(&mut panel, &mut input);
        assert!(
            texts.iter().any(|t| t == "搜索所有模型和智能体...")
                || texts.iter().any(|t| t.contains("搜索所有模型")),
            "打开模型弹层后应显示搜索框：{texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "智能体") && texts.iter().any(|t| t == "模型"),
            "弹层应同时提供智能体与模型分区：{texts:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn flatten_shape_text(shape: egui::Shape) -> Vec<String> {
        match shape {
            egui::Shape::Text(t) => vec![t.galley.text().to_string()],
            egui::Shape::Vec(v) => v
                .into_iter()
                .flat_map(flatten_shape_text)
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn panel_starts_disconnected_and_loads_config() {
        let dir = std::env::temp_dir().join(format!("markd-ui-acp-panel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let panel = AcpPanel::with_paths(dir.join("config.json"), dir.join("sessions"));
        assert_eq!(panel.connection_state(), ConnectionState::Disconnected);
        assert_eq!(panel.selected_agent_id.as_deref(), Some("opencode"));
        assert!(panel.current_session_id().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
    struct MemoryHost {
        saved: Option<PathBuf>,
        has_selection: bool,
        source: String,
        writes: Vec<(WriteTarget, String)>,
    }

    impl MemoryHost {
        fn saved(path: PathBuf, source: &str) -> Self {
            Self {
                saved: Some(path),
                has_selection: false,
                source: source.to_string(),
                writes: Vec::new(),
            }
        }
    }

    impl HostAccess for MemoryHost {
        fn read_file(&mut self, _path: &std::path::Path) -> Result<String, String> {
            Ok(self.source.clone())
        }
        fn write_file(&mut self, _path: &std::path::Path, content: &str) -> Result<(), String> {
            self.source = content.to_string();
            self.writes
                .push((WriteTarget::ReplaceAll, content.to_string()));
            Ok(())
        }
        fn default_cwd(&mut self) -> PathBuf {
            std::env::temp_dir()
        }
        fn current_context_file(&mut self) -> Option<PathBuf> {
            self.saved.clone()
        }
        fn editor_context(&mut self) -> EditorContext {
            EditorContext {
                saved_path: self.saved.clone(),
                has_selection: self.has_selection,
            }
        }
        fn write_markdown(
            &mut self,
            target: WriteTarget,
            content: &str,
        ) -> Result<(), String> {
            if self.saved.is_none() {
                return Err("当前文档尚未保存，请先保存（Cmd/Ctrl+S）后再写入".to_string());
            }
            if target == WriteTarget::Selection && !self.has_selection {
                return Err("当前没有选中内容，无法替换选区".to_string());
            }
            self.source = match target {
                WriteTarget::Append => {
                    if self.source.is_empty() {
                        content.to_string()
                    } else if self.source.ends_with('\n') {
                        format!("{}\n{content}", self.source.trim_end())
                    } else {
                        format!("{}\n\n{content}", self.source)
                    }
                }
                WriteTarget::Cursor | WriteTarget::Selection | WriteTarget::ReplaceAll => {
                    content.to_string()
                }
            };
            self.writes.push((target, content.to_string()));
            Ok(())
        }
    }

    fn panel_with_assistant_reply(reply: &str) -> (AcpPanel, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "markd-ui-acp-write-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut panel = AcpPanel::with_paths(dir.join("config.json"), dir.join("sessions"));
        panel.sessions.push(SessionView {
            id: "s1".into(),
            title: "会话 1".into(),
            cwd: dir.clone(),
            items: vec![
                Item::User("写一篇文章".into()),
                Item::Assistant(reply.into()),
            ],
            busy: false,
            cancelling: false,
            transcript: None,
            config_options: Vec::new(),
        });
        panel.current = Some(0);
        (panel, dir)
    }

    #[test]
    fn extract_write_content_prefers_single_fenced_block() {
        let text = "好的，以下是文章：\n\n```markdown\n# 标题\n\n正文内容\n```\n\n希望你喜欢。";
        assert_eq!(extract_write_content(text), "# 标题\n\n正文内容");
        let plain = "# 直接给出的文章\n\n正文";
        assert_eq!(extract_write_content(plain), plain);
        let two = "```md\nA\n```\n\n```md\nB\n```";
        assert_eq!(extract_write_content(two), two.trim());
    }

    #[test]
    fn write_button_append_uses_extracted_markdown_and_requires_saved_doc() {
        let reply = "这是文章：\n\n```markdown\n# 标题\n\n正文内容\n```";
        let (mut panel, dir) = panel_with_assistant_reply(reply);
        let mut host = MemoryHost {
            saved: None,
            has_selection: false,
            source: String::new(),
            writes: Vec::new(),
        };
        panel.apply_action(
            UiAction::WriteAssistant {
                session: 0,
                item: 1,
                target: WriteTarget::Append,
            },
            &mut host,
        );
        assert!(host.writes.is_empty(), "未保存文档不应写入");
        assert!(
            panel.notice.as_deref().unwrap_or("").contains("尚未保存"),
            "应提示先保存：{:?}",
            panel.notice
        );

        host.saved = Some(dir.join("note.md"));
        panel.apply_action(
            UiAction::WriteAssistant {
                session: 0,
                item: 1,
                target: WriteTarget::Append,
            },
            &mut host,
        );
        assert_eq!(
            host.writes,
            vec![(WriteTarget::Append, "# 标题\n\n正文内容".to_string())]
        );
        assert!(panel.notice.as_deref().unwrap_or("").contains("已追加到文末"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_button_selection_requires_selection_and_replace_all_requires_confirm() {
        let (mut panel, dir) = panel_with_assistant_reply("新内容");
        let mut host = MemoryHost::saved(dir.join("note.md"), "旧内容");
        panel.apply_action(
            UiAction::WriteAssistant {
                session: 0,
                item: 1,
                target: WriteTarget::Selection,
            },
            &mut host,
        );
        assert!(host.writes.is_empty());
        assert!(panel.notice.as_deref().unwrap_or("").contains("没有选中"));

        host.has_selection = true;
        panel.apply_action(
            UiAction::WriteAssistant {
                session: 0,
                item: 1,
                target: WriteTarget::Selection,
            },
            &mut host,
        );
        assert_eq!(host.writes.last().unwrap().0, WriteTarget::Selection);

        panel.apply_action(
            UiAction::WriteAssistant {
                session: 0,
                item: 1,
                target: WriteTarget::ReplaceAll,
            },
            &mut host,
        );
        assert!(panel.pending_editor_write.is_some(), "覆盖全文应等待确认");
        assert_eq!(host.writes.len(), 1, "确认前不应写入");

        panel.apply_action(UiAction::ConfirmEditorWrite(false), &mut host);
        assert!(panel.pending_editor_write.is_none());
        assert_eq!(host.writes.len(), 1, "取消后不应写入");

        panel.apply_action(
            UiAction::WriteAssistant {
                session: 0,
                item: 1,
                target: WriteTarget::ReplaceAll,
            },
            &mut host,
        );
        panel.apply_action(UiAction::ConfirmEditorWrite(true), &mut host);
        assert_eq!(host.writes.last().unwrap().0, WriteTarget::ReplaceAll);
        assert_eq!(host.writes.last().unwrap().1, "新内容");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bridge_tool_calls_append_and_confirm_full_replace() {
        let dir = std::env::temp_dir().join(format!(
            "markd-ui-acp-bridge-panel-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let registry = dir.join("bridge.json");
        let server = EditorBridgeServer::start(registry.clone()).unwrap();
        let (mut panel, panel_dir) = panel_with_assistant_reply("");
        panel.bridge_server = Some(server);
        let ctx = egui::Context::default();
        let mut host = MemoryHost::saved(panel_dir.join("note.md"), "原文");

        let reg = registry.clone();
        let append_call = std::thread::spawn(move || {
            crate::bridge::call_via_registry(
                &reg,
                "markd_append_markdown",
                &serde_json::json!({ "content": "# 新文章" }),
            )
        });
        let mut done = false;
        for _ in 0..300 {
            panel.poll(&ctx, &mut host);
            if host.writes.len() == 1 {
                done = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(done, "面板应处理追加工具调用");
        assert_eq!(
            host.writes[0],
            (WriteTarget::Append, "# 新文章".to_string())
        );
        assert_eq!(append_call.join().unwrap().unwrap().contains("已追加"), true);

        let reg = registry.clone();
        let replace_call = std::thread::spawn(move || {
            crate::bridge::call_via_registry(
                &reg,
                "markd_replace_document",
                &serde_json::json!({ "content": "全新全文" }),
            )
        });
        let mut waiting_confirm = false;
        for _ in 0..300 {
            panel.poll(&ctx, &mut host);
            if panel.pending_editor_write.is_some() {
                waiting_confirm = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(waiting_confirm, "覆盖全文工具调用应挂起等待确认");
        assert_eq!(host.writes.len(), 1, "确认前不应执行覆盖");
        panel.apply_action(UiAction::ConfirmEditorWrite(true), &mut host);
        assert_eq!(host.writes.len(), 2);
        assert_eq!(host.writes[1], (WriteTarget::ReplaceAll, "全新全文".to_string()));
        let response = replace_call.join().unwrap();
        assert!(response.is_ok(), "确认后应回复工具调用：{response:?}");
        let _ = std::fs::remove_dir_all(&panel_dir);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn editor_mcp_server_is_attached_for_any_agent() {
        let dir = std::env::temp_dir().join(format!("markd-ui-acp-mcp-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut panel = AcpPanel::with_paths(dir.join("config.json"), dir.join("sessions"));
        assert!(panel.editor_mcp_servers().is_empty(), "测试默认不启用编辑器桥");
        panel.enable_editor_bridge(
            vec!["/tmp/markd".to_string(), "mcp-bridge".to_string()],
            dir.join("bridge.json"),
        );
        let servers = panel.editor_mcp_servers();
        assert_eq!(servers.len(), 1);
        match &servers[0] {
            markd_acp::McpServerSpec::Stdio {
                name,
                command,
                args,
                env,
            } => {
                assert_eq!(name, "markd-editor");
                assert_eq!(command, &PathBuf::from("/tmp/markd"));
                assert_eq!(args, &vec!["mcp-bridge".to_string()]);
                assert_eq!(
                    env,
                    &vec![(
                        "MARKD_MCP_BRIDGE_REGISTRY".to_string(),
                        dir.join("bridge.json").to_string_lossy().into_owned()
                    )]
                );
            }
            other => panic!("应走 stdio：{other:?}"),
        }

        // Copilot CLI 拒绝客户端 stdio，应改为本机 HTTP MCP 端点。
        panel.selected_agent_id = Some("copilot".to_string());
        panel.bridge_server = Some(EditorBridgeServer::start(dir.join("bridge-http.json")).unwrap());
        let servers = panel.editor_mcp_servers();
        match &servers[0] {
            markd_acp::McpServerSpec::Http { name, url, .. } => {
                assert_eq!(name, "markd-editor");
                assert!(url.starts_with("http://127.0.0.1:"), "应为本机 HTTP：{url}");
                assert!(url.contains("/mcp/"));
            }
            other => panic!("Copilot 应走 HTTP MCP：{other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "需要本机安装并登录 opencode，且已构建 target/debug/markd，手动运行"]
    fn live_opencode_auto_appends_through_editor_mcp_bridge() {
        let bin = std::env::var("MARKD_BIN").unwrap_or_else(|_| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/debug/markd")
                .to_string_lossy()
                .into_owned()
        });
        let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let work = repo.join("test_docs/acp_editor_mcp_live");
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).unwrap();
        let doc_path = work.join("note.md");
        std::fs::write(&doc_path, "原有内容\n").unwrap();
        let tmp = std::env::temp_dir().join(format!("markd-acp-mcp-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let mut panel = AcpPanel::with_paths(tmp.join("config.json"), tmp.join("sessions"));
        panel.enable_editor_bridge(vec![bin, "mcp-bridge".into()], tmp.join("bridge.json"));
        let mut host = MemoryHost::saved(doc_path.clone(), "原有内容\n");
        let ctx = egui::Context::default();
        panel.connect_selected();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while std::time::Instant::now() < deadline {
            panel.poll(&ctx, &mut host);
            if panel.is_connected() && panel.current_session_id().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(panel.is_connected(), "应在 60s 内连接 opencode");
        assert!(panel.current_session_id().is_some(), "应自动创建会话");

        // 选择已知可用的免费模型，避免旧 Key 失效导致认证错误。
        let model_option = panel.sessions[0]
            .config_options
            .iter()
            .find(|o| o.category.as_deref() == Some("model") || o.id == "model")
            .cloned();
        if let Some(opt) = model_option {
            if let SessionConfigKindInfo::Select { options, .. } = &opt.kind {
                let wanted = "opencode/deepseek-v4.1-flash-free";
                if options.iter().any(|o| o.value == wanted) {
                    if let Some(handle) = &panel.handle {
                        handle.set_config_option(
                            panel.sessions[0].id.clone(),
                            opt.id.clone(),
                            SessionConfigValue::ValueId(wanted.to_string()),
                        );
                    }
                    let switch_deadline =
                        std::time::Instant::now() + std::time::Duration::from_secs(8);
                    while std::time::Instant::now() < switch_deadline {
                        panel.poll(&ctx, &mut host);
                        let current = panel.sessions[0]
                            .config_options
                            .iter()
                            .find(|o| o.id == opt.id)
                            .and_then(|o| match &o.kind {
                                SessionConfigKindInfo::Select { current_value, .. } => {
                                    Some(current_value.clone())
                                }
                                _ => None,
                            });
                        if current.as_deref() == Some(wanted) {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                }
            }
        }

        let prompt = "请调用 markd_append_markdown 工具，把“MCP 自动写入成功”这一行追加到当前 Markdown 文档，不要使用其它文件工具；完成后只回复“已完成”。";
        assert!(panel.send_message(prompt, &mut host), "应能提交问题");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
        let mut finished = false;
        while std::time::Instant::now() < deadline {
            panel.poll(&ctx, &mut host);
            for perm in panel.pending.clone() {
                if let Some(option) = perm
                    .options
                    .iter()
                    .find(|o| o.kind.starts_with("allow"))
                {
                    panel.apply_action(
                        UiAction::Permission {
                            request_id: perm.request_id,
                            option_id: option.option_id.clone(),
                        },
                        &mut host,
                    );
                }
            }
            let written = host.writes.iter().any(|(t, c)| {
                *t == WriteTarget::Append && c.contains("MCP 自动写入成功")
            });
            if written && !panel.is_busy() {
                finished = true;
                break;
            }
            if !panel.is_busy() && panel.notice.as_deref().is_some_and(|n| n.contains("失败")) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        if !finished {
            eprintln!("notice={:?} writes={:?}", panel.notice, host.writes);
            if let Some(session) = panel.sessions.first() {
                for item in &session.items {
                    eprintln!("ITEM: {item:?}");
                }
            }
        }
        assert!(finished, "opencode 应通过 markd MCP 工具自动追加到当前文档");
        assert!(
            host.writes
                .iter()
                .any(|(t, c)| *t == WriteTarget::Append && c.contains("MCP 自动写入成功")),
            "应产生 Append 写入：{:?}",
            host.writes
        );
        let _ = std::fs::remove_dir_all(&work);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    #[ignore = "需要本机已登录 GitHub Copilot CLI（或设置 COPILOT_GITHUB_TOKEN），且已构建 target/debug/markd，手动运行"]
    fn live_copilot_auto_appends_through_editor_mcp_bridge() {
        let bin = std::env::var("MARKD_BIN").unwrap_or_else(|_| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/debug/markd")
                .to_string_lossy()
                .into_owned()
        });
        let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let work = repo.join("test_docs/acp_copilot_mcp_live");
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).unwrap();
        let doc_path = work.join("note.md");
        std::fs::write(&doc_path, "原有内容\n").unwrap();
        let tmp = std::env::temp_dir().join(format!("markd-acp-copilot-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let mut panel = AcpPanel::with_paths(tmp.join("config.json"), tmp.join("sessions"));
        panel.selected_agent_id = Some("copilot".to_string());
        panel.enable_editor_bridge(vec![bin, "mcp-bridge".into()], tmp.join("bridge.json"));
        let mut host = MemoryHost::saved(doc_path.clone(), "原有内容\n");
        let ctx = egui::Context::default();
        panel.connect_selected();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
        while std::time::Instant::now() < deadline {
            panel.poll(&ctx, &mut host);
            if panel.is_connected() && panel.current_session_id().is_some() {
                break;
            }
            if !panel.is_busy() && panel.notice.as_deref().is_some_and(|n| n.contains("失败") || n.contains("认证")) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        assert!(
            panel.is_connected() && panel.current_session_id().is_some(),
            "应连接 Copilot 并创建会话，notice={:?} conn={:?}",
            panel.notice,
            panel.conn
        );

        let prompt = "请调用 markd_append_markdown 工具，把“Copilot MCP 自动写入成功”这一行追加到当前 Markdown 文档，不要使用其它文件工具；完成后只回复“已完成”。";
        assert!(panel.send_message(prompt, &mut host), "应能提交问题");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
        let mut finished = false;
        while std::time::Instant::now() < deadline {
            panel.poll(&ctx, &mut host);
            for perm in panel.pending.clone() {
                if let Some(option) = perm
                    .options
                    .iter()
                    .find(|o| o.kind.starts_with("allow"))
                {
                    panel.apply_action(
                        UiAction::Permission {
                            request_id: perm.request_id,
                            option_id: option.option_id.clone(),
                        },
                        &mut host,
                    );
                }
            }
            let written = host.writes.iter().any(|(t, c)| {
                *t == WriteTarget::Append && c.contains("Copilot MCP 自动写入成功")
            });
            if written && !panel.is_busy() {
                finished = true;
                break;
            }
            if !panel.is_busy() && panel.notice.as_deref().is_some_and(|n| n.contains("失败")) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        if !finished {
            eprintln!("notice={:?} writes={:?}", panel.notice, host.writes);
            if let Some(session) = panel.sessions.first() {
                for item in &session.items {
                    eprintln!("ITEM: {item:?}");
                }
            }
        }
        assert!(finished, "Copilot 应通过 markd MCP 工具自动追加到当前文档：{:?}", host.writes);
        let _ = std::fs::remove_dir_all(&work);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    #[ignore = "需要本机已登录 CodeBuddy CLI，且已构建 target/debug/markd，手动运行"]
    fn live_codebuddy_auto_appends_through_editor_mcp_bridge() {
        let bin = std::env::var("MARKD_BIN").unwrap_or_else(|_| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/debug/markd")
                .to_string_lossy()
                .into_owned()
        });
        let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let work = repo.join("test_docs/acp_codebuddy_mcp_live");
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).unwrap();
        let doc_path = work.join("note.md");
        std::fs::write(&doc_path, "原有内容\n").unwrap();
        let tmp = std::env::temp_dir().join(format!("markd-acp-codebuddy-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let mut panel = AcpPanel::with_paths(tmp.join("config.json"), tmp.join("sessions"));
        panel.selected_agent_id = Some("codebuddy".to_string());
        panel.enable_editor_bridge(vec![bin, "mcp-bridge".into()], tmp.join("bridge.json"));
        let mut host = MemoryHost::saved(doc_path.clone(), "原有内容\n");
        let ctx = egui::Context::default();
        panel.connect_selected();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
        while std::time::Instant::now() < deadline {
            panel.poll(&ctx, &mut host);
            if panel.is_connected() && panel.current_session_id().is_some() {
                break;
            }
            if !panel.is_busy() && panel.notice.as_deref().is_some_and(|n| n.contains("失败") || n.contains("认证")) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        assert!(
            panel.is_connected() && panel.current_session_id().is_some(),
            "应连接 CodeBuddy 并创建会话，notice={:?} conn={:?}",
            panel.notice,
            panel.conn
        );

        let prompt = "请调用 markd_append_markdown 工具，把“CodeBuddy MCP 自动写入成功”这一行追加到当前 Markdown 文档，不要使用其它文件工具；完成后只回复“已完成”。";
        assert!(panel.send_message(prompt, &mut host), "应能提交问题");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
        let mut finished = false;
        while std::time::Instant::now() < deadline {
            panel.poll(&ctx, &mut host);
            for perm in panel.pending.clone() {
                if let Some(option) = perm
                    .options
                    .iter()
                    .find(|o| o.kind.starts_with("allow"))
                {
                    panel.apply_action(
                        UiAction::Permission {
                            request_id: perm.request_id,
                            option_id: option.option_id.clone(),
                        },
                        &mut host,
                    );
                }
            }
            let written = host.writes.iter().any(|(t, c)| {
                *t == WriteTarget::Append && c.contains("CodeBuddy MCP 自动写入成功")
            });
            if written && !panel.is_busy() {
                finished = true;
                break;
            }
            if !panel.is_busy() && panel.notice.as_deref().is_some_and(|n| n.contains("失败")) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        if !finished {
            eprintln!("notice={:?} writes={:?}", panel.notice, host.writes);
            if let Some(session) = panel.sessions.first() {
                for item in &session.items {
                    eprintln!("ITEM: {item:?}");
                }
            }
        }
        assert!(finished, "CodeBuddy 应通过 markd MCP 工具自动追加到当前文档：{:?}", host.writes);
        let _ = std::fs::remove_dir_all(&work);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    #[ignore = "需要本机已登录 Qoder CLI（qoderclicn），且已构建 target/debug/markd，手动运行"]
    fn live_qoder_auto_appends_through_editor_mcp_bridge() {
        let bin = std::env::var("MARKD_BIN").unwrap_or_else(|_| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/debug/markd")
                .to_string_lossy()
                .into_owned()
        });
        let repo = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let work = repo.join("test_docs/acp_qoder_mcp_live");
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).unwrap();
        let doc_path = work.join("note.md");
        std::fs::write(&doc_path, "原有内容\n").unwrap();
        let tmp = std::env::temp_dir().join(format!("markd-acp-qoder-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let mut panel = AcpPanel::with_paths(tmp.join("config.json"), tmp.join("sessions"));
        panel.selected_agent_id = Some("qoder".to_string());
        panel.enable_editor_bridge(vec![bin, "mcp-bridge".into()], tmp.join("bridge.json"));
        let mut host = MemoryHost::saved(doc_path.clone(), "原有内容\n");
        let ctx = egui::Context::default();
        panel.connect_selected();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
        while std::time::Instant::now() < deadline {
            panel.poll(&ctx, &mut host);
            if panel.is_connected() && panel.current_session_id().is_some() {
                break;
            }
            if !panel.is_busy() && panel.notice.as_deref().is_some_and(|n| n.contains("失败")) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        assert!(
            panel.is_connected() && panel.current_session_id().is_some(),
            "应连接 Qoder 并创建会话，notice={:?} conn={:?}",
            panel.notice,
            panel.conn
        );

        let prompt = "请调用 markd_append_markdown 工具，把“Qoder MCP 自动写入成功”这一行追加到当前 Markdown 文档，不要使用其它文件工具；完成后只回复“已完成”。";
        assert!(panel.send_message(prompt, &mut host), "应能提交问题");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
        let mut finished = false;
        while std::time::Instant::now() < deadline {
            panel.poll(&ctx, &mut host);
            for perm in panel.pending.clone() {
                if let Some(option) = perm
                    .options
                    .iter()
                    .find(|o| o.kind.starts_with("allow"))
                {
                    panel.apply_action(
                        UiAction::Permission {
                            request_id: perm.request_id,
                            option_id: option.option_id.clone(),
                        },
                        &mut host,
                    );
                }
            }
            let written = host.writes.iter().any(|(t, c)| {
                *t == WriteTarget::Append && c.contains("Qoder MCP 自动写入成功")
            });
            if written && !panel.is_busy() {
                finished = true;
                break;
            }
            if !panel.is_busy() && panel.notice.as_deref().is_some_and(|n| n.contains("失败")) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        if !finished {
            eprintln!("notice={:?} writes={:?}", panel.notice, host.writes);
            if let Some(session) = panel.sessions.first() {
                for item in &session.items {
                    eprintln!("ITEM: {item:?}");
                }
            }
        }
        assert!(finished, "Qoder 应通过 markd MCP 工具自动追加到当前文档：{:?}", host.writes);
        let _ = std::fs::remove_dir_all(&work);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn fs_write_to_current_doc_appends_directly_and_confirms_non_prefix_rewrite() {
        let (mut panel, dir) = panel_with_assistant_reply("");
        let doc_path = dir.join("note.md");
        let mut host = MemoryHost::saved(doc_path.clone(), "原文");
        panel.apply_event(
            AcpEvent::HostRequest {
                request_id: 1,
                request: HostRequest::WriteTextFile {
                    session_id: "s1".into(),
                    path: doc_path.clone(),
                    content: "原文\n\n追加内容".into(),
                },
            },
            &mut host,
        );
        assert_eq!(host.source, "原文\n\n追加内容");
        assert_eq!(host.writes.len(), 1, "纯追加无需确认");
        assert!(panel.pending_editor_write.is_none());

        panel.apply_event(
            AcpEvent::HostRequest {
                request_id: 2,
                request: HostRequest::WriteTextFile {
                    session_id: "s1".into(),
                    path: doc_path.clone(),
                    content: "完全不同的全文".into(),
                },
            },
            &mut host,
        );
        assert!(panel.pending_editor_write.is_some(), "非追加修改必须先确认");
        assert_eq!(host.writes.len(), 1, "确认前不应改文档");
        panel.apply_action(UiAction::ConfirmEditorWrite(true), &mut host);
        assert_eq!(host.writes.len(), 2);
        assert_eq!(host.writes[1], (WriteTarget::ReplaceAll, "完全不同的全文".into()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn assistant_write_actions_and_confirm_card_render() {
        use crate::host::FsHost;
        use markd_core_theme::theme::{Theme, ThemeKind};

        let dir = std::env::temp_dir().join(format!(
            "markd-ui-acp-write-render-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (mut panel, panel_dir) = panel_with_assistant_reply("# 一篇文章\n\n正文");
        panel.sessions[0].busy = false;
        let ctx = egui::Context::default();
        let theme = Theme::get(ThemeKind::Light);
        let mut host = FsHost::new(panel_dir.clone());
        let mut input = String::new();
        let mut focus = false;
        let mut run = |panel: &mut AcpPanel, input: &mut String| {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(360.0, 900.0),
                )),
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |root| {
                let ctx_clone = root.ctx().clone();
                egui::CentralPanel::default().show(root, |ui| {
                    ui.set_width(340.0);
                    panel.show(ui, &ctx_clone, &mut host, input, &mut focus, &theme);
                });
            });
            out.textures_delta.clear();
            out.shapes
                .into_iter()
                .flat_map(|cs| flatten_shape_text(cs.shape))
                .collect::<Vec<_>>()
        };
        let texts = run(&mut panel, &mut input);
        for expected in ["写入编辑器", "追加到文末", "插入光标", "替换选区", "覆盖全文"] {
            assert!(
                texts.iter().any(|t| t.contains(expected)),
                "AI 回复下方应显示写入按钮 {expected}：{texts:?}"
            );
        }

        panel.pending_editor_write = Some(PendingEditorWrite {
            content: "全新全文".into(),
            target: WriteTarget::ReplaceAll,
            origin: WriteOrigin::Button,
            preview: write_preview("全新全文"),
        });
        let texts = run(&mut panel, &mut input);
        assert!(
            texts.iter().any(|t| t.contains("确认覆盖当前文档")),
            "覆盖全文前应显示确认卡片：{texts:?}"
        );
        assert!(texts.iter().any(|t| t == "确认覆盖"));
        let _ = std::fs::remove_dir_all(&panel_dir);
        let _ = std::fs::remove_dir_all(&dir);
    }

}