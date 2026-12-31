//! ACP 客户端后台运行时：独立线程 + tokio current_thread runtime + 消息通道。
//!
//! UI 线程只通过 [`AcpHandle`] 发送命令、用 `std::sync::mpsc::Receiver<AcpEvent>`
//! 每帧非阻塞收取事件；SDK 的 `ConnectionTo` 与 handler 全部留在后台线程。

use crate::convert::{
    auth_method_info, permission_option_info, session_config_options_to_info,
    session_update_to_acp, stop_reason_str, tool_call_update_to_info,
};
use crate::paths::{path_to_file_uri, slice_lines, validate_workspace_path};
use crate::types::AgentConfig;
use crate::types::{
    AcpCommand, AcpEvent, AcpUpdate, ConnectionState, HostReply, HostRequest, McpServerSpec,
    SessionConfigValue,
};
use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::schema::v1::{
    CancelNotification, ClientCapabilities, ContentBlock, EnvVariable, FileSystemCapabilities,
    HttpHeader, Implementation, InitializeRequest, McpServer, McpServerHttp, McpServerStdio,
    NewSessionRequest, PromptRequest, ReadTextFileRequest, ReadTextFileResponse,
    RequestPermissionOutcome, RequestPermissionRequest, RequestPermissionResponse, ResourceLink,
    SelectedPermissionOutcome, SessionConfigOptionValue, SessionId, SessionNotification,
    SetSessionConfigOptionRequest, TextContent, WriteTextFileRequest, WriteTextFileResponse,
};
use agent_client_protocol::{
    AcpAgent, AcpAgentConfig, Agent, Client, ConnectionTo, Responder, on_receive_notification,
    on_receive_request,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

type PendingMap = Arc<Mutex<HashMap<u64, PendingEntry>>>;

struct PendingEntry {
    session_id: String,
    tx: tokio::sync::oneshot::Sender<HostReply>,
}

#[derive(Clone)]
struct Shared {
    events: std::sync::mpsc::Sender<AcpEvent>,
    pending: PendingMap,
    sessions: Arc<Mutex<HashMap<String, PathBuf>>>,
    active_turns: Arc<Mutex<HashSet<String>>>,
    shutdown: Arc<AtomicBool>,
}

static NEXT_REQUEST_ID: AtomicU64 = AtomicU64::new(1);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn emit(shared: &Shared, event: AcpEvent) {
    let _ = shared.events.send(event);
}

/// 后台线程句柄。`events` 由 UI 持有并每帧 `try_recv()`。
pub struct AcpRuntime {
    handle: AcpHandle,
    events: std::sync::mpsc::Receiver<AcpEvent>,
    thread: Option<JoinHandle<()>>,
}

impl AcpRuntime {
    pub fn spawn() -> Self {
        let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel::<AcpCommand>();
        let (event_tx, event_rx) = std::sync::mpsc::channel::<AcpEvent>();
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));

        let thread_pending = pending.clone();
        let thread = std::thread::Builder::new()
            .name("markd-acp".to_string())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(err) => {
                        let _ = event_tx.send(AcpEvent::Error {
                            message: format!("创建 ACP runtime 失败：{err}"),
                            fatal: true,
                        });
                        return;
                    }
                };
                rt.block_on(worker_main(cmd_rx, event_tx, thread_pending));
            })
            .expect("启动 ACP 后台线程失败");

        Self {
            handle: AcpHandle { cmd_tx, pending },
            events: event_rx,
            thread: Some(thread),
        }
    }

    pub fn handle(&self) -> &AcpHandle {
        &self.handle
    }

    /// 非阻塞收取一条事件。
    pub fn try_recv(&self) -> Option<AcpEvent> {
        self.events.try_recv().ok()
    }

    /// 一次性取空当前积压事件。
    pub fn drain_events(&self) -> Vec<AcpEvent> {
        let mut out = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            out.push(event);
        }
        out
    }
}

impl Drop for AcpRuntime {
    fn drop(&mut self) {
        // 通知后台线程退出，并关闭命令通道；不阻塞 UI 线程 join。
        let _ = self.handle.cmd_tx.send(AcpCommand::Shutdown);
        // thread 是 daemon 语义：drop JoinHandle 后线程自行结束。
        self.thread.take();
    }
}

