# Markd ACP 接入设计（第一期）：Markd 作为 ACP Client

> 文档状态：设计稿 v1（待评审）
> 目标仓库：`markd`（Rust + egui 桌面 Markdown 编辑器）
> 关联文档：[ACP_PHASE2_SERVER.md](./ACP_PHASE2_SERVER.md)
> 协议参考：ACP v1 稳定版 <https://agentclientprotocol.com/protocol/v1/overview>
> Rust SDK：`agent-client-protocol` 3.1.0 <https://crates.io/crates/agent-client-protocol/3.1.0>

---

## 1. 背景与目标

ACP（Agent Client Protocol）是编辑器（Client）与编码 Agent（Agent）之间通过 JSON-RPC 2.0（通常走 stdio 子进程）通信的开放协议。第一期只做一件事：

**让 Markd 作为 ACP Client，启动并连接外部编码 Agent，在 Markd 内提供可用的 Agent 对话面板。**

选择先把 Client 做好，而不是同时做 Client/Server，原因：

1. Client 是编辑器接入 ACP 的主场景，收益直接（在 Markd 里直接用 Claude Code、Gemini CLI、Codex、Goose 等外部 Agent）；
2. Client 侧协议与进程管理能力（连接、会话、权限、文件桥接、终端桥接）是第二期 Server 的公共底座；
3. Server 端需要先确定模型供应商与 Agent 工具循环，独立成第二期更可控。

第一期不涉及 `markd-backend`，也不修改数据库。

---

## 2. 范围

### 2.1 第一期要做

- ACP v1 客户端连接：启动外部 Agent 子进程，通过 stdin/stdout 通信；
- 会话生命周期：`initialize` → （`authenticate`）→ `session/new` → `session/prompt` → `session/update` → `session/cancel`；
- Agent 反向请求处理：`session/request_permission`、`fs/read_text_file`、`fs/write_text_file`；
- 编辑器桥接：文件读写映射到 Markd 当前文档/脏缓冲区，写操作走可撤销的编辑链路；
- 右侧可折叠「Agent」面板；
- 本地配置与对话记录：`~/.markd/acp/config.json`、`~/.markd/acp/sessions/*.jsonl`；
- 设置页「Agent（ACP）」配置分组；
- 可选能力按 Agent 声明渐进支持：`loadSession`、`session/list`、`session/resume`、`session/set_mode`、`session/set_config_option` 等；
- 终端能力 `terminal/*` 放到 M3（复用现有 PTY 能力做无界面终端适配器）。

### 2.2 第一期不做

- Markd 作为 ACP Server（见第二期文档）；
- ACP v2 草案（不启用 SDK 的 `unstable_protocol_v2`）；
- HTTP/SSE/WebSocket 等非 stdio 传输；
- MCP servers 透传（`session/new` 固定传空列表 `mcpServers: []`）；
- 云端会话同步、团队共享；
- 自动执行任意 shell 命令的 Workflow 编排（终端能力只用于响应 Agent 的 `terminal/*` 请求）。

---

## 3. 技术选型

| 项目 | 选型 | 说明 |
| --- | --- | --- |
| 协议版本 | ACP **v1 稳定版** | `initialize` 协商版本；不启用 `unstable_protocol_v2` |
| Rust SDK | `agent-client-protocol = "=3.1"`，`features = ["process", "stdio"]` | 官方 SDK，提供类型、连接、子进程与会话辅助；MSRV 1.88.0（当前工具链 1.99.1 满足） |
| 协议隔离 | 自定义 `AcpTransport` / 适配层包住 SDK | SDK 迭代较快，业务代码不直接散落 SDK 类型，升级只改适配层 |
| 传输 | 仅 stdio 子进程 | 由 SDK 的 `AcpAgent` / `AcpAgentConfig` / `Stdio` 适配 |
| 异步模型 | `markd-acp` 内专用 tokio runtime 线程 | 与 egui 主线程用 `std::sync::mpsc` + `oneshot` 通信，不阻塞 UI |
| 逻辑 crate | 新增 `crates/markd-acp` | 纯 Rust，无 egui 依赖；类似 `markd-auth` 的独立边界 |
| UI crate | 新增 `crates/markd-ui-acp` | Agent 面板、设置分组、权限卡片等 egui 组件 |
| 外壳集成 | `markd-ui` / `markd-core-command` / `markd-platform` | 工具栏按钮、命令面板、快捷键（可选）、侧栏挂载 |
| 配置与记录 | `~/.markd/acp/` 下 JSON / JSONL | 不写项目目录，不依赖数据库 |
| 终端适配 | 复用 `portable-pty` + `vte` | `markd-acp` 内实现无界面 PTY 会话，不依赖 `markd-ui-terminal` 的 egui 部分 |
| 文件写入 | 走现有 `Document` 编辑链路 | 保留撤销/重做，打开中的文件立即刷新 |

