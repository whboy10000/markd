//! 基于 ACP 的文章上下文自动补全（后台连接、补全调度、幽灵文字）。
//!
//! 设计要点：
//! - 启动后按配置在后台静默连接默认智能体并预创建隐藏会话，打开 ACP 面板时不抢连接；
//! - 只在用户真正于活动块末尾输入后防抖触发，文档/光标/标签页变化立即取消上一请求；
//! - 请求上下文包含标题路径、相邻块与当前块可编辑文本，只要求返回紧接光标的续写；
//! - 回复经质量过滤后以「幽灵文字」叠加在编辑区，不写入 `Document`；`Tab` 接受时
//!   走编辑器命令并只记一步撤销，`Esc` 取消；
//! - 支持缓存、限流、失败退避、超时取消、工具调用拦截与性能统计。

use crate::ast::Block;
use crate::document::Document;
use crate::editor::{self, EditorState, GhostCompletion};
use markd_acp::cloud_completion::{self, CloudStreamEvent};
use markd_acp::local_completion::{self, LocalModelInfo, LocalStreamEvent};
use markd_acp::{
    AcpConfig, AcpEvent, AcpRuntime, AcpUpdate, AgentConfig, ConnectionState, HostReply,
    HostRequest, SessionConfigKindInfo, SessionConfigOptionInfo, SessionConfigValue,
    default_config_path,
};
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::Duration;

/// 两次请求之间的最小间隔（秒），避免连续输入时频繁打扰模型。
const MIN_REQUEST_INTERVAL: f64 = 0.25;
/// 本地 / 直连云端 API 等快速通道就绪后的防抖（秒）。
const LOCAL_DEBOUNCE: f64 = 0.14;
const FAST_DEBOUNCE: f64 = 0.15;
/// 单次 ACP 补全请求的最长等待（秒），超过后取消并丢弃过期回复。
const REQUEST_TIMEOUT: f64 = 12.0;
/// 本地模型首次加载可能需要数秒，给更宽松的超时避免冷启动被误杀。
const LOCAL_REQUEST_TIMEOUT: f64 = 30.0;
/// 直连云端 API 的等待超时（秒）。
const API_REQUEST_TIMEOUT: f64 = 20.0;
/// 取消后等待智能体结束当前轮的最长时间（秒）；超时则重建连接，避免会话卡死。
const CANCEL_GRACE: f64 = 4.0;
const CACHE_CAPACITY: usize = 64;
const MAX_RAW_CHARS: usize = 1200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CompletionBlockKind {
    Paragraph,
    Heading,
    List,
    Quote,
}

impl CompletionBlockKind {
    fn label(self) -> &'static str {
        match self {
            CompletionBlockKind::Paragraph => "普通段落",
            CompletionBlockKind::Heading => "标题",
            CompletionBlockKind::List => "列表",
            CompletionBlockKind::Quote => "引用",
        }
    }

    fn rule(self) -> &'static str {
        match self {
            CompletionBlockKind::Paragraph => {
                "当前是普通段落，可以续写一到三行，但不要额外添加标题或列表标记。"
            }
            CompletionBlockKind::Heading => "当前是标题编辑态，只续写同一行标题文字，不要换行。",
            CompletionBlockKind::List => {
                "当前是列表编辑态，编辑缓冲不含列表标记；续写每一项只写正文，新列表项之间用换行分隔，不要输出 “- ”、“1. ” 等列表标记。"
            }
            CompletionBlockKind::Quote => {
                "当前是引用编辑态，编辑缓冲不含 “> ” 前缀；续写不要输出 “> ” 前缀，多行之间用换行分隔。"
            }
        }
    }

    fn max_lines(self) -> usize {
        match self {
            CompletionBlockKind::Heading => 1,
            _ => 3,
        }
    }

    fn max_chars(self) -> usize {
        match self {
            CompletionBlockKind::Heading => 80,
            _ => 180,
        }
    }
}

/// 性能与质量统计，供设置页提示与回归测试断言。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CompletionStats {
    pub requests: u64,
    pub completions_shown: u64,
    pub accepted: u64,
    pub dismissed: u64,
    pub cache_hits: u64,
    pub failures: u64,
    pub total_latency_ms: u64,
}