/// 可克隆的命令/回复句柄。
#[derive(Clone)]
pub struct AcpHandle {
    cmd_tx: tokio::sync::mpsc::UnboundedSender<AcpCommand>,
    pending: PendingMap,
}

impl AcpHandle {
    pub fn send(&self, command: AcpCommand) -> bool {
        self.cmd_tx.send(command).is_ok()
    }

    pub fn connect(&self, agent: AgentConfig) -> bool {
        self.send(AcpCommand::Connect(agent))
    }

    pub fn new_session(&self, cwd: PathBuf) -> bool {
        self.new_session_with_mcp(cwd, Vec::new())
    }

    /// 创建会话，并让 Agent 同时启动这些 stdio MCP 服务器（ACP `mcpServers` 字段）。
    pub fn new_session_with_mcp(&self, cwd: PathBuf, mcp_servers: Vec<McpServerSpec>) -> bool {
        self.send(AcpCommand::NewSession { cwd, mcp_servers })
    }

    pub fn prompt(&self, session_id: String, text: String, context_files: Vec<PathBuf>) -> bool {
        self.send(AcpCommand::Prompt {
            session_id,
            text,
            context_files,
        })
    }

    pub fn set_config_option(
        &self,
        session_id: String,
        config_id: String,
        value: SessionConfigValue,
    ) -> bool {
        self.send(AcpCommand::SetConfigOption {
            session_id,
            config_id,
            value,
        })
    }

    pub fn cancel(&self, session_id: String) -> bool {
        self.send(AcpCommand::Cancel { session_id })
    }

    pub fn disconnect(&self) -> bool {
        self.send(AcpCommand::Disconnect)
    }

    /// 回复 UI 侧处理过的 [`HostRequest`]；未知或已取消的 request_id 静默忽略。
    pub fn reply_host(&self, request_id: u64, reply: HostReply) {
        if let Some(entry) = lock(&self.pending).remove(&request_id) {
            let _ = entry.tx.send(reply);
        }
    }
}

async fn worker_main(
    mut cmd_rx: tokio::sync::mpsc::UnboundedReceiver<AcpCommand>,
    event_tx: std::sync::mpsc::Sender<AcpEvent>,
    pending: PendingMap,
) {
    while let Some(command) = cmd_rx.recv().await {
        match command {
            AcpCommand::Connect(config) => {
                let shared = Shared {
                    events: event_tx.clone(),
                    pending: pending.clone(),
                    sessions: Arc::new(Mutex::new(HashMap::new())),
                    active_turns: Arc::new(Mutex::new(HashSet::new())),
                    shutdown: Arc::new(AtomicBool::new(false)),
                };
                emit(
                    &shared,
                    AcpEvent::Connection {
                        state: ConnectionState::Connecting,
                        message: Some(format!("正在启动 {}", config.name)),
                    },
                );
                match run_connection(&config, &shared, &mut cmd_rx).await {
                    Ok(reason) => {
                        emit(
                            &shared,
                            AcpEvent::Connection {
                                state: ConnectionState::Disconnected,
                                message: Some(reason),
                            },
                        );
                    }
                    Err(err) => {
                        emit(
                            &shared,
                            AcpEvent::Error {
                                message: err.clone(),
                                fatal: true,
                            },
                        );
                        emit(
                            &shared,
                            AcpEvent::Connection {
                                state: ConnectionState::Disconnected,
                                message: Some(err),
                            },
                        );
                    }
                }
                if shared.shutdown.load(Ordering::Relaxed) {
                    break;
                }
            }
            AcpCommand::Shutdown => break,
            _ => {
                let _ = event_tx.send(AcpEvent::Error {
                    message: "尚未连接 Agent，无法执行该操作".to_string(),
                    fatal: false,
                });
            }
        }
    }
}