Cargo 依赖示意（仅新 crate 增加，不改动现有 egui 依赖）：

```toml
# crates/markd-acp/Cargo.toml（示意）
[dependencies]
agent-client-protocol = { version = "=3.1.0", features = ["process", "stdio"] }
tokio = { version = "1", features = ["rt", "sync", "time", "macros", "process"] }
serde.workspace = true
serde_json.workspace = true
thiserror.workspace = true
tracing.workspace = true
portable-pty = "..."   # M3 终端能力时再启用
vte = "..."
```

---

## 4. 总体架构

### 4.1 分层

```text
┌─────────────────────────────────────────────────────────────┐
│ egui 主线程                                                  │
│  markd-ui（app 外壳、工具栏、命令、标签/侧栏布局）             │
│  markd-ui-acp（Agent 面板、权限卡、设置分组）                  │
└───────────────┬──────────────────────────────▲──────────────┘
                │ AcpCommand (mpsc)            │ AcpEvent (mpsc, 每帧 poll)
                ▼                              │
┌─────────────────────────────────────────────────────────────┐
│ markd-acp（纯 Rust，无 egui）                                │
│  AgentRuntime（tokio current_thread 专用线程）                │
│   ├─ ConnectionManager：连接/重启/退出清理                     │
│   ├─ SessionManager：sessionId → 会话状态机                    │
│   ├─ UpdateReducer：session/update 归并成 UI 友好事件          │
│   ├─ HostBridge 分发：fs / terminal / permission 反向请求       │
│   ├─ ConfigStore / TranscriptStore                            │
│   └─ AcpSdkAdapter：包住 agent-client-protocol 3.x            │
└───────────────┬──────────────────────────────▲──────────────┘
                │ stdio JSON-RPC 2.0（进程管道）   │
                ▼                              │
┌─────────────────────────────────────────────────────────────┐
│ 外部 Agent 子进程（Claude Code / Gemini CLI / Codex / …）      │
└─────────────────────────────────────────────────────────────┘
```

### 4.2 线程与通信模型

延续 Markd 现有后台任务模式（参考 `crates/markd-ui/src/app/account.rs` 的「后台线程 + 每帧 poll Receiver + `ctx.request_repaint`」）：

- **UI 主线程**：持有 `mpsc::Sender<AcpCommand>` 与 `mpsc::Receiver<AcpEvent>`，在 `App::ui` 每帧 `try_recv()` 处理事件；收到事件后 `ctx.request_repaint()` 或按需刷新；
- **`markd-acp` 后台线程**：创建 `tokio::runtime::Builder::new_current_thread().enable_all()`，承载连接、读 stdio、定时器、取消；
- **Agent 反向请求**：Agent 调用 `fs/*`、`terminal/*`、`session/request_permission` 时，后台线程不能直接改 UI 状态。后台向 UI 发 `AcpEvent::HostRequest { id, request }`，UI 在主线程处理（读取文档/弹出权限卡片），通过 `oneshot::Sender` 回传结果；后台 `await` 该 oneshot 后回复 Agent；
- **超时与取消**：Host 请求设超时（例如权限确认不自动超时，但会话取消时统一拒绝所有 pending；fs/terminal 设置 30s 超时并在超时后返回错误），避免 Agent 永久挂起；
- **退出清理**：应用退出时 UI 发 `AcpCommand::Shutdown`，后台 `kill` 全部子进程并等待退出，不遗留孤儿进程。