impl CompletionStats {
    pub fn average_latency_ms(&self) -> u64 {
        if self.requests == 0 {
            0
        } else {
            self.total_latency_ms / self.requests
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GhostSource {
    Local,
    CloudApi,
    Cloud,
}


struct PendingRequest {
    block: usize,
    cursor: usize,
    doc_rev: u64,
    started: f64,
    raw: String,
    kind: CompletionBlockKind,
    prefix: String,
    context_key: u64,
}

impl PendingRequest {
    fn context(&self) -> (&str, CompletionBlockKind) {
        (&self.prefix, self.kind)
    }
}

/// 本地 Ollama 补全请求：线程流式把分片送回 UI 线程。
struct LocalPending {
    block: usize,
    cursor: usize,
    doc_rev: u64,
    started: f64,
    raw: String,
    kind: CompletionBlockKind,
    prefix: String,
    context_key: u64,
    shown: bool,
    cancel: Arc<AtomicBool>,
    rx: Receiver<LocalStreamEvent>,
}

impl LocalPending {
    fn context(&self) -> (&str, CompletionBlockKind) {
        (&self.prefix, self.kind)
    }
}

/// 直连云端 API 补全请求（SSE 流式）。
struct ApiPending {
    block: usize,
    cursor: usize,
    doc_rev: u64,
    started: f64,
    raw: String,
    kind: CompletionBlockKind,
    prefix: String,
    context_key: u64,
    shown: bool,
    cancel: Arc<AtomicBool>,
    rx: Receiver<CloudStreamEvent>,
}

impl ApiPending {
    fn context(&self) -> (&str, CompletionBlockKind) {
        (&self.prefix, self.kind)
    }
}

pub(crate) struct CompletionService {
    config_path: PathBuf,
    prefs: AcpConfig,
    runtime: Option<AcpRuntime>,
    conn: ConnectionState,
    conn_message: String,
    active_agent: Option<AgentConfig>,
    ready_agent_name: String,
    session_id: Option<String>,
    creating_session: bool,
    busy_session: bool,
    cancel_deadline: Option<f64>,
    last_error: Option<String>,
    auth_required: bool,
    restart_requested: bool,
    connect_deadline: Option<f64>,
    next_retry_at: f64,
    failure_count: u32,
    backoff_until: f64,
    request: Option<PendingRequest>,
    api_request: Option<ApiPending>,
    api_last_error: Option<String>,
    api_failure_count: u32,
    api_backoff_until: f64,
    local_request: Option<LocalPending>,
    local_models: Option<Vec<LocalModelInfo>>,
    local_probe_error: Option<String>,
    local_probe_rx: Option<Receiver<Result<Vec<LocalModelInfo>, String>>>,
    local_probe_url: Option<String>,
    local_probe_next_at: f64,
    local_last_error: Option<String>,
    local_failure_count: u32,
    local_backoff_until: f64,
    ghost_source: Option<GhostSource>,
    last_request_at: f64,
    last_sig: Option<u64>,
    dirty_since: Option<f64>,
    suppressed_sig: Option<u64>,
    ime_composing: bool,
    cache: HashMap<u64, String>,
    cache_order: VecDeque<u64>,
    stats: CompletionStats,
}

impl Default for CompletionService {
    fn default() -> Self {
        Self::new()
    }
}

impl CompletionService {
    pub fn new() -> Self {
        Self::with_config_path(default_config_path())
    }

    #[cfg(test)]
    pub fn disabled_for_tests() -> Self {
        let mut svc = Self::with_config_path(PathBuf::from("__markd_completion_test_disabled__"));
        svc.prefs.auto_connect = false;
        svc.prefs.auto_complete = false;
        svc.prefs.local_completion = false;
        svc.prefs.cloud_api_enabled = false;
        svc
    }

    pub fn with_config_path(path: PathBuf) -> Self {
        let prefs = AcpConfig::load(&path);
        Self {
            config_path: path,
            prefs,
            runtime: None,
            conn: ConnectionState::Disconnected,
            conn_message: String::new(),
            active_agent: None,
            ready_agent_name: String::new(),
            session_id: None,
            creating_session: false,
            busy_session: false,
            cancel_deadline: None,
            last_error: None,
            auth_required: false,
            restart_requested: false,
            connect_deadline: None,
            next_retry_at: 0.0,
            failure_count: 0,
            backoff_until: 0.0,
            request: None,
            api_request: None,
            api_last_error: None,
            api_failure_count: 0,
            api_backoff_until: 0.0,
            local_request: None,
            local_models: None,
            local_probe_error: None,
            local_probe_rx: None,
            local_probe_url: None,
            local_probe_next_at: 0.0,
            local_last_error: None,
            local_failure_count: 0,
            local_backoff_until: 0.0,
            ghost_source: None,
            last_request_at: f64::NEG_INFINITY,
            last_sig: None,
            dirty_since: None,
            suppressed_sig: None,
            ime_composing: false,
            cache: HashMap::new(),
            cache_order: VecDeque::new(),
            stats: CompletionStats::default(),
        }
    }

    /// 设置页保存 ACP / 本地补全配置后调用：重读开关并在下一帧重连、重探测模型。
    pub fn sync_preferences_from_disk(&mut self) {
        self.prefs = AcpConfig::load(&self.config_path);
        self.restart_requested = true;
        self.last_error = None;
        self.auth_required = false;
        self.connect_deadline = None;
        self.local_probe_rx = None;
        self.local_models = None;
        self.local_probe_error = None;
        self.local_probe_url = None;
        self.local_probe_next_at = 0.0;
        self.local_last_error = None;
        self.local_failure_count = 0;
        self.local_backoff_until = 0.0;
        self.local_request = None;
        self.api_request = None;
        self.api_last_error = None;
        self.api_failure_count = 0;
        self.api_backoff_until = 0.0;
        self.cache.clear();
        self.cache_order.clear();
        self.ghost_source = None;
        self.last_sig = None;
        self.dirty_since = None;
        self.suppressed_sig = None;
    }

    fn local_ready(&self) -> bool {
        self.prefs.local_completion
            && !self.prefs.local_model.trim().is_empty()
            && local_completion::model_installed(
                self.local_models.as_deref().unwrap_or(&[]),
                &self.prefs.local_model,
            )
    }

    fn cloud_ready(&self) -> bool {
        self.prefs.auto_connect
            && self.prefs.auto_complete
            && self.conn == ConnectionState::Ready
            && self.session_id.is_some()
    }

    fn api_ready(&self) -> bool {
        self.prefs.auto_complete
            && self.prefs.cloud_api_enabled
            && !self.prefs.cloud_api_base_url.trim().is_empty()
            && !self.prefs.cloud_api_key.trim().is_empty()
            && !self.prefs.cloud_api_model.trim().is_empty()
    }

    fn ghost_is_fast(&self) -> bool {
        matches!(self.ghost_source, Some(GhostSource::Local | GhostSource::CloudApi))
    }

    /// 设置页顶部的后台补全状态说明（本地 / 云端双通道分别展示）。
    pub fn status_text(&self) -> String {
        if !self.prefs.auto_complete {
            return "文章自动补全已关闭".to_string();
        }
        let local_on = self.prefs.local_completion;
        let api_on = self.prefs.cloud_api_enabled;
        let cloud_on = self.prefs.auto_connect;
        if !local_on && !api_on && !cloud_on {
            return "云端补全与本地补全均已关闭".to_string();
        }
        let mut parts: Vec<String> = Vec::new();
        if local_on {
            if self.local_ready() {
                parts.push(format!("本地补全已就绪（{}）", self.prefs.local_model));
            } else if let Some(err) = self
                .local_last_error
                .as_deref()
                .or(self.local_probe_error.as_deref())
            {
                parts.push(format!("本地模型未就绪：{err}"));
            } else if self.local_models.is_some() {
                parts.push(format!(
                    "本地模型未就绪：未安装 {}，请执行 ollama pull {}",
                    self.prefs.local_model, self.prefs.local_model
                ));
            } else {
                parts.push("正在检测本地 Ollama 模型…".to_string());
            }
        }
        if api_on {
            if self.api_ready() {
                parts.push(format!("云端API已就绪（{}）", self.prefs.cloud_api_model.trim()));
            } else if let Some(err) = self.api_last_error.as_deref() {
                parts.push(format!("云端API未就绪：{err}"));
            } else {
                parts.push("云端API未配置：请在设置里填写 API 地址、Key 与模型".to_string());
            }
        }
        if cloud_on {
            if let Some(err) = self.last_error.as_deref() {
                parts.push(format!("云端补全未就绪：{err}"));
            } else {
                match self.conn {
                    ConnectionState::Ready if self.session_id.is_some() => {
                        let name = if self.ready_agent_name.is_empty() {
                            self.active_agent
                                .as_ref()
                                .map(|a| a.name.as_str())
                                .unwrap_or("默认智能体")
                        } else {
                            self.ready_agent_name.as_str()
                        };
                        parts.push(format!("云端补全已就绪（{name}）"));
                    }
                    ConnectionState::Ready => parts.push("正在创建云端补全会话…".into()),
                    ConnectionState::Connecting | ConnectionState::Initializing => {
                        parts.push("正在后台启动默认智能体…".into())
                    }
                    ConnectionState::Disconnected => {
                        parts.push("云端补全未连接（稍后自动重试）".into())
                    }
                }
            }
        }
        let mut text = parts.join(" · ");
        if self.stats.requests > 0 {
            text.push_str(&format!(
                " · 已请求 {} 次 · 平均 {}ms · 缓存命中 {} 次",
                self.stats.requests,
                self.stats.average_latency_ms(),
                self.stats.cache_hits
            ));
        }
        text
    }

    fn desired_agent(&self) -> Option<AgentConfig> {
        let id = self.prefs.completion_agent_id()?;
        let agent = self.prefs.agent(&id)?.clone();
        if agent.command.trim().is_empty() {
            None
        } else {
            Some(agent)
        }
    }

    fn auto_enabled(&self) -> bool {
        self.prefs.auto_connect && self.prefs.auto_complete
    }

    fn reset_connection(&mut self, reason: Option<String>) {
        self.runtime = None;
        self.conn = ConnectionState::Disconnected;
        self.conn_message.clear();
        self.active_agent = None;
        self.ready_agent_name.clear();
        self.session_id = None;
        self.creating_session = false;
        self.busy_session = false;
        self.cancel_deadline = None;
        self.request = None;
        self.connect_deadline = None;
        if let Some(reason) = reason {
            self.last_error = Some(reason);
        }
    }

    fn connect_agent(&mut self, agent: AgentConfig, now: f64) {
        self.runtime = None;
        self.conn = ConnectionState::Connecting;
        self.conn_message = format!("正在启动 {}", agent.name);
        self.active_agent = Some(agent.clone());
        self.ready_agent_name.clear();
        self.session_id = None;
        self.creating_session = false;
        self.busy_session = false;
        self.cancel_deadline = None;
        self.request = None;
        self.auth_required = false;
        self.connect_deadline = Some(now + 15.0);
        let runtime = AcpRuntime::spawn();
        if runtime.handle().connect(agent) {
            self.runtime = Some(runtime);
            self.last_error = None;
            self.next_retry_at = now + 2.0;
        } else {
            self.last_error = Some("后台运行时已停止".to_string());
            self.next_retry_at = now + 5.0;
            self.conn = ConnectionState::Disconnected;
        }
    }

    fn ensure_connection(&mut self, now: f64, _doc: &Document, ctx: &egui::Context) {
        if self.restart_requested {
            self.restart_requested = false;
            self.reset_connection(None);
        }
        if !self.auto_enabled() {
            if self.runtime.is_some() || self.active_agent.is_some() {
                self.reset_connection(None);
            }
            return;
        }
        let Some(desired) = self.desired_agent() else {
            if self.runtime.is_some() {
                self.reset_connection(None);
            }
            self.last_error = Some("没有可用的默认智能体".to_string());
            return;
        };
        let need_connect = self.runtime.is_none()
            || self.conn == ConnectionState::Disconnected
            || self.active_agent.as_ref() != Some(&desired);
        if need_connect && now >= self.next_retry_at {
            self.connect_agent(desired, now);
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        if self.auth_required {
            // 用户在右侧面板完成登录后无需改配置也能自动恢复：每 30 秒重试一次。
            ctx.request_repaint_after(Duration::from_secs_f64(
                (self.next_retry_at - now).max(1.0).min(30.0),
            ));
            return;
        }
        if matches!(
            self.conn,
            ConnectionState::Connecting | ConnectionState::Initializing
        ) || self.creating_session
            || self.conn == ConnectionState::Disconnected
        {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    fn poll_events(&mut self, now: f64, doc: &Document, editor: &mut EditorState) {
        let events = self
            .runtime
            .as_ref()
            .map(|rt| rt.drain_events())
            .unwrap_or_default();
        if events.is_empty() {
            return;
        }
        for event in events {
            match event {
                AcpEvent::Connection { state, message } => {
                    self.conn = state;
                    self.conn_message = message.unwrap_or_default();
                    if state == ConnectionState::Ready {
                        self.connect_deadline = None;
                    }
                    if state == ConnectionState::Disconnected {
                        self.connect_deadline = None;
                        self.session_id = None;
                        self.creating_session = false;
                        self.busy_session = false;
                        self.request = None;
                        self.cancel_deadline = None;
                        self.next_retry_at = now + 2.0;
                        if !self.ghost_is_fast() {
                            editor.ghost_completion = None;
                            self.ghost_source = None;
                        }
                    }
                }
                AcpEvent::Ready { agent_name, .. } => {
                    self.ready_agent_name = agent_name;
                    self.conn = ConnectionState::Ready;
                    self.connect_deadline = None;
                    if self.session_id.is_none() && !self.creating_session {
                        self.creating_session = true;
                        let cwd = completion_cwd(doc);
                        let ok = self
                            .runtime
                            .as_ref()
                            .is_some_and(|rt| rt.handle().new_session(cwd));
                        if !ok {
                            self.creating_session = false;
                            self.note_failure(now, "创建补全会话失败");
                        }
                    }
                }
                AcpEvent::AuthRequired { .. } => {
                    self.auth_required = true;
                    self.request = None;
                    self.busy_session = false;
                    self.cancel_deadline = None;
                    self.next_retry_at = now + 30.0;
                    self.last_error = Some("智能体需要登录认证，请在右侧 ACP 面板完成登录".into());
                    if !self.ghost_is_fast() {
                        editor.ghost_completion = None;
                        self.ghost_source = None;
                    }
                }
                AcpEvent::SessionCreated {
                    session_id,
                    config_options,
                    ..
                } => {
                    // 续写场景关闭思考强度 / 推理开关，直接问、直接答，避免首字被思考拖慢。
                    if let Some((config_id, value)) = quiet_thought_choice(&config_options)
                        && let Some(rt) = &self.runtime
                    {
                        rt.handle()
                            .set_config_option(session_id.clone(), config_id, value);
                    }
                    self.session_id = Some(session_id);
                    self.creating_session = false;
                    self.auth_required = false;
                    self.connect_deadline = None;
                    self.last_error = None;
                }
                AcpEvent::Update { session_id, update } => {
                    if self.session_id.as_deref() != Some(session_id.as_str()) {
                        continue;
                    }
                    match update {
                        AcpUpdate::AgentMessage(text) => {
                            self.apply_agent_chunk(&text, doc, editor);
                        }
                        AcpUpdate::ToolCall(_) | AcpUpdate::ToolCallUpdate { .. } => {
                            self.abort_for_tool_call(now, editor);
                        }
                        _ => {}
                    }
                }
                AcpEvent::HostRequest {
                    request_id,
                    request,
                } => {
                    let is_mutating = matches!(
                        request,
                        HostRequest::WriteTextFile { .. } | HostRequest::Permission { .. }
                    );
                    if let Some(rt) = &self.runtime {
                        rt.handle().reply_host(request_id, HostReply::Cancelled);
                    }
                    if is_mutating || self.request.is_some() {
                        self.abort_request(now, "智能体请求了额外操作，已取消本次补全");
                        if !self.ghost_is_fast() {
                            editor.ghost_completion = None;
                            self.ghost_source = None;
                        }
                    }
                }
                AcpEvent::TurnFinished { session_id, .. } => {
                    if self.session_id.as_deref() != Some(session_id.as_str()) {
                        continue;
                    }
                    self.busy_session = false;
                    self.cancel_deadline = None;
                    let Some(req) = self.request.take() else {
                        continue;
                    };
                    let elapsed_ms = ((now - req.started).max(0.0) * 1000.0) as u64;
                    self.stats.total_latency_ms += elapsed_ms;
                    let (prefix, kind) = req.context();
                    let clean = sanitize_completion(&req.raw, prefix, kind);
                    if clean.is_empty() {
                        self.stats.failures += 1;
                        continue;
                    }
                    if req.doc_rev == doc.rev
                        && req.block == editor.active
                        && req.cursor == editor.last_cursor
                        && editor.sel.is_none()
                        && editor.cross_sel.is_none()
                    {
                        // 云端结果比本地 / 直连 API 更完整：停止快速通道并用云端文字替换幽灵。
                        self.cancel_local_inflight();
                        self.cancel_api_inflight();
                        editor.ghost_completion = Some(GhostCompletion {
                            block: req.block,
                            cursor: req.cursor,
                            doc_rev: req.doc_rev,
                            text: clean.clone(),
                        });
                        self.ghost_source = Some(GhostSource::Cloud);
                        self.stats.completions_shown += 1;
                    }
                    self.failure_count = 0;
                    self.backoff_until = 0.0;
                    self.put_cache(req.context_key, clean);
                }
                AcpEvent::Error { message, fatal } => {
                    self.last_error = Some(message);
                    self.request = None;
                    self.busy_session = false;
                    self.cancel_deadline = None;
                    if !self.ghost_is_fast() {
                        editor.ghost_completion = None;
                        self.ghost_source = None;
                    }
                    if fatal {
                        self.reset_connection(Some(
                            self.last_error
                                .clone()
                                .unwrap_or_else(|| "后台连接已断开".into()),
                        ));
                        self.next_retry_at = now + 3.0;
                    } else {
                        self.note_failure(now, "补全请求失败");
                    }
                }
            }
        }
    }

    fn apply_agent_chunk(&mut self, text: &str, doc: &Document, editor: &mut EditorState) {
        if text.is_empty() {
            return;
        }
        let update = {
            let Some(req) = self.request.as_mut() else {
                return;
            };
            await_chunk_into(req, text);
            let (prefix, kind) = req.context();
            let clean = sanitize_completion(&req.raw, prefix, kind);
            if clean.is_empty()
                || req.doc_rev != doc.rev
                || req.block != editor.active
                || req.cursor != editor.last_cursor
                || editor.sel.is_some()
                || editor.cross_sel.is_some()
            {
                None
            } else {
                Some((req.block, req.cursor, req.doc_rev, clean))
            }
        };
        if let Some((block, cursor, doc_rev, text)) = update {
            self.cancel_local_inflight();
            self.cancel_api_inflight();
            editor.ghost_completion = Some(GhostCompletion {
                block,
                cursor,
                doc_rev,
                text,
            });
            self.ghost_source = Some(GhostSource::Cloud);
        }
    }

    /// 消费本地 Ollama 流式分片：先显示即时预览，云端结果到达后再覆盖为更完整的版本。
    fn poll_local_events(&mut self, now: f64, doc: &Document, editor: &mut EditorState) {
        if self
            .local_request
            .as_ref()
            .is_some_and(|r| now - r.started > LOCAL_REQUEST_TIMEOUT)
        {
            self.cancel_local_inflight();
            self.record_local_failure(now, "本地补全响应超时，已丢弃");
            if self.ghost_source == Some(GhostSource::Local) {
                editor.ghost_completion = None;
                self.ghost_source = None;
            }
            return;
        }
        let mut events = Vec::new();
        if let Some(req) = self.local_request.as_ref() {
            while let Ok(ev) = req.rx.try_recv() {
                events.push(ev);
                if events.len() >= 64 {
                    break;
                }
            }
        }
        if events.is_empty() {
            return;
        }
        for ev in events {
            match ev {
                LocalStreamEvent::Chunk(text) => {
                    if self.ghost_source == Some(GhostSource::Cloud) {
                        continue;
                    }
                    let mut shown_now = false;
                    let mut update = None;
                    if let Some(req) = self.local_request.as_mut() {
                        req.raw.push_str(&text);
                        if req.raw.chars().count() > MAX_RAW_CHARS {
                            req.raw = req.raw.chars().take(MAX_RAW_CHARS).collect();
                        }
                        let (prefix, kind) = req.context();
                        let clean = sanitize_completion(&req.raw, prefix, kind);
                        if !clean.is_empty()
                            && req.doc_rev == doc.rev
                            && req.block == editor.active
                            && req.cursor == editor.last_cursor
                            && editor.sel.is_none()
                            && editor.cross_sel.is_none()
                        {
                            if !req.shown {
                                req.shown = true;
                                shown_now = true;
                            }
                            update = Some((req.block, req.cursor, req.doc_rev, clean));
                        }
                    }
                    if shown_now {
                        self.stats.completions_shown += 1;
                    }
                    if let Some((block, cursor, doc_rev, text)) = update {
                        editor.ghost_completion = Some(GhostCompletion {
                            block,
                            cursor,
                            doc_rev,
                            text,
                        });
                        self.ghost_source = Some(GhostSource::Local);
                        self.local_last_error = None;
                        self.local_failure_count = 0;
                        self.local_backoff_until = 0.0;
                    }
                }
                LocalStreamEvent::Done => {
                    let Some(req) = self.local_request.take() else {
                        continue;
                    };
                    let elapsed_ms = ((now - req.started).max(0.0) * 1000.0) as u64;
                    self.stats.total_latency_ms += elapsed_ms;
                    // 只有云端没有接过幽灵文字时才缓存本地结果，避免本地短结果覆盖云端细化结果。
                    if self.ghost_source == Some(GhostSource::Local) && self.request.is_none() {
                        let (prefix, kind) = req.context();
                        let clean = sanitize_completion(&req.raw, prefix, kind);
                        if !clean.is_empty() {
                            self.put_cache(req.context_key, clean);
                        }
                    }
                }
                LocalStreamEvent::Error(err) => {
                    let Some(req) = self.local_request.take() else {
                        continue;
                    };
                    let _ = req;
                    self.record_local_failure(now, &err);
                    if self.ghost_source == Some(GhostSource::Local) {
                        editor.ghost_completion = None;
                        self.ghost_source = None;
                    }
                }
            }
        }
    }

    /// 消费直连云端 API 的 SSE 流式分片：首字到达即可显示幽灵文字。
    fn poll_api_events(&mut self, now: f64, doc: &Document, editor: &mut EditorState) {
        if self
            .api_request
            .as_ref()
            .is_some_and(|r| now - r.started > API_REQUEST_TIMEOUT)
        {
            self.cancel_api_inflight();
            self.record_api_failure(now, "云端API响应超时，已丢弃");
            if self.ghost_source == Some(GhostSource::CloudApi) {
                editor.ghost_completion = None;
                self.ghost_source = None;
            }
            return;
        }
        let mut events = Vec::new();
        if let Some(req) = self.api_request.as_ref() {
            while let Ok(ev) = req.rx.try_recv() {
                events.push(ev);
                if events.len() >= 64 {
                    break;
                }
            }
        }
        if events.is_empty() {
            return;
        }
        for ev in events {
            match ev {
                CloudStreamEvent::Chunk(text) => {
                    // ACP 已接管（优先级更高）时忽略较慢的 API 分片。
                    if self.ghost_source == Some(GhostSource::Cloud) {
                        continue;
                    }
                    let mut shown_now = false;
                    let mut update = None;
                    if let Some(req) = self.api_request.as_mut() {
                        req.raw.push_str(&text);
                        if req.raw.chars().count() > MAX_RAW_CHARS {
                            req.raw = req.raw.chars().take(MAX_RAW_CHARS).collect();
                        }
                        let (prefix, kind) = req.context();
                        let clean = sanitize_completion(&req.raw, prefix, kind);
                        if !clean.is_empty()
                            && req.doc_rev == doc.rev
                            && req.block == editor.active
                            && req.cursor == editor.last_cursor
                            && editor.sel.is_none()
                            && editor.cross_sel.is_none()
                        {
                            if !req.shown {
                                req.shown = true;
                                shown_now = true;
                            }
                            update = Some((req.block, req.cursor, req.doc_rev, clean));
                        }
                    }
                    if shown_now {
                        self.stats.completions_shown += 1;
                    }
                    if let Some((block, cursor, doc_rev, text)) = update {
                        self.cancel_local_inflight();
                        editor.ghost_completion = Some(GhostCompletion {
                            block,
                            cursor,
                            doc_rev,
                            text,
                        });
                        self.ghost_source = Some(GhostSource::CloudApi);
                        self.api_last_error = None;
                        self.api_failure_count = 0;
                        self.api_backoff_until = 0.0;
                    }
                }
                CloudStreamEvent::Done => {
                    let Some(req) = self.api_request.take() else {
                        continue;
                    };
                    let elapsed_ms = ((now - req.started).max(0.0) * 1000.0) as u64;
                    self.stats.total_latency_ms += elapsed_ms;
                    if self.ghost_source == Some(GhostSource::CloudApi) && self.request.is_none() {
                        let (prefix, kind) = req.context();
                        let clean = sanitize_completion(&req.raw, prefix, kind);
                        if !clean.is_empty() {
                            self.put_cache(req.context_key, clean);
                        }
                    }
                }
                CloudStreamEvent::Error(err) => {
                    let Some(req) = self.api_request.take() else {
                        continue;
                    };
                    let _ = req;
                    self.record_api_failure(now, &err);
                    if self.ghost_source == Some(GhostSource::CloudApi) {
                        editor.ghost_completion = None;
                        self.ghost_source = None;
                    }
                }
            }
        }
    }

    fn record_api_failure(&mut self, now: f64, message: &str) {
        self.stats.failures += 1;
        self.api_last_error = Some(message.to_string());
        self.api_failure_count = self.api_failure_count.saturating_add(1).min(6);
        let delay = (0.5 * 2f64.powi((self.api_failure_count as i32 - 1).max(0))).min(15.0);
        self.api_backoff_until = now + delay;
    }

    /// 后台探测本机 Ollama 及已安装模型；失败后定时重试，用户启动 Ollama 后自动恢复。
    fn ensure_local_probe(&mut self, now: f64, ctx: &egui::Context) {
        if !self.prefs.auto_complete || !self.prefs.local_completion {
            self.local_probe_rx = None;
            self.local_models = None;
            self.local_probe_error = None;
            self.local_probe_url = None;
            return;
        }
        if let Some(rx) = self.local_probe_rx.as_ref() {
            match rx.try_recv() {
                Ok(Ok(models)) => {
                    self.local_probe_rx = None;
                    let ready = local_completion::model_installed(&models, &self.prefs.local_model);
                    self.local_probe_next_at = now + if ready { 30.0 } else { 8.0 };
                    self.local_models = Some(models);
                    self.local_probe_error = None;
                    ctx.request_repaint();
                }
                Ok(Err(err)) => {
                    self.local_probe_rx = None;
                    self.local_probe_next_at = now + 8.0;
                    self.local_probe_error = Some(err);
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100));
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.local_probe_rx = None;
                    self.local_probe_next_at = now + 8.0;
                }
            }
        }
        let base = self.prefs.local_base_url.trim().trim_end_matches('/').to_string();
        let base = if base.is_empty() {
            local_completion::DEFAULT_LOCAL_BASE_URL.to_string()
        } else {
            base
        };
        if self.local_probe_url.as_deref() != Some(base.as_str()) {
            self.local_probe_url = Some(base.clone());
            self.local_models = None;
            self.local_probe_error = None;
            self.local_probe_next_at = 0.0;
            self.local_last_error = None;
        }
        if self.local_probe_rx.is_none()
            && self.local_models.is_none()
            && self.local_probe_error.is_none()
            && now >= self.local_probe_next_at
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let url = base.clone();
            std::thread::spawn(move || {
                let _ = tx.send(local_completion::probe_ollama(&url));
            });
            self.local_probe_rx = Some(rx);
            self.local_probe_next_at = now + 8.0;
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if self.local_probe_rx.is_none() && now >= self.local_probe_next_at {
            // 定期重新探测，识别用户新拉取的模型 / 新启动的 Ollama。
            let (tx, rx) = std::sync::mpsc::channel();
            let url = base;
            std::thread::spawn(move || {
                let _ = tx.send(local_completion::probe_ollama(&url));
            });
            self.local_probe_rx = Some(rx);
            self.local_probe_next_at = now + 30.0;
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if self.local_probe_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if self.local_probe_next_at > now {
            ctx.request_repaint_after(Duration::from_secs_f64(
                (self.local_probe_next_at - now).clamp(1.0, 30.0),
            ));
        }
    }

    fn record_local_failure(&mut self, now: f64, message: &str) {
        self.stats.failures += 1;
        self.local_last_error = Some(message.to_string());
        self.local_failure_count = self.local_failure_count.saturating_add(1).min(8);
        let delay =
            (1.0 * 2f64.powi((self.local_failure_count as i32 - 1).max(0))).min(30.0);
        self.local_backoff_until = now + delay;
        // 本地请求失败多与 Ollama / 模型变动有关，尽快重新探测模型列表。
        self.local_probe_error = None;
        self.local_models = None;
        self.local_probe_url = None;
        self.local_probe_next_at = now + 2.0;
    }

    fn abort_for_tool_call(&mut self, now: f64, editor: &mut EditorState) {
        if !self.ghost_is_fast() {
            editor.ghost_completion = None;
            self.ghost_source = None;
        }
        if self.request.is_some() {
            self.abort_request(now, "智能体尝试调用工具，已取消本次补全");
        }
    }

    fn abort_request(&mut self, now: f64, message: &str) {
        // 先发取消再记录失败：note_failure 会清空 request，必须在清空前拿到会话。
        self.cancel_cloud_inflight(now);
        self.record_backoff(now, message);
        if self.cancel_deadline.is_none() {
            self.busy_session = false;
        }
    }

    fn record_backoff(&mut self, now: f64, message: &str) {
        self.stats.failures += 1;
        self.failure_count = self.failure_count.saturating_add(1).min(8);
        let delay = (1.0 * 2f64.powi((self.failure_count as i32 - 1).max(0))).min(30.0);
        self.backoff_until = now + delay;
        self.last_error = Some(message.to_string());
    }

    fn note_failure(&mut self, now: f64, message: &str) {
        self.record_backoff(now, message);
        self.request = None;
        self.busy_session = false;
    }

    fn cancel_cloud_inflight(&mut self, now: f64) {
        let Some(_req) = self.request.take() else {
            return;
        };
        if let Some(session) = self.session_id.clone()
            && let Some(rt) = &self.runtime
        {
            rt.handle().cancel(session);
        }
        self.busy_session = true;
        self.cancel_deadline = Some(now + CANCEL_GRACE);
    }

    fn cancel_local_inflight(&mut self) {
        if let Some(req) = self.local_request.take() {
            req.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn cancel_api_inflight(&mut self) {
        if let Some(req) = self.api_request.take() {
            req.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn cancel_all_inflight(&mut self, now: f64) {
        self.cancel_cloud_inflight(now);
        self.cancel_local_inflight();
        self.cancel_api_inflight();
    }

    fn put_cache(&mut self, key: u64, value: String) {
        if self.cache.insert(key, value).is_none() {
            self.cache_order.push_back(key);
        }
        while self.cache_order.len() > CACHE_CAPACITY {
            if let Some(old) = self.cache_order.pop_front() {
                self.cache.remove(&old);
            }
        }
    }

    fn state_signature(doc: &Document, editor: &EditorState) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        doc.rev.hash(&mut h);
        doc.source().len().hash(&mut h);
        doc.path.as_deref().hash(&mut h);
        editor.active.hash(&mut h);
        editor.last_cursor.hash(&mut h);
        if let Some(b) = doc.blocks.get(editor.active) {
            editor::block_buffer(b).hash(&mut h);
        }
        h.finish()
    }

    fn update_ime_state(&mut self, ctx: &egui::Context) {
        ctx.input(|i| {
            for event in &i.events {
                match event {
                    egui::Event::Ime(ime) => match ime {
                        egui::ImeEvent::Preedit { text, .. } => {
                            self.ime_composing = !text.is_empty();
                        }
                        egui::ImeEvent::Commit(_) => self.ime_composing = false,
                        _ => {}
                    },
                    // 部分输入法（或系统直接上屏）只发 Text / Key 文本而不发 Ime::Commit，
                    // 收到真实输入后必须解除组合态，否则后续续写会一直被挡住。
                    egui::Event::Text(text) if !text.is_empty() => {
                        self.ime_composing = false;
                    }
                    _ => {}
                }
            }
        });
    }

    fn validate_ghost(&mut self, doc: &Document, editor: &mut EditorState) {
        if let Some(ghost) = editor.ghost_completion.as_ref()
            && (ghost.doc_rev != doc.rev
                || ghost.block != editor.active
                || ghost.cursor != editor.last_cursor
                || editor.sel.is_some()
                || editor.cross_sel.is_some())
        {
            editor.ghost_completion = None;
            self.ghost_source = None;
        }
    }

    /// 主循环每帧调用：连接管理、取消过期请求、防抖触发与流式回复消费。
    pub fn tick(
        &mut self,
        ctx: &egui::Context,
        doc: &Document,
        editor: &mut EditorState,
        active: bool,
    ) {
        let now = ctx.input(|i| i.time);
        let ghost_before = editor.ghost_completion.as_ref().map(|g| g.text.clone());
        self.update_ime_state(ctx);
        self.validate_ghost(doc, editor);

        // 文档 / 光标 / 标签页变化：立即取消旧请求并清除旧幽灵文字，重新开始防抖。
        let sig = Self::state_signature(doc, editor);
        if self.last_sig != Some(sig) {
            let first = self.last_sig.is_none();
            self.last_sig = Some(sig);
            if !first {
                self.dirty_since = Some(now);
                self.suppressed_sig = None;
                self.cancel_all_inflight(now);
                editor.ghost_completion = None;
            }
        }

        // 输入法组合期间（候选未上屏）不触发、不显示补全；上屏后由文档变化重新防抖，
        // 因此中文 / 日文等任意输入法提交文字后都能照常续写。
        if self.ime_composing {
            self.dirty_since = None;
            if editor.ghost_completion.is_some()
                || self.request.is_some()
                || self.local_request.is_some()
                || self.api_request.is_some()
            {
                self.cancel_all_inflight(now);
                editor.ghost_completion = None;
                self.ghost_source = None;
            }
        }

        self.poll_events(now, doc, editor);
        self.poll_local_events(now, doc, editor);
        self.poll_api_events(now, doc, editor);
        if matches!(
            self.conn,
            ConnectionState::Connecting | ConnectionState::Initializing
        ) && self.connect_deadline.is_some_and(|d| now >= d)
        {
            self.reset_connection(Some("后台连接智能体超时，稍后自动重试".to_string()));
            self.next_retry_at = now + 2.0;
        }
        self.ensure_connection(now, doc, ctx);
        self.ensure_local_probe(now, ctx);

        // 请求超时：取消并丢弃过期回复，进入退避。本地在途请求单独处理，互不误伤。
        if let Some(req) = self.request.as_ref()
            && now - req.started > REQUEST_TIMEOUT
        {
            self.cancel_cloud_inflight(now);
            self.record_backoff(now, "补全响应超时，已丢弃");
            if !self.ghost_is_fast() {
                editor.ghost_completion = None;
                self.ghost_source = None;
            }
        }
        // 取消后智能体长时间没有结束当前轮：后台重建会话，避免永久卡在 busy。
        if self.busy_session && self.cancel_deadline.is_some_and(|d| now >= d) {
            self.busy_session = false;
            self.cancel_deadline = None;
            self.restart_requested = true;
        }

        self.maybe_request(now, ctx, doc, editor, active);

        let ghost_after = editor.ghost_completion.as_ref().map(|g| g.text.clone());
        if ghost_after != ghost_before {
            ctx.request_repaint();
        }
        if self.request.is_some()
            || self.local_request.is_some()
            || self.api_request.is_some()
            || self.busy_session
            || self.local_probe_rx.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(30));
        } else if let Some(dirty) = self.dirty_since {
            let delay = self.effective_debounce();
            let left = (dirty + delay - now).max(0.015);
            if left > 0.02 {
                ctx.request_repaint_after(Duration::from_secs_f64(left));
            }
        }
    }

    fn effective_debounce(&self) -> f64 {
        let cloud_delay = (self.prefs.completion_delay_ms.clamp(250, 1200) as f64) / 1000.0;
        if self.local_ready() {
            LOCAL_DEBOUNCE.min(cloud_delay)
        } else if self.api_ready() {
            FAST_DEBOUNCE.min(cloud_delay)
        } else {
            cloud_delay
        }
    }

    fn maybe_request(
        &mut self,
        now: f64,
        ctx: &egui::Context,
        doc: &Document,
        editor: &mut EditorState,
        active: bool,
    ) {
        let cloud_ready = self.cloud_ready();
        let local_ready = self.local_ready();
        let api_ready = self.api_ready();
        if !cloud_ready && !local_ready && !api_ready {
            // 本地模型还在后台探测时保留脏标记，探测完成后自动触发一次。
            if self.prefs.auto_complete
                && self.prefs.local_completion
                && self.local_models.is_none()
                && self.local_probe_rx.is_some()
            {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
            return;
        }
        let Some(dirty_at) = self.dirty_since else {
            return;
        };
        if !active
            || !self.prefs.auto_complete
            || editor.read_only
            || !editor.editor_focused
            || editor.sel.is_some()
            || editor.cross_sel.is_some()
            || !editor.table_sel.is_none()
            || self.ime_composing
        {
            self.dirty_since = None;
            return;
        }
        if self.suppressed_sig == self.last_sig {
            self.dirty_since = None;
            return;
        }
        let delay = self.effective_debounce();
        if now - dirty_at < delay {
            ctx.request_repaint_after(Duration::from_secs_f64((dirty_at + delay - now).max(0.015)));
            return;
        }
        let Some((prompt, kind, prefix)) = build_completion_prompt(doc, editor) else {
            self.dirty_since = None;
            return;
        };
        let base_allowed = self.last_request_at + MIN_REQUEST_INTERVAL;
        let cloud_allowed = base_allowed.max(self.backoff_until);
        let local_allowed = base_allowed.max(self.local_backoff_until);
        let api_allowed = base_allowed.max(self.api_backoff_until);
        let can_cloud = cloud_ready
            && self.request.is_none()
            && !self.busy_session
            && now >= cloud_allowed
            && self.session_id.is_some();
        let can_local = local_ready
            && self.local_request.is_none()
            && now >= local_allowed;
        let can_api = api_ready
            && self.api_request.is_none()
            && now >= api_allowed;
        if !can_cloud && !can_local && !can_api {
            let mut next: Option<f64> = None;
            if cloud_ready && self.request.is_none() && !self.busy_session && now < cloud_allowed {
                next = Some(cloud_allowed);
            }
            if local_ready && self.local_request.is_none() && now < local_allowed {
                next = Some(next.map_or(local_allowed, |n| n.min(local_allowed)));
            }
            if api_ready && self.api_request.is_none() && now < api_allowed {
                next = Some(next.map_or(api_allowed, |n| n.min(api_allowed)));
            }
            if let Some(t) = next {
                ctx.request_repaint_after(Duration::from_secs_f64((t - now).max(0.015)));
            }
            return;
        }
        let context_key = stable_hash(&prompt);
        if let Some(cached) = self.cache.get(&context_key).cloned() {
            let block = editor.active;
            let cursor = editor.last_cursor;
            let doc_rev = doc.rev;
            self.stats.cache_hits += 1;
            self.cancel_local_inflight();
            self.cancel_api_inflight();
            editor.ghost_completion = Some(GhostCompletion {
                block,
                cursor,
                doc_rev,
                text: cached,
            });
            self.ghost_source = Some(GhostSource::Cloud);
            self.stats.completions_shown += 1;
            self.dirty_since = None;
            self.last_request_at = now;
            return;
        }
        let block = editor.active;
        let cursor = editor.last_cursor;
        let doc_rev = doc.rev;

        if can_local {
            let base = self.prefs.local_base_url.trim().trim_end_matches('/');
            let base = if base.is_empty() {
                local_completion::DEFAULT_LOCAL_BASE_URL
            } else {
                base
            };
            let cancel = Arc::new(AtomicBool::new(false));
            let rx = local_completion::spawn_generate(
                base.to_string(),
                self.prefs.local_model.clone(),
                prompt.clone(),
                cancel.clone(),
            );
            self.local_request = Some(LocalPending {
                block,
                cursor,
                doc_rev,
                started: now,
                raw: String::new(),
                kind,
                prefix: prefix.clone(),
                context_key,
                shown: false,
                cancel,
                rx,
            });
            self.stats.requests += 1;
            self.last_request_at = now;
            self.dirty_since = None;
            ctx.request_repaint_after(Duration::from_millis(20));
        }
        if can_api {
            let cancel = Arc::new(AtomicBool::new(false));
            let rx = cloud_completion::spawn_chat_completion(
                self.prefs.cloud_api_base_url.clone(),
                self.prefs.cloud_api_key.clone(),
                self.prefs.cloud_api_model.clone(),
                prompt.clone(),
                cancel.clone(),
            );
            self.api_request = Some(ApiPending {
                block,
                cursor,
                doc_rev,
                started: now,
                raw: String::new(),
                kind,
                prefix: prefix.clone(),
                context_key,
                shown: false,
                cancel,
                rx,
            });
            self.stats.requests += 1;
            self.last_request_at = now;
            self.dirty_since = None;
            ctx.request_repaint_after(Duration::from_millis(20));
        }
        if can_cloud {
            let Some(session) = self.session_id.clone() else {
                return;
            };
            let sent = self
                .runtime
                .as_ref()
                .is_some_and(|rt| rt.handle().prompt(session, prompt, Vec::new()));
            if !sent {
                self.note_failure(now, "后台补全运行时已停止");
                if self.local_request.is_none() && self.api_request.is_none() {
                    self.dirty_since = None;
                }
                return;
            }
            self.request = Some(PendingRequest {
                block,
                cursor,
                doc_rev,
                started: now,
                raw: String::new(),
                kind,
                prefix,
                context_key,
            });
            self.busy_session = true;
            self.last_request_at = now;
            self.dirty_since = None;
            self.stats.requests += 1;
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    /// Tab 接受补全后由应用层调用：更新调度基线，避免立刻在下一位置再次触发。
    pub fn on_accepted(&mut self, now: f64, doc: &Document, editor: &EditorState) {
        self.stats.accepted += 1;
        // 开启「下一个编辑建议」时，接受后立刻在续写落点继续防抖请求下一段建议；
        // 关闭时保持原有行为：抑制当前位置，等用户再次输入。
        self.dirty_since = self.prefs.next_edit_suggestion.then_some(now);
        self.suppressed_sig = None;
        self.last_sig = Some(Self::state_signature(doc, editor));
        self.cancel_all_inflight(now);
        self.ghost_source = None;
    }

    /// Esc 取消补全：取消在途请求，并在当前光标位置抑制再次弹出。
    pub fn on_dismissed(&mut self, now: f64, editor: &mut EditorState) {
        self.stats.dismissed += 1;
        self.dirty_since = None;
        self.suppressed_sig = self.last_sig;
        editor.ghost_completion = None;
        self.ghost_source = None;
        self.cancel_all_inflight(now);
    }
}

fn await_chunk_into(req: &mut PendingRequest, text: &str) {
    req.raw.push_str(text);
    if req.raw.chars().count() > MAX_RAW_CHARS {
        req.raw = req.raw.chars().take(MAX_RAW_CHARS).collect();
    }
}

/// 补全会话使用的工作目录：优先当前文档所在目录，其次用户主目录。
fn completion_cwd(doc: &Document) -> PathBuf {
    doc.path
        .as_ref()
        .and_then(|p| p.parent())
        .filter(|p| p.is_dir())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn stable_hash(text: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

fn completable_kind(block: &Block) -> Option<CompletionBlockKind> {
    match block {
        Block::Paragraph { .. } => Some(CompletionBlockKind::Paragraph),
        Block::Heading { .. } => Some(CompletionBlockKind::Heading),
        Block::List { .. } => Some(CompletionBlockKind::List),
        Block::Quote { .. } => Some(CompletionBlockKind::Quote),
        _ => None,
    }
}

/// 在 ACP 会话配置项中挑出「关闭思考」的选项：优先 thought_level / reasoning 类目，
/// 有布尔开关就关掉，是枚举就选最低档（off / none / minimal / low）。
fn quiet_thought_choice(
    options: &[SessionConfigOptionInfo],
) -> Option<(String, SessionConfigValue)> {
    for opt in options {
        let cat = opt.category.as_deref().unwrap_or("");
        let id_l = opt.id.to_lowercase();
        let is_thought = cat == "thought_level"
            || id_l.contains("thought")
            || id_l.contains("reasoning")
            || id_l.contains("thinking");
        if !is_thought {
            continue;
        }
        match &opt.kind {
            SessionConfigKindInfo::Boolean { current_value } => {
                if *current_value {
                    return Some((opt.id.clone(), SessionConfigValue::Boolean(false)));
                }
            }
            SessionConfigKindInfo::Select {
                current_value,
                options: items,
            } => {
                let Some(best) = items
                    .iter()
                    .min_by_key(|o| quiet_choice_score(&o.value, &o.name))
                else {
                    continue;
                };
                if best.value == *current_value {
                    continue;
                }
                return Some((
                    opt.id.clone(),
                    SessionConfigValue::ValueId(best.value.clone()),
                ));
            }
        }
    }
    None
}

fn quiet_choice_score(value: &str, name: &str) -> u8 {
    let text = format!("{value} {name}").to_lowercase();
    if text.contains("off")
        || text.contains("none")
        || text.contains("disabled")
        || text.contains("关闭")
        || text.contains("不思考")
    {
        0
    } else if text.contains("minimal") || text.contains("minimum") || text.contains("最少") {
        1
    } else if text.contains("low") || text.contains("低") {
        2
    } else if text.contains("medium") || text.contains("中") {
        3
    } else if text.contains("high") || text.contains("高") {
        4
    } else {
        5
    }
}

fn tail_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    text.chars().skip(count - max_chars).collect()
}

/// 构造只要求返回「紧接光标的续写」的提示词，返回 (prompt, 块类型, 当前块可编辑文本)。
pub(crate) fn build_completion_prompt(
    doc: &Document,
    editor: &EditorState,
) -> Option<(String, CompletionBlockKind, String)> {
    let block = doc.blocks.get(editor.active)?;
    let kind = completable_kind(block)?;
    let buffer = editor::block_buffer(block);
    let len = buffer.chars().count();
    let cursor = editor.last_cursor.min(len);
    if cursor == 0 || cursor != len || buffer.trim().is_empty() {
        return None;
    }

    let active_plain = editor::block_buffer(block);
    let mut prev = String::new();
    for b in doc.blocks[..editor.active].iter().rev() {
        let src = b.source();
        if src.trim().is_empty() {
            continue;
        }
        let candidate = if prev.is_empty() {
            src.to_string()
        } else {
            format!("{src}\n\n{prev}")
        };
        let candidate = tail_chars(&candidate, 450);
        if candidate.chars().count() >= 450 {
            prev = candidate;
            break;
        }
        prev = candidate;
    }
    let mut next = String::new();
    for b in doc.blocks.iter().skip(editor.active + 1) {
        let src = b.source();
        if src.trim().is_empty() {
            continue;
        }
        if !next.is_empty() {
            next.push_str("\n\n");
        }
        next.push_str(src);
        if next.chars().count() >= 180 {
            next = next.chars().take(180).collect();
            break;
        }
    }
    let mut headings: Vec<String> = Vec::new();
    for b in &doc.blocks[..editor.active] {
        if let Some((level, title)) = b.heading() {
            let title = title.trim();
            if !title.is_empty() {
                headings.push(format!(
                    "{} {}",
                    "#".repeat((level as usize).clamp(1, 6)),
                    title
                ));
            }
        }
    }
    let heading_path = if headings.is_empty() {
        "（无）".to_string()
    } else {
        tail_chars(&headings.join(" / "), 400)
    };
    let special = kind.rule();
    let prompt = format!(
        "你是 Markdown 编辑器的光标处续写引擎。直接输出紧接光标后的续写文字，不要思考过程、解释、引号或代码围栏。\n\
         要求：不重复已出现的文字；不调用工具；1～2 行、约 80 字以内；无把握就返回空；保持语言和行内格式连贯。\n\
         当前块类型：{}。{}\n\
         标题路径：{heading_path}\n\
         上文：\n<<<\n{prev}\n>>>\n\
         当前文本（光标在末尾）：\n<<<\n{active_plain}\n>>>\n\
         下文：\n<<<\n{next}\n>>>\n\
         只输出续写文本：",
        kind.label(),
        special,
    );
    Some((prompt, kind, buffer))
}

/// 清理模型输出：去解释性前后缀 / 代码围栏 / 重复前缀 / 列表标记，并限制行数与字数。
pub(crate) fn sanitize_completion(raw: &str, prefix: &str, kind: CompletionBlockKind) -> String {
    let raw = raw.replace("\r\n", "\n").replace('\r', "\n");
    let raw = raw.trim_start_matches('\u{feff}');
    let wants_leading_space = raw.starts_with(' ') && !raw.starts_with("  ");
    let mut s = raw.trim().to_string();
    if s.is_empty() {
        return String::new();
    }
    if s.contains("```") {
        if s.starts_with("```") {
            if let Some((_, rest)) = s.split_once('\n') {
                s = rest.trim().to_string();
            } else {
                return String::new();
            }
        }
        if s.ends_with("```") {
            if let Some((head, _)) = s.rsplit_once('\n') {
                s = head.trim_end().to_string();
            } else {
                s = s.trim_end_matches('`').trim().to_string();
            }
        }
        if s.contains("```") {
            return String::new();
        }
    }
    // 去掉「续写：」这类标签前缀与整段包裹引号。
    for label in [
        "续写文本：",
        "续写文本:",
        "续写内容：",
        "续写内容:",
        "续写：",
        "续写:",
        "补全：",
        "补全:",
        "Completion:",
        "completion:",
        "输出：",
        "输出:",
        "结果：",
        "结果:",
    ] {
        if let Some(rest) = s.strip_prefix(label) {
            s = rest.trim_start().to_string();
            break;
        }
    }
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('“') && s.ends_with('”')))
    {
        let inner = &s[s.chars().next().unwrap().len_utf8()..s.len() - 1];
        if !inner.contains('\n') {
            s = inner.trim().to_string();
        }
    }
    // 去掉首行的解释性客套话（「好的，以下是…」）。
    for _ in 0..2 {
        if let Some((first, rest)) = s.split_once('\n') {
            let f = first.trim();
            let looks_preamble = f.starts_with("好的")
                || f.starts_with("以下是")
                || f.starts_with("这是")
                || f.starts_with("Sure")
                || f.starts_with("Here")
                || f.starts_with("I can")
                || f.starts_with("I'm sorry")
                || f.starts_with("抱歉")
                || f.starts_with("无法")
                || (f.ends_with('：') || f.ends_with(':')) && f.chars().count() <= 24;
            if looks_preamble && !rest.trim().is_empty() {
                s = rest.trim().to_string();
                continue;
            }
        }
        break;
    }
    let lower = s.to_lowercase();
    if s.starts_with("抱歉")
        || s.starts_with("无法")
        || s.starts_with("我不能")
        || lower.starts_with("i'm sorry")
        || lower.starts_with("i cannot")
    {
        return String::new();
    }
    // 按块类型清理行首标记：列表 / 引用编辑缓冲本身不含这些标记。
    let mut lines: Vec<String> = s
        .lines()
        .map(|line| match kind {
            CompletionBlockKind::List => strip_md_line_prefix(line),
            CompletionBlockKind::Quote => strip_quote_prefix(line),
            _ => line.to_string(),
        })
        .collect();
    if kind == CompletionBlockKind::Heading {
        lines.truncate(1);
    } else {
        lines.truncate(kind.max_lines());
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    let mut result = lines.join("\n");
    // 去掉模型把光标前文字一起复述出来的重叠部分。
    let prefix_tail = tail_chars(prefix, 48);
    let prefix_chars: Vec<char> = prefix_tail.chars().collect();
    let result_chars: Vec<char> = result.chars().collect();
    let max_overlap = prefix_chars.len().min(result_chars.len());
    for n in (4..=max_overlap).rev() {
        let p_tail: String = prefix_chars[prefix_chars.len() - n..].iter().collect();
        let r_head: String = result_chars[..n].iter().collect();
        if p_tail == r_head {
            let rest: String = result_chars[n..].iter().collect();
            result = rest.trim_start().to_string();
            break;
        }
    }
    result = result.trim_end().to_string();
    if result.chars().count() > kind.max_chars() {
        result = result.chars().take(kind.max_chars()).collect();
        result = result.trim_end().to_string();
    }
    if result.trim().is_empty() {
        return String::new();
    }
    if wants_leading_space
        && !result.starts_with('\n')
        && !result.starts_with(char::is_whitespace)
        && !prefix.ends_with(char::is_whitespace)
    {
        result = format!(" {result}");
    }
    result
}

fn strip_quote_prefix(line: &str) -> String {
    let mut t = line.trim_start();
    while let Some(rest) = t.strip_prefix('>') {
        t = rest.trim_start();
    }
    t.to_string()
}

fn strip_md_line_prefix(line: &str) -> String {
    let mut t = strip_quote_prefix(line);
    for bullet in ["- ", "* ", "+ "] {
        if let Some(rest) = t.strip_prefix(bullet) {
            return rest.trim_start().to_string();
        }
    }
    let chars: Vec<char> = t.chars().collect();
    let mut i = 0;
    while i < chars.len() && chars[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0 && i + 1 < chars.len() && (chars[i] == '.' || chars[i] == ')') && chars[i + 1] == ' ' {
        t = chars[i + 2..].iter().collect::<String>();
        return t.trim_start().to_string();
    }
    t
}

#[cfg(test)]
mod tests;