/// GUI 启动的 Markd 往往只拿到系统精简 PATH，补上常见命令行工具的安装目录，
/// 保证 `~/.local/bin`（如 qoderclicn）、`/opt/homebrew/bin`、`/usr/local/bin` 里的 Agent 都能找到。
fn agent_search_path() -> String {
    let mut dirs: Vec<String> = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(
            PathBuf::from(home)
                .join(".local/bin")
                .to_string_lossy()
                .into_owned(),
        );
    }
    for fixed in ["/opt/homebrew/bin", "/usr/local/bin"] {
        dirs.push(fixed.to_string());
    }
    if let Some(path) = std::env::var_os("PATH") {
        for part in std::env::split_paths(&path) {
            dirs.push(part.to_string_lossy().into_owned());
        }
    }
    let mut seen = HashSet::new();
    dirs.retain(|d| !d.is_empty() && seen.insert(d.clone()));
    dirs.join(if cfg!(windows) { ";" } else { ":" })
}

/// GitHub Copilot CLI 只认 `COPILOT_GITHUB_TOKEN` / `GH_TOKEN` / `GITHUB_TOKEN`，
/// 部分本机安装之前把登录票据留在 macOS 登录钥匙串的 `copilot-cli` 条目里，CLI 自己没读到。
/// 连接 Copilot 且环境里都没有 token 时，用 `security` 只读取出该票据、仅在内存里传给子进程，
/// 不写入任何配置文件，也不打印到日志。
fn use_copilot_keychain_token(config: &AgentConfig, envs: &mut Vec<(String, String)>) {
    let is_copilot = config.id.eq_ignore_ascii_case("copilot")
        || config.command.to_ascii_lowercase().contains("copilot");
    if !is_copilot {
        return;
    }
    let has_token = |envs: &[(String, String)], key: &str| {
        envs.iter().any(|(k, _)| k == key) || std::env::var_os(key).is_some_and(|v| !v.is_empty())
    };
    if has_token(envs, "COPILOT_GITHUB_TOKEN")
        || has_token(envs, "GH_TOKEN")
        || has_token(envs, "GITHUB_TOKEN")
    {
        return;
    }
    #[cfg(target_os = "macos")]
    if let Some(token) = macos_keychain_secret("copilot-cli") {
        envs.push(("COPILOT_GITHUB_TOKEN".to_string(), token));
    }
}

/// MarkdAI 内置智能体：拉起前把当前设置写入 `config.toml`，并把加密保存的 API Key
/// 以 `env_key` 环境变量注入子进程（只存在子进程环境里，不写任何配置文件，也不打印）。
fn inject_markd_ai_credentials(config: &AgentConfig, envs: &mut Vec<(String, String)>) {
    if config.id != crate::markd_ai::MARKD_AI_AGENT_ID {
        return;
    }
    let settings = crate::markd_ai::MarkdAiSettings::load();
    let _ = settings.save_files();
    let home = crate::markd_ai::home_dir().to_string_lossy().into_owned();
    let env_key = if settings.env_key.trim().is_empty() {
        "KIMI_API_KEY".to_string()
    } else {
        settings.env_key.trim().to_string()
    };
    envs.retain(|(k, _)| {
        k != "GROK_HOME"
            && k != "MARKD_AI_HOME"
            && k != "MARKD_AGENT_LOG"
            && k != &env_key
    });
    envs.push(("GROK_HOME".to_string(), home.clone()));
    envs.push(("MARKD_AI_HOME".to_string(), home));
    envs.push(("MARKD_AGENT_LOG".to_string(), "warn".to_string()));
    let key = crate::markd_ai::load_api_key();
    if !key.is_empty() {
        envs.push((env_key, key));
    }
    // 命令路径可能随安装位置变化，以动态解析结果为准。
    let _ = config;
}