### 4.3 事件模型

```rust
pub enum AcpCommand {
    Connect { agent_id: String },
    NewSession { agent_id: String, cwd: PathBuf },
    LoadSession { agent_id: String, session_id: String, cwd: PathBuf },
    Prompt { session_id: String, blocks: Vec<PromptBlock> },
    Cancel { session_id: String },
    SetMode { session_id: String, mode_id: String },
    SetConfigOption { session_id: String, option_id: String, value: String },
    ReplyPermission { request_id: u64, option_id: String, scope: PermissionScope },
    ReplyFs { request_id: u64, result: Result<FsResponse, HostError> },
    ReplyTerminal { request_id: u64, result: Result<TerminalResponse, HostError> },
    Disconnect { agent_id: String },
    Shutdown,
}

pub enum AcpEvent {
    ConnectionState { agent_id: String, state: ConnectionState },
    Ready { agent_id: String, info: AgentInfo, capabilities: AgentCapabilities, auth_methods: Vec<AuthMethod> },
    AuthRequired { agent_id: String, methods: Vec<AuthMethod> },
    SessionCreated { agent_id: String, session_id: String, cwd: PathBuf, modes: Option<Modes>, config_options: Vec<SessionConfigOption> },
    Update { session_id: String, update: UiUpdate },
    PermissionRequest { request_id: u64, session_id: String, request: PermissionRequestView },
    HostRequest { request_id: u64, request: HostRequest },
    TurnFinished { session_id: String, stop_reason: StopReason },
    TranscriptLoaded { session_id: String, items: Vec<TranscriptItem> },
    Error { agent_id: Option<String>, session_id: Option<String>, message: String },
    Exited { agent_id: String, code: Option<i32>, restartable: bool },
}
```

`UiUpdate` 是对协议 `session/update` 的归并，至少覆盖：

| 协议 update | UI 表现 |
| --- | --- |
| `agent_message_chunk` / `user_message_chunk` | 流式追加到对应消息气泡（Markdown 只读渲染） |
| `agent_thought_chunk` | 折叠的「思考过程」段落，运行中可展开 |
| `tool_call` | 新增工具调用卡片（标题、类型、状态、输入摘要） |
| `tool_call_update` | 更新卡片状态/输出/差异，支持展开查看 |
| `plan` | 计划/待办清单，带状态标记 |
| `available_commands_update` | 输入框 `/` 补全的可用命令列表 |
| `current_mode_update` / `config_option_update` | 顶栏模式/模型下拉同步 |
| `session_info_update` / `usage_update` 等 | 会话标题/用量角标（有则显示） |

---

## 5. 协议交互设计

### 5.1 初始化与能力协商

Client 发起 `initialize`：

- `protocolVersion`: 使用 v1（由 SDK 类型承载）；
- `clientInfo`: `{ "name": "Markd", "version": env!("CARGO_PKG_VERSION") }`；
- `clientCapabilities`（第一版）：
  - `fs.readTextFile: true`
  - `fs.writeTextFile: true`
  - `terminal: false`（M3 起改为 `true` 并实现 `terminal/*`）
  - 其他可选能力先不声明，按 SDK/协议要求只发送已实现的能力。

根据 `initialize` 返回的 `agentCapabilities`、`authMethods` 驱动 UI：

- 是否需要认证、支持哪些认证方式；
- 是否支持 `loadSession`、`session/list`、`session/resume`、`session/close` 等可选方法；
- 是否提供 `modes` / `configOptions`。

### 5.2 认证

Agent 声明需要认证时，先向用户展示认证说明与方式：

