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
use markd_acp::{
    AcpConfig, AcpEvent, AcpRuntime, AcpUpdate, AgentConfig, ConnectionState, HostReply,
    HostRequest, default_config_path,
};
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::time::Duration;

/// 两次请求之间的最小间隔（秒），避免连续输入时频繁打扰智能体。
const MIN_REQUEST_INTERVAL: f64 = 0.8;
/// 单次补全请求的最长等待（秒），超过后取消并丢弃过期回复。
const REQUEST_TIMEOUT: f64 = 12.0;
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

    /// 设置页保存 ACP 配置后调用：重新读取开关 / 默认智能体，并在下一帧重连。
    pub fn sync_preferences_from_disk(&mut self) {
        self.prefs = AcpConfig::load(&self.config_path);
        self.restart_requested = true;
        self.last_error = None;
        self.auth_required = false;
        self.connect_deadline = None;
        self.last_sig = None;
        self.dirty_since = None;
        self.suppressed_sig = None;
    }

    pub fn stats(&self) -> &CompletionStats {
        &self.stats
    }

    /// 设置页顶部的后台补全状态说明。
    pub fn status_text(&self) -> String {
        if !self.prefs.auto_connect || !self.prefs.auto_complete {
            return "后台自动补全已关闭".to_string();
        }
        if let Some(err) = self.last_error.as_deref() {
            return format!("后台补全未就绪：{err}");
        }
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
                let base = format!("后台补全已就绪（{name}）");
                if self.stats.requests > 0 {
                    format!(
                        "{base} · 已请求 {} 次 · 平均 {}ms · 缓存命中 {} 次",
                        self.stats.requests,
                        self.stats.average_latency_ms(),
                        self.stats.cache_hits
                    )
                } else {
                    base
                }
            }
            ConnectionState::Ready => "正在创建后台补全会话…".to_string(),
            ConnectionState::Connecting | ConnectionState::Initializing => {
                "正在后台启动默认智能体…".to_string()
            }
            ConnectionState::Disconnected => "后台补全未连接（稍后自动重试）".to_string(),
        }
    }

    fn desired_agent(&self) -> Option<AgentConfig> {
        let id = self.prefs.default_agent_id()?;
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
                        editor.ghost_completion = None;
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
                    editor.ghost_completion = None;
                }
                AcpEvent::SessionCreated { session_id, .. } => {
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
                        editor.ghost_completion = None;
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
                        editor.ghost_completion = Some(GhostCompletion {
                            block: req.block,
                            cursor: req.cursor,
                            doc_rev: req.doc_rev,
                            text: clean.clone(),
                        });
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
                    editor.ghost_completion = None;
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
        let Some(req) = self.request.as_mut() else {
            return;
        };
        await_chunk_into(req, text);
        let (prefix, kind) = req.context();
        let clean = sanitize_completion(&req.raw, prefix, kind);
        if clean.is_empty() {
            return;
        }
        if req.doc_rev != doc.rev
            || req.block != editor.active
            || req.cursor != editor.last_cursor
            || editor.sel.is_some()
            || editor.cross_sel.is_some()
        {
            return;
        }
        editor.ghost_completion = Some(GhostCompletion {
            block: req.block,
            cursor: req.cursor,
            doc_rev: req.doc_rev,
            text: clean,
        });
    }

    fn abort_for_tool_call(&mut self, now: f64, editor: &mut EditorState) {
        editor.ghost_completion = None;
        if self.request.is_some() {
            self.abort_request(now, "智能体尝试调用工具，已取消本次补全");
        }
    }

    fn abort_request(&mut self, now: f64, message: &str) {
        // 先发取消再记录失败：note_failure 会清空 request，必须在清空前拿到会话。
        self.cancel_inflight(now);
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

    fn cancel_inflight(&mut self, now: f64) {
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
                if let egui::Event::Ime(ime) = event {
                    match ime {
                        egui::ImeEvent::Preedit { text, .. } => {
                            self.ime_composing = !text.is_empty();
                        }
                        egui::ImeEvent::Commit(_) => self.ime_composing = false,
                        _ => {}
                    }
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
                self.cancel_inflight(now);
                editor.ghost_completion = None;
            }
        }

        // 输入法组合期间不触发、不显示补全。
        if self.ime_composing {
            self.dirty_since = None;
            if editor.ghost_completion.is_some() {
                editor.ghost_completion = None;
            }
            self.cancel_inflight(now);
        }

        self.poll_events(now, doc, editor);
        if matches!(
            self.conn,
            ConnectionState::Connecting | ConnectionState::Initializing
        ) && self.connect_deadline.is_some_and(|d| now >= d)
        {
            self.reset_connection(Some("后台连接智能体超时，稍后自动重试".to_string()));
            self.next_retry_at = now + 2.0;
        }
        self.ensure_connection(now, doc, ctx);

        // 请求超时：取消并丢弃过期回复，进入退避。
        if let Some(req) = self.request.as_ref()
            && now - req.started > REQUEST_TIMEOUT
        {
            self.cancel_inflight(now);
            self.record_backoff(now, "补全响应超时，已丢弃");
            editor.ghost_completion = None;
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
        if self.request.is_some() || self.busy_session {
            ctx.request_repaint_after(Duration::from_millis(30));
        } else if let Some(dirty) = self.dirty_since {
            let delay = (self.prefs.completion_delay_ms.clamp(250, 1200) as f64) / 1000.0;
            let left = (dirty + delay - now).max(0.015);
            if left > 0.02 {
                ctx.request_repaint_after(Duration::from_secs_f64(left));
            }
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
        if self.request.is_some() || self.busy_session {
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
        let delay = (self.prefs.completion_delay_ms.clamp(250, 1200) as f64) / 1000.0;
        if now - dirty_at < delay {
            ctx.request_repaint_after(Duration::from_secs_f64((dirty_at + delay - now).max(0.015)));
            return;
        }
        if self.conn != ConnectionState::Ready || self.session_id.is_none() {
            ctx.request_repaint_after(Duration::from_millis(120));
            return;
        }
        let Some((prompt, kind, prefix)) = build_completion_prompt(doc, editor) else {
            self.dirty_since = None;
            return;
        };
        let allowed_at = (self.last_request_at + MIN_REQUEST_INTERVAL).max(self.backoff_until);
        if now < allowed_at {
            ctx.request_repaint_after(Duration::from_secs_f64((allowed_at - now).max(0.015)));
            return;
        }
        let context_key = stable_hash(&prompt);
        if let Some(cached) = self.cache.get(&context_key).cloned() {
            let block = editor.active;
            let cursor = editor.last_cursor;
            let doc_rev = doc.rev;
            self.stats.cache_hits += 1;
            editor.ghost_completion = Some(GhostCompletion {
                block,
                cursor,
                doc_rev,
                text: cached,
            });
            self.stats.completions_shown += 1;
            self.dirty_since = None;
            self.last_request_at = now;
            return;
        }
        let block = editor.active;
        let cursor = editor.last_cursor;
        let doc_rev = doc.rev;
        let Some(session) = self.session_id.clone() else {
            return;
        };
        let sent = self
            .runtime
            .as_ref()
            .is_some_and(|rt| rt.handle().prompt(session, prompt, Vec::new()));
        if !sent {
            self.note_failure(now, "后台补全运行时已停止");
            self.dirty_since = None;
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

    /// Tab 接受补全后由应用层调用：更新调度基线，避免立刻在下一位置再次触发。
    pub fn on_accepted(&mut self, doc: &Document, editor: &EditorState) {
        self.stats.accepted += 1;
        self.dirty_since = None;
        self.suppressed_sig = None;
        self.last_sig = Some(Self::state_signature(doc, editor));
    }

    /// Esc 取消补全：取消在途请求，并在当前光标位置抑制再次弹出。
    pub fn on_dismissed(&mut self, now: f64, editor: &mut EditorState) {
        self.stats.dismissed += 1;
        self.dirty_since = None;
        self.suppressed_sig = self.last_sig;
        editor.ghost_completion = None;
        self.cancel_inflight(now);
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
        let candidate = tail_chars(&candidate, 2200);
        if candidate.chars().count() >= 2200 {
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
        if next.chars().count() >= 700 {
            next = next.chars().take(700).collect();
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
        "你正在为 Markdown 编辑器提供「光标处续写」自动补全。\n\
         请根据上下文，只输出紧接在光标之后应当出现的续写内容本身。\n\n\
         硬性要求：\n\
         1. 只返回续写文字，不要解释、不要思考过程、不要前后缀说明、不要用代码围栏包裹，不要加引号。\n\
         2. 不要重复光标前已经出现的文字；不要调用任何工具，不要读取或修改文件，不要请求权限。\n\
         3. 篇幅控制在 1～3 行、约 120 字以内；没有把握时返回空字符串。\n\
         4. 保持语言一致（中文续中文、英文续英文）和 Markdown 行内格式连贯。\n\
         5. 当前块类型：{}。{}\n\n\
         标题路径：{heading_path}\n\
         上文：\n<<<\n{prev}\n>>>\n\
         当前块可编辑文本（光标位于末尾）：\n<<<\n{active_plain}\n>>>\n\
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