#[cfg(target_os = "macos")]
fn macos_keychain_secret(service: &str) -> Option<String> {
    let output = std::process::Command::new("security")
        .args(["find-generic-password", "-s", service, "-w"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let token = String::from_utf8(output.stdout).ok()?.trim().to_string();
    (!token.is_empty()).then_some(token)
}

async fn run_connection(
    config: &AgentConfig,
    shared: &Shared,
    cmd_rx: &mut tokio::sync::mpsc::UnboundedReceiver<AcpCommand>,
) -> Result<String, String> {
    let mut envs: Vec<(String, String)> = config
        .env
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    use_copilot_keychain_token(config, &mut envs);
    inject_markd_ai_credentials(config, &mut envs);
    if !envs.iter().any(|(k, _)| k == "PATH") {
        envs.push(("PATH".to_string(), agent_search_path()));
    }
    let agent_config = AcpAgentConfig::new(&config.command)
        .args(config.args.clone())
        .envs(envs);
    let agent = AcpAgent::new(agent_config);

    // 三个反向请求 handler：都在 connection dispatch loop 内，必须 spawn 后立即返回，
    // 不能直接 await UI 回复，否则会阻塞后续入站消息。
    let read_shared = shared.clone();
    let write_shared = shared.clone();
    let permission_shared = shared.clone();
    let notify_shared = shared.clone();

    let connect_result = Client
        .builder()
        .name("markd")
        .on_receive_notification(
            {
                let shared = notify_shared;
                async move |notification: SessionNotification, _cx: ConnectionTo<Agent>| {
                    let session_id = notification.session_id.0.to_string();
                    let update = session_update_to_acp(notification.update);
                    emit(&shared, AcpEvent::Update { session_id, update });
                    Ok(())
                }
            },
            on_receive_notification!(),
        )
        .on_receive_request(
            {
                let shared = read_shared;
                async move |request: ReadTextFileRequest,
                            responder: Responder<ReadTextFileResponse>,
                            cx: ConnectionTo<Agent>| {
                    let shared = shared.clone();
                    cx.spawn(async move {
                        let session_id = request.session_id.0.to_string();
                        let cwd = lock(&shared.sessions).get(&session_id).cloned();
                        let Some(cwd) = cwd else {
                            return responder.respond_with_error(
                                agent_client_protocol::Error::invalid_params()
                                    .data("未知会话"),
                            );
                        };
                        let path = match validate_workspace_path(&cwd, &request.path) {
                            Ok(path) => path,
                            Err(msg) => {
                                return responder.respond_with_error(
                                    agent_client_protocol::Error::invalid_params().data(msg),
                                );
                            }
                        };
                        let line = request.line;
                        let limit = request.limit;
                        let reply = host_request(
                            &shared,
                            &session_id,
                            HostRequest::ReadTextFile {
                                session_id: session_id.clone(),
                                path,
                                line,
                                limit,
                            },
                            Some(30),
                        )
                        .await;
                        match reply {
                            HostReply::ReadFile(Ok(content)) => {
                                responder.respond(ReadTextFileResponse::new(slice_lines(
                                    &content, line, limit,
                                )))
                            }
                            HostReply::ReadFile(Err(msg)) => responder
                                .respond_with_error(
                                    agent_client_protocol::Error::invalid_params()
                                        .data(msg),
                                ),
                            _ => responder.respond_with_error(
                                agent_client_protocol::Error::request_cancelled(),
                            ),
                        }
                    })
                }
            },
            on_receive_request!(),
        )
        .on_receive_request(
            {
                let shared = write_shared;
                async move |request: WriteTextFileRequest,
                            responder: Responder<WriteTextFileResponse>,
                            cx: ConnectionTo<Agent>| {
                    let shared = shared.clone();
                    cx.spawn(async move {
                        let session_id = request.session_id.0.to_string();
                        let cwd = lock(&shared.sessions).get(&session_id).cloned();
                        let Some(cwd) = cwd else {
                            return responder.respond_with_error(
                                agent_client_protocol::Error::invalid_params()
                                    .data("未知会话"),
                            );
                        };
                        let path = match validate_workspace_path(&cwd, &request.path) {
                            Ok(path) => path,
                            Err(msg) => {
                                return responder.respond_with_error(
                                    agent_client_protocol::Error::invalid_params().data(msg),
                                );
                            }
                        };
                        let reply = host_request(
                            &shared,
                            &session_id,
                            HostRequest::WriteTextFile {
                                session_id: session_id.clone(),
                                path,
                                content: request.content,
                            },
                            Some(30),
                        )
                        .await;
                        match reply {
                            HostReply::WriteFile(Ok(())) => {
                                responder.respond(WriteTextFileResponse::new())
                            }
                            HostReply::WriteFile(Err(msg)) => responder.respond_with_error(
                                agent_client_protocol::Error::internal_error().data(msg),
                            ),
                            _ => responder.respond_with_error(
                                agent_client_protocol::Error::request_cancelled(),
                            ),
                        }
                    })
                }
            },
            on_receive_request!(),
        )
        .on_receive_request(
            {
                let shared = permission_shared;
                async move |request: RequestPermissionRequest,
                            responder: Responder<RequestPermissionResponse>,
                            cx: ConnectionTo<Agent>| {
                    let shared = shared.clone();
                    cx.spawn(async move {
                        let session_id = request.session_id.0.to_string();
                        let tool_call = tool_call_update_to_info(&request.tool_call);
                        let options: Vec<_> = request
                            .options
                            .iter()
                            .map(permission_option_info)
                            .collect();
                        let reply = host_request(
                            &shared,
                            &session_id,
                            HostRequest::Permission {
                                session_id: session_id.clone(),
                                tool_call,
                                options,
                            },
                            None,
                        )
                        .await;
                        let outcome = match reply {
                            HostReply::Permission(Some(option_id)) => {
                                RequestPermissionOutcome::Selected(
                                    SelectedPermissionOutcome::new(option_id),
                                )
                            }
                            _ => RequestPermissionOutcome::Cancelled,
                        };
                        responder.respond(RequestPermissionResponse::new(outcome))
                    })
                }
            },
            on_receive_request!(),
        )
        .connect_with(agent, {
            let shared = shared.clone();
            async move |connection: ConnectionTo<Agent>| -> Result<(), agent_client_protocol::Error> {
                emit(
                    &shared,
                    AcpEvent::Connection {
                        state: ConnectionState::Initializing,
                        message: Some("正在初始化 ACP 会话".to_string()),
                    },
                );
                let capabilities = ClientCapabilities::new()
                    .fs(FileSystemCapabilities::new()
                        .read_text_file(true)
                        .write_text_file(true))
                    .terminal(false);
                let init_request = InitializeRequest::new(ProtocolVersion::V1)
                    .client_capabilities(capabilities)
                    .client_info(
                        Implementation::new("Markd", env!("CARGO_PKG_VERSION")).title("Markd"),
                    );
                let init = connection.send_request(init_request).block_task().await?;
                let agent_name = init
                    .agent_info
                    .as_ref()
                    .map(|i| i.title.clone().unwrap_or_else(|| i.name.clone()))
                    .unwrap_or_else(|| "ACP Agent".to_string());
                let agent_version = init
                    .agent_info
                    .as_ref()
                    .map(|i| i.version.clone())
                    .unwrap_or_default();
                let auth_methods: Vec<_> =
                    init.auth_methods.iter().map(auth_method_info).collect();
                emit(
                    &shared,
                    AcpEvent::Ready {
                        agent_name,
                        agent_version,
                        load_session: init.agent_capabilities.load_session,
                        auth_methods: auth_methods.clone(),
                    },
                );
                if !auth_methods.is_empty() {
                    emit(
                        &shared,
                        AcpEvent::AuthRequired {
                            methods: auth_methods,
                        },
                    );
                }
                emit(
                    &shared,
                    AcpEvent::Connection {
                        state: ConnectionState::Ready,
                        message: None,
                    },
                );

                let mut prompt_tasks: HashMap<String, tokio::task::JoinHandle<()>> = HashMap::new();
                while let Some(command) = cmd_rx.recv().await {
                    match command {
                        AcpCommand::NewSession { cwd, mcp_servers } => {
                            let cwd_canon = match std::fs::canonicalize(&cwd) {
                                Ok(p) if p.is_dir() => p,
                                Ok(p) => {
                                    emit(
                                        &shared,
                                        AcpEvent::Error {
                                            message: format!("不是目录：{}", p.display()),
                                            fatal: false,
                                        },
                                    );
                                    continue;
                                }
                                Err(err) => {
                                    emit(
                                        &shared,
                                        AcpEvent::Error {
                                            message: format!(
                                                "工作目录不可用 {}：{err}",
                                                cwd.display()
                                            ),
                                            fatal: false,
                                        },
                                    );
                                    continue;
                                }
                            };
                            let mut request = NewSessionRequest::new(cwd_canon.clone());
                            if !mcp_servers.is_empty() {
                                request = request.mcp_servers(
                                    mcp_servers
                                        .into_iter()
                                        .map(|server| match server {
                                            McpServerSpec::Stdio {
                                                name,
                                                command,
                                                args,
                                                env,
                                            } => McpServer::Stdio(
                                                McpServerStdio::new(name, command).args(args).env(
                                                    env.into_iter()
                                                        .map(|(name, value)| {
                                                            EnvVariable::new(name, value)
                                                        })
                                                        .collect(),
                                                ),
                                            ),
                                            McpServerSpec::Http {
                                                name,
                                                url,
                                                headers,
                                            } => McpServer::Http(
                                                McpServerHttp::new(name, url).headers(
                                                    headers
                                                        .into_iter()
                                                        .map(|(name, value)| {
                                                            HttpHeader::new(name, value)
                                                        })
                                                        .collect(),
                                                ),
                                            ),
                                        })
                                        .collect(),
                                );
                            }
                            match connection
                                .send_request(request)
                                .block_task()
                                .await
                            {
                                Ok(response) => {
                                    let session_id = response.session_id.0.to_string();
                                    let config_options = response
                                        .config_options
                                        .as_deref()
                                        .map(session_config_options_to_info)
                                        .unwrap_or_default();
                                    lock(&shared.sessions)
                                        .insert(session_id.clone(), cwd_canon.clone());
                                    emit(
                                        &shared,
                                        AcpEvent::SessionCreated {
                                            session_id,
                                            cwd: cwd_canon,
                                            config_options,
                                        },
                                    );
                                }
                                Err(err) => emit(
                                    &shared,
                                    AcpEvent::Error {
                                        message: format!("创建会话失败：{err}"),
                                        fatal: false,
                                    },
                                ),
                            }
                        }
                        AcpCommand::Prompt {
                            session_id,
                            text,
                            context_files,
                        } => {
                            {
                                let mut active = lock(&shared.active_turns);
                                if active.contains(&session_id) {
                                    emit(
                                        &shared,
                                        AcpEvent::Error {
                                            message: "当前会话正在生成回复，请先等待完成或停止"
                                                .to_string(),
                                            fatal: false,
                                        },
                                    );
                                    continue;
                                }
                                active.insert(session_id.clone());
                            }
                            if let Some(old) = prompt_tasks.remove(&session_id) {
                                old.abort();
                            }
                            let connection = connection.clone();
                            let shared = shared.clone();
                            let task_key = session_id.clone();
                            let handle = tokio::spawn(async move {
                                let mut blocks = vec![ContentBlock::Text(TextContent::new(text))];
                                for path in context_files {
                                    let name = path
                                        .file_name()
                                        .map(|n| n.to_string_lossy().into_owned())
                                        .unwrap_or_else(|| "file".to_string());
                                    let uri = path_to_file_uri(&path);
                                    blocks.push(ContentBlock::ResourceLink(
                                        ResourceLink::new(name, uri),
                                    ));
                                }
                                let request = PromptRequest::new(
                                    SessionId::new(session_id.clone()),
                                    blocks,
                                );
                                let (stop_reason, error) = match connection
                                    .send_request(request)
                                    .block_task()
                                    .await
                                {
                                    Ok(response) => (stop_reason_str(&response.stop_reason), None),
                                    Err(err) => ("error".to_string(), Some(err.to_string())),
                                };
                                lock(&shared.active_turns).remove(&session_id);
                                if let Some(message) = error {
                                    emit(
                                        &shared,
                                        AcpEvent::Error {
                                            message: format!("请求失败：{message}"),
                                            fatal: false,
                                        },
                                    );
                                }
                                emit(
                                    &shared,
                                    AcpEvent::TurnFinished {
                                        session_id,
                                        stop_reason,
                                    },
                                );
                            });
                            prompt_tasks.insert(task_key, handle);
                        }
                        AcpCommand::SetConfigOption {
                            session_id,
                            config_id,
                            value,
                        } => {
                            let session_id_str = session_id.clone();
                            let value = match value {
                                SessionConfigValue::ValueId(id) => {
                                    SessionConfigOptionValue::value_id(id)
                                }
                                SessionConfigValue::Boolean(b) => {
                                    SessionConfigOptionValue::boolean(b)
                                }
                            };
                            let request = SetSessionConfigOptionRequest::new(
                                SessionId::new(session_id),
                                config_id,
                                value,
                            );
                            match connection.send_request(request).block_task().await {
                                Ok(response) => emit(
                                    &shared,
                                    AcpEvent::Update {
                                        session_id: session_id_str,
                                        update: AcpUpdate::ConfigOptionsUpdated(
                                            session_config_options_to_info(
                                                &response.config_options,
                                            ),
                                        ),
                                    },
                                ),
                                Err(err) => emit(
                                    &shared,
                                    AcpEvent::Error {
                                        message: format!("切换配置项失败：{err}"),
                                        fatal: false,
                                    },
                                ),
                            }
                        }
                        AcpCommand::Cancel { session_id } => {
                            let _ = connection.send_notification(CancelNotification::new(
                                SessionId::new(session_id.clone()),
                            ));
                            cancel_pending_for_session(&shared, &session_id);
                        }
                        AcpCommand::Disconnect => {
                            for (_, handle) in prompt_tasks.drain() {
                                handle.abort();
                            }
                            cancel_all_pending(&shared);
                            return Ok(());
                        }
                        AcpCommand::Shutdown => {
                            for (_, handle) in prompt_tasks.drain() {
                                handle.abort();
                            }
                            cancel_all_pending(&shared);
                            shared.shutdown.store(true, Ordering::Relaxed);
                            return Ok(());
                        }
                        AcpCommand::Connect(_) => emit(
                            &shared,
                            AcpEvent::Error {
                                message: "已经连接 Agent，请先断开".to_string(),
                                fatal: false,
                            },
                        ),
                    }
                }
                for (_, handle) in prompt_tasks.drain() {
                    handle.abort();
                }
                Ok(())
            }
        })
        .await;

    cancel_all_pending(shared);
    connect_result.map_err(|err| format!("ACP 连接失败：{err}"))?;
    Ok("已断开".to_string())
}

async fn host_request(
    shared: &Shared,
    session_id: &str,
    request: HostRequest,
    timeout_secs: Option<u64>,
) -> HostReply {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let request_id = NEXT_REQUEST_ID.fetch_add(1, Ordering::Relaxed);
    lock(&shared.pending).insert(
        request_id,
        PendingEntry {
            session_id: session_id.to_string(),
            tx,
        },
    );
    if shared
        .events
        .send(AcpEvent::HostRequest {
            request_id,
            request,
        })
        .is_err()
    {
        lock(&shared.pending).remove(&request_id);
        return HostReply::Cancelled;
    }
    let reply = match timeout_secs {
        Some(secs) => match tokio::time::timeout(Duration::from_secs(secs), rx).await {
            Ok(Ok(reply)) => reply,
            _ => HostReply::Cancelled,
        },
        // 权限确认不自动超时，等待用户点选或会话取消。
        None => rx.await.unwrap_or(HostReply::Cancelled),
    };
    lock(&shared.pending).remove(&request_id);
    reply
}

fn cancel_pending_for_session(shared: &Shared, session_id: &str) {
    let mut pending = lock(&shared.pending);
    let ids: Vec<u64> = pending
        .iter()
        .filter(|(_, entry)| entry.session_id == session_id)
        .map(|(id, _)| *id)
        .collect();
    for id in ids {
        if let Some(entry) = pending.remove(&id) {
            let _ = entry.tx.send(HostReply::Cancelled);
        }
    }
}

fn cancel_all_pending(shared: &Shared) {
    let mut pending = lock(&shared.pending);
    for (_, entry) in pending.drain() {
        let _ = entry.tx.send(HostReply::Cancelled);
    }
}