- Agent 处理的认证：调用 `authenticate { methodId }`，等待结果；
- 终端/外部浏览器类认证：展示 Agent 给出的说明或启动对应登录命令，用户完成后继续；
- 认证失败/取消：保持未认证状态，允许重新认证或切换 Agent。

认证凭据本身由 Agent 管理（环境变量、Agent 自己的登录态），Markd 不保存 Agent 的 token。

### 5.3 会话创建

`session/new`：

```json
{
  "cwd": "/absolute/path/to/workspace",
  "mcpServers": []
}
```

- `cwd` 必须是绝对路径；默认取 Markd 当前打开文档所在目录，无文档时取用户选择的目录或工作区根；
- 工作区根目录作为文件访问边界（见第 8 节）；
- 返回 `sessionId`、可选的 `modes`、`configOptions`、`models` 等；
- 一个 Agent 进程可承载多个会话；UI 第一版每个 Agent 面板同时只展示一个活动会话，后台 `SessionManager` 用 `HashMap<SessionId, SessionState>` 按会话隔离状态。

### 5.4 提示词与流式更新

`session/prompt` 的 `prompt` 内容块：

- 文本：用户输入；
- 上下文附加：当前文件或选区的 `resource_link`（绝对路径 + 可选行范围说明，由 UI 生成并追加到 prompt 中）；
- 第一版不发送内嵌图片/音频二进制块；如果用户拖入图片，给出暂不支持提示。

轮次状态机：

```text
Idle ──Prompt──▶ Streaming ──TurnFinished(stopReason)──▶ Idle
                    │
                    ├─ session/update 流式事件 → UI
                    ├─ 权限请求 / fs 请求 → 等待宿主回复
                    └─ Cancel → 发 session/cancel → 等待 stopReason(cancelled)
```

- 一个会话同一时刻只允许一个进行中的 prompt；运行中输入框保留但发送按钮变为「停止」；
- `session/prompt` 的响应返回 `stopReason`（如 `end_turn`、`max_tokens`、`refusal`、`cancelled` 等），据此更新状态与提示；
- 取消时发送 `session/cancel` 通知（无响应），并释放该会话 pending 的权限/fs 请求（按拒绝处理），等待 Agent 结束本轮。

### 5.5 权限请求 `session/request_permission`

Agent 发起权限请求，携带工具调用信息与可选 `options`（每项有 `optionId`、`name`、`kind`）。处理原则：

- UI 弹出权限卡片，展示工具标题、命令/文件修改摘要、可展开的完整参数；
- 按钮文字与样式按 option 的 `kind`（允许一次、本会话始终允许、拒绝等）映射，**不硬编码 optionId**；
- 用户选择后原样回传选中的 `optionId`；
- 「本会话始终允许」只在内存中按 `(session_id, kind/工具名/命令模式)` 记忆，会话结束或断开即失效；第一期不做跨会话永久放行；
- 用户点「停止」时，所有挂起权限请求按拒绝回传，再发 `session/cancel`。

### 5.6 文件系统桥接

Client 声明 `fs.readTextFile` / `fs.writeTextFile` 后，Agent 可能调用：

- `fs/read_text_file { sessionId, path, line?, limit? }`：
  1. 路径必须为绝对路径；规范化后必须在会话允许的根目录内（含符号链接解析，拒绝越界与 `..` 逃逸）；
  2. 若该路径在 Markd 已打开（含未保存修改），**优先返回当前缓冲区内容**，让 Agent 看到用户最新编辑；
  3. 否则读取磁盘文件；
  4. 按 `line`（1-based）与 `limit` 截取返回；
  5. 非 UTF-8/二进制文件返回协议错误，不擅自转码。
- `fs/write_text_file { sessionId, path, content }`：
  1. 同样的路径边界校验；
  2. 若该文件在 Markd 已打开，走现有 `Document` 编辑链路替换内容，保持撤销/重做可用，并刷新视图；
  3. 若未打开，写入磁盘（原子写：临时文件 + rename，保留原文件权限模式）；
  4. 会话不在运行中或会话已取消时拒绝写入。

文件变更不会绕过用户可见性：面板的工具调用卡片会显示写入路径与变更摘要；后续可在设置中增加「写入前确认」，第一版默认由 Agent 的权限请求决定。

### 5.7 终端桥接（M3）

声明 `terminal: true` 后实现：

| 方法 | 行为 |
| --- | --- |
| `terminal/create` | 按给定 `command`、`args`、`env`、`cwd`、`outputByteLimit` 在会话根目录启动 PTY 进程，记录终端 id |
| `terminal/output` | 返回当前输出（去除 ANSI 控制序列或保留纯文本）与退出状态；超出限制截断并保留尾部 |
| `terminal/wait_for_exit` | 等待进程退出并返回退出码/信号 |
| `terminal/kill` | 终止进程但保留终端记录 |
| `terminal/release` | 释放终端资源并清理缓冲 |

实现放在 `markd-acp/src/terminal.rs`，用 `portable-pty` 创建进程、`vte` 解析/剥离转义序列，不依赖 UI 终端；工具调用卡片内可展开查看命令输出。终端是否列在 UI 外壳的终端面板中展示，留到后续增强。

### 5.8 可选协议能力

按 Agent 声明的能力渐进开放，未声明时隐藏入口：

- `session/load`（`loadSession`）：从历史会话恢复，Agent 重放历史并通过 `session/update` 回传；
- `session/list` / `session/resume` / `session/close`：会话列表、无重放恢复、关闭活动会话；
- `session/set_mode` / `session/set_config_option`：顶栏模式与配置（模型、推理强度等）下拉；
- `auth/status` / `logout`：认证状态与退出登录（若 Agent 支持）。

---

## 6. `markd-acp` crate 设计

### 6.1 建议目录

```text
crates/markd-acp/
├── Cargo.toml
└── src/
    ├── lib.rs            # 对外导出 Runtime、Command、Event、Config
    ├── error.rs          # AcpError / HostError
    ├── config.rs         # AgentConfig、~/.markd/acp/config.json 读写
    ├── runtime.rs        # 后台线程、tokio runtime、命令分发
    ├── connection.rs     # Agent 子进程连接、initialize、认证、退出/重启
    ├── session.rs        # 会话状态机、prompt/cancel、可选方法
    ├── update.rs         # session/update 归并与 UiUpdate
    ├── host.rs           # HostBridge 请求类型、oneshot 回传
    ├── fs_bridge.rs      # fs 请求的路径校验/队列（具体读写由宿主执行）
    ├── terminal.rs       # M3：PTY 终端适配器
    ├── transcript.rs     # JSONL 记录读写
    ├── sdk_adapter.rs    # 包住 agent-client-protocol 3.x 的薄层
    └── testing/          # mock agent 与测试辅助（#[cfg(any(test, feature = "test-support"))]）
```

### 6.2 对外接口原则

- UI 只依赖 `markd-acp` 导出的 `AcpRuntime`（或 `AcpHandle`）、`AcpCommand`、`AcpEvent` 和配置 DTO；
- 不向 UI 暴露任何 `agent_client_protocol::*` 类型（通过 DTO 转换），避免 SDK 升级引起 UI 大改；
- `HostBridge` 不直接依赖 egui：`markd-ui` 实现一个宿主适配器，把文档读写/权限弹窗/终端请求接到现有模块；
- `markd-acp` 可独立单测：通过 `mock` 模式在进程内起一个假 Agent（读 stdin 写 stdout 的 JSON-RPC 服务），不依赖外部 Agent 二进制。

### 6.3 配置模型

`~/.markd/acp/config.json`（示例）：

```json
{
  "version": 1,
  "agents": [
    {
      "id": "claude-code",
      "name": "Claude Code",
      "command": "claude-code-acp",
      "args": [],
      "env": {},
      "default_cwd": null,
      "enabled": true
    }
  ],
  "ui": {
    "panel_open": false,
    "panel_width": 420,
    "last_agent_id": "claude-code"
  }
}
```

- `command` 可以是 PATH 中的可执行文件或绝对路径；启动前校验可执行性并给出清晰错误；
- `env` 支持用户填写的环境变量（例如 API Key/代理设置）；日志与错误提示中脱敏；
- 预置 Agent 模板在实现时逐项验证真实 CLI 命令与参数后再写入默认配置，不凭猜测硬编码；
- 配置写入采用临时文件 + rename 原子替换。

### 6.4 对话记录

`~/.markd/acp/sessions/<session_id>.jsonl`，每行一个事件（示例）：

```json
{"ts":"2026-12-29T10:00:00Z","type":"user_message","session_id":"s-1","agent_id":"claude-code","cwd":"/path/to/notes","content":[{"type":"text","text":"帮我总结这篇文档"}]}
{"ts":"2026-12-29T10:00:03Z","type":"agent_message","session_id":"s-1","content":[{"type":"text","text":"……"}]}
{"ts":"2026-12-29T10:00:05Z","type":"tool_call","session_id":"s-1","tool_call_id":"t-1","title":"Read file","status":"completed"}
```

- 记录用于面板回看与重启后恢复展示；
- 是否可继续对话取决于 Agent 的 `loadSession` 能力：支持则走 `session/load`，否则标注「历史仅展示，不可续聊」并只允许新建会话；
- 单文件超过阈值（如 10 MB）轮转或截断旧记录，避免无限增长。

---

## 7. UI 设计（`markd-ui-acp`）

### 7.1 入口与布局

- 工具栏增加「Agent」按钮（图标 + 悬停提示，适配浅/深色主题）；命令面板提供「切换 Agent 面板」命令；快捷键可后补；
- 右侧可折叠面板，默认宽度约 420px，可拖拽（最小 320、最大 640），宽度与开关状态写入 `~/.markd/acp/config.json` 的 `ui`；
- 面板不占用文档标签页，不干扰当前编辑器焦点；打开时仍可继续编辑文档。

面板结构：

```text
┌───────────────────────────────────────────────┐
│ Agent  [Claude Code ▾]  [+ 新会话] [历史]   ✕ │
│ cwd: ~/notes     模式 [默认 ▾]  模型/配置 [▾] │
├───────────────────────────────────────────────┤
│                                               │
│  对话时间线（可滚动）                            │
│   ├─ 用户消息                                  │
│   ├─ Agent 流式 Markdown 正文                  │
│   ├─ ▸ 思考过程（折叠）                          │
│   ├─ 工具调用卡片（状态 / 摘要 / 展开输出）        │
│   ├─ 计划清单                                  │
│   └─ 权限确认卡片（允许一次 / 本会话总是 / 拒绝）   │
│                                               │
├───────────────────────────────────────────────┤
│ [附加当前文件/选区]                             │
│ ┌───────────────────────────────────────────┐ │
│ │ 输入消息（Enter 发送，Shift+Enter 换行）      │ │
│ └───────────────────────────────────────────┘ │
│ 状态：思考中… / 等待授权 / 已取消       [停止]  │
└───────────────────────────────────────────────┘
```

### 7.2 状态与交互

- **空态**：未配置 Agent 时显示引导与「去设置」按钮；已配置未连接时显示 Agent 选择与「连接」；
- **连接中/认证中**：顶栏显示状态，认证方式弹层说明；
- **流式更新**：正文按 chunk 追加，渲染节流（每帧合并多次更新，避免每个 chunk 触发整段重排）；
- **工具卡片**：标题 + 状态图标（运行中/完成/失败）+ 单行摘要，点击展开完整输入/输出；文件写入展示路径与增删行摘要；
- **权限卡片**：固定在时间线底部或顶部可见位置，按钮与主题一致；选择后卡片变成「已允许/已拒绝」并继续流式输出；
- **取消**：停止按钮调用 `Cancel`，进入「正在取消」状态，收到 `cancelled` 后恢复输入；
- **错误**：连接失败、Agent 退出、协议错误显示可读错误条与「重试/重新连接」；日志写 tracing，不弹大段 JSON；
- **附件上下文**：可选择当前文档/当前选区，生成 `resource_link` 内容和路径提示；若当前文档未保存，仍以绝对路径关联并提示 Agent 通过 `fs` 读取最新缓冲区；
- **主题**：配色使用现有主题 token（`markd-core-theme`），无独立阴影风格，与设置页/个人中心保持一致。

### 7.3 设置页「Agent（ACP）」

在现有设置窗口新增分组页：

- Agent 列表：增删、启用/禁用、排序；
- 编辑项：名称、命令、参数（每行一个/空格分隔）、环境变量（键值对）、默认 cwd；
- 「测试启动」：在后台尝试连接并完成 `initialize`，显示 Agent 名称/版本/支持能力；
- 预设模板：后续补充经真实测试的命令模板（Claude Code、Gemini CLI、Codex、Goose、OpenCode 等），允许用户一键添加后修改；
- 终端能力开关（M3）：开启后向 Agent 声明 `terminal`，并说明风险与权限提示行为。

---

## 8. 安全与稳定性

### 8.1 文件访问边界

- 允许根：`session.cwd` 以及用户显式选择的工作区根目录；所有 `fs/*` 路径解析后必须位于根内；
- 防穿越：拒绝含 `..` 逃逸、符号链接指向根外、相对路径（协议要求绝对路径）；
- 仅处理 UTF-8 文本；拒绝设备文件/目录/超限文件（如 > 10 MB 读取上限，超出返回协议错误并说明）；
- 写文件遵循原子写，避免半写状态。

### 8.2 权限与命令安全

- 权限请求必须由用户显式点击，不提供静默自动放行全局开关；「本会话总是允许」只对同一会话、同类操作有效；
- 终端命令卡片展示完整命令行与 cwd，不在 UI 中隐藏参数；
- Agent 子进程继承 Markd 当前用户环境，非 OS 沙箱；文档与 UI 中明确提示用户仅连接可信 Agent；
- 日志与错误不打印环境变量值、API Key、完整文件内容；路径可保留但用户目录可脱敏为 `~`。

### 8.3 进程与资源

- 每个 Agent 进程绑定一个连接状态机：启动 → initialize → ready → exited；
- 退出码非 0、管道断开、协议解析失败均触发 `Exited` 事件，UI 标记会话断开并允许「重新连接/新会话」；
- 应用退出、切换配置、关闭会话时 kill 子进程；Unix 上创建子进程组以便连同其子进程一起结束；
- 输出与记录有大小上限，流式更新做节流；后台线程不执行阻塞 IO 影响 UI 帧率。

---

## 9. 里程碑

| 阶段 | 内容 | 交付物 | 预估 |
| --- | --- | --- | --- |
| **M0 验证** | 新建 `crates/markd-acp`；接 SDK；实现最小连接 `initialize → session/new → session/prompt → session/update → cancel`；内置 mock ACP agent 走 stdio 跑自动化测试 | 可 `cargo test -p markd-acp` 通过的协议冒烟；不改 UI | 1–2 天 |
| **M1 客户端内核** | 会话状态机、连接管理/重启、权限回调、`fs` 桥接、取消与超时、多会话隔离、配置与 JSONL 记录 | `markd-acp` 完整 API；mock agent 覆盖权限/取消/崩溃/路径拒绝测试 | 3–5 天 |
| **M2 UI 面板** | `markd-ui-acp` 面板、工具栏入口、Agent 配置/设置页、流式正文、工具卡片、权限卡片、停止/新建/历史会话、对话记录展示 | 可在 Markd 内连接真实 Agent 完成一轮对话与权限确认 | 3–5 天 |
| **M3 编辑器集成** | 读写当前文档脏缓冲区并走撤销链路、当前文件/选区上下文、`loadSession` 等可选能力、`terminal/*` 适配器与权限提示 | 端到端接入验收；真实外部 Agent 实测 | 2–4 天 |

M0–M2 完成即可先给你试用；M3 视效果决定是否立即做终端能力。

---

## 10. 测试与验收

### 10.1 自动化测试（`markd-acp`）

- 用进程内 mock agent（同为 stdio JSON-RPC）覆盖：
  - `initialize` 能力协商与版本不匹配处理；
  - `session/new` / `session/prompt` 流式 `session/update` 的顺序与归并；
  - `session/request_permission` 四种选项与取消时拒绝回传；
  - `session/cancel` 后收到 `cancelled` 并回到 Idle；
  - `fs/read_text_file` 返回脏缓冲区、行范围截取、越界路径拒绝、二进制文件拒绝；
  - `fs/write_text_file` 写入打开中的文档保持撤销栈、未打开文件原子写；
  - Agent 进程异常退出、管道断开、应用退出清理；
  - 对话记录写入与重启后读取；
  - `terminal/*`（M3）创建、输出截断、等待退出、kill/release。

### 10.2 UI 测试（`markd-ui-acp` / `markd-ui`）

- 面板展开/折叠与宽度持久化；
- 连接状态、错误态、认证提示渲染；
- 流式更新节流不阻塞帧；
- 权限卡片选择回传正确 optionId；
- 工具卡片折叠/展开；
- 主题切换下颜色与布局正常。

### 10.3 验收标准

1. 在 Markd 中配置并连接至少一个真实外部 ACP Agent；
2. 完成一轮「提问 → 流式回复 → 工具调用 → 权限确认 → 读取/修改当前文档 → 停止/继续」；
3. 修改打开中的文档可撤销，Agent 读取到未保存内容；
4. 重启 Markd 后对话记录可查看；支持 `loadSession` 的 Agent 可继续原会话；
5. Agent 崩溃/退出可恢复，应用退出无残留子进程；
6. 流式输出期间 UI 保持流畅，不卡顿。

---

## 11. 风险与待确认

### 11.1 风险

- **SDK 演进**：`agent-client-protocol` 3.x 同时存在稳定 v1 与草案 v2，API 可能继续变化；用适配层隔离并锁定版本；
- **Agent 差异**：不同 Agent 对认证、`loadSession`、配置项、权限选项的实现不一致；UI 必须能力驱动，不做统一假设；
- **安全信任模型**：Agent 以本机用户权限运行，文件/终端能力有实际破坏力；权限卡片必须清晰展示操作内容，并限制路径边界；
- **脏缓冲区一致性**：Agent 写打开中的文档与用户同时编辑可能冲突；第一版串行处理宿主请求并在写入前以当前文档内容为准，后续可加冲突提示；
- **性能**：高频 `session/update` 与长对话 transcript 渲染需要节流/虚拟滚动，不能每 chunk 触发整段重排。

### 11.2 待确认（实施前）

1. 先对接哪些真实 Agent 做 M0/M2 实测（Claude Code、Gemini CLI、Codex ACP、Goose、OpenCode 等）？
2. 终端能力 `terminal/*` 是否按计划放 M3，还是提到 M2 前？
3. Agent 配置预设模板希望包含哪些？由我按实测命令填写。
4. 对话记录是否需要按工作区自动清理策略（例如保留最近 50 个会话）？

---

## 12. 参考

- ACP v1 总览：<https://agentclientprotocol.com/protocol/v1/overview>
- ACP 初始化：<https://agentclientprotocol.com/protocol/v1/initialization>
- ACP 会话建立：<https://agentclientprotocol.com/protocol/v1/session-setup>
- ACP 提示轮次：<https://agentclientprotocol.com/protocol/v1/prompt-turn>
- ACP 文件系统：<https://agentclientprotocol.com/protocol/v1/file-system>
- ACP 终端：<https://agentclientprotocol.com/protocol/v1/terminals>
- ACP 权限与工具调用：<https://agentclientprotocol.com/protocol/v1/tool-calls>
- Rust SDK：<https://crates.io/crates/agent-client-protocol/3.1.0>
- Rust SDK 文档：<https://docs.rs/agent-client-protocol/3.1.0>