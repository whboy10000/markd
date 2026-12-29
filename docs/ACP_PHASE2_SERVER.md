# Markd ACP 接入设计（第二期）：Markd 作为 ACP Server

> 文档状态：设计稿 v1（待评审）
> 目标仓库：`markd`（Rust + egui 桌面 Markdown 编辑器）
> 关联文档：[ACP_PHASE1_CLIENT.md](./ACP_PHASE1_CLIENT.md)
> 协议参考：ACP v1 稳定版 <https://agentclientprotocol.com/protocol/v1/overview>
> Rust SDK：`agent-client-protocol` 3.1.0 <https://crates.io/crates/agent-client-protocol/3.1.0>

---

## 1. 背景与定位

第二期让 Markd 作为 **ACP Server（Agent 侧）**，被其他支持 ACP 的编辑器（如 Zed、JetBrains、Neovim 等）通过 stdio 启动并调用。

先明确一个核心约束：**Markd 本身不是大模型**。作为一个 ACP Agent，它必须能理解 prompt、调用模型、流式返回内容，并向编辑器请求权限或文件操作。因此第二期不是单纯「暴露几个接口」，而是要在 Markd 里做一个**面向 Markdown 文档的轻量 Agent 循环**：

- 无界面 CLI 子命令 `markd acp serve`，只走 stdin/stdout JSON-RPC；
- 内置 Markdown 助手工具集（读写文档、检索工作区、读取大纲等），而不是通用编码 Agent；
- 模型通过可配置的 OpenAI 兼容 / Anthropic 接口调用（具体路线待确认，见第 10 节）；
- 优先使用宿主编辑器提供的 ACP Client 能力（`fs/*`、`terminal/*`、`session/request_permission`），没有时退回本地文件系统。

第二期建立在第一期 `markd-acp` 的协议层、配置层和测试设施之上，不重复造基础设施。

---

## 2. 范围

### 2.1 第二期要做

- `markd acp serve` 无界面子命令（不创建 egui 窗口、不初始化字体/GPU）；
- ACP Agent 侧基线方法：
  - `initialize`（返回协议版本、Agent 能力、认证方式、Agent 信息）；
  - `authenticate`（第一版无内置认证需求时返回无需认证/按配置处理）；
  - `session/new`（接收 `cwd`、`mcpServers`，创建会话）；
  - `session/prompt`（接收内容块，执行模型轮次并流式返回）；
  - `session/cancel` 通知（中止正在进行的模型/工具调用）；
- 通知与反向请求：
  - `session/update`：流式正文、思考、工具调用/更新、计划等；
  - `session/request_permission`：写文件/执行命令前向编辑器请求授权；
  - 使用 Client 声明的 `fs/read_text_file`、`fs/write_text_file`（优先读写编辑器未保存缓冲区）；
  - 可选使用 Client 声明的 `terminal/*` 执行需要命令行的工具（默认不开启 shell 工具，后议）；
- 模型提供方适配层与流式输出；
- 会话状态管理与取消；
- 日志只写 stderr/文件，stdout 严格只输出 JSON-RPC；
- 可选会话持久化与 `session/load`（是否实现见第 7 节）；
- 用官方 ACP 兼容性测试工具 + 真实 ACP Client 验证。

### 2.2 第二期不做（后续再议）

- GUI 模式下的 ACP 连接（ACP stdio 不能与桌面窗口共用生命周期，第二期只做 headless 子命令）；
- 通用编码 Agent 能力（任意 shell 编排、Git 操作、代码仓库重构）；
- 多模型并行编排、子 Agent；
- 云端托管/设备同步（不经 `markd-backend` 也可以独立运行；若要走后端转发另议）；
- ACP v2 草案；
- MCP client 完整支持（`session/new` 的 `mcpServers` 先接受并记录，v1 不连接；后续可加 stdio MCP）。

---

## 3. 技术选型

| 项目 | 选型 | 说明 |
| --- | --- | --- |
| 协议层 | 复用第一期 `crates/markd-acp` 的 SDK 适配层 | `agent-client-protocol = "=3.1.0"`，v1 稳定版；Agent 侧入口用 SDK 的 `Agent.builder()` 流程 |
| 传输 | 仅 stdio | stdout 只允许 ACP JSON-RPC 帧；日志/诊断全部走 stderr |
| 运行入口 | `crates/markd-app` 识别 `acp serve` 后直接进入 headless 路径 | 在 `eframe::run_native` 之前分流，不创建窗口、不初始化 GPU/字体 |
| 逻辑结构 | `markd-acp` 内新增 Agent 模块，或独立 `crates/markd-acp-agent` | 建议先在 `markd-acp` 分模块（`agent/`），模型/Tool 较多时再拆 crate |
| 异步运行时 | 复用 `markd-acp` 的专用 tokio runtime | headless 进程内直接由该 runtime 驱动，无 UI 通道 |
| 模型适配 | 自定义 `ModelProvider` trait + provider 实现 | 首选 OpenAI 兼容 Chat Completions（`base_url` 可配，兼容多数中转/本地模型）；Anthropic Messages 作为第二实现 |
| HTTP 客户端 | `reqwest`（rustls）或 `ureq` | 倾向 `reqwest` 支持流式 SSE 与超时取消；只在 `markd-acp` 内引入，不污染 UI 层 |
| 配置 | `~/.markd/acp-server/config.json` + 环境变量覆盖 | 权限 0600；API Key 不写入日志；支持 `MARKD_ACP_*` 环境变量 |
| 工具执行 | Client 能力优先，本地文件回退 | 先 `fs/read_text_file` / `fs/write_text_file`，Client 未声明时直接本地读写；写操作前请求权限 |
| 测试 | Mock 模型 + 内置测试 harness + ACP 兼容性测试套件 | mock 模型走脚本化响应，不依赖真实 API Key 就能跑 CI |

Cargo 依赖示意（在 `markd-acp` 内按 feature 或模块启用）：

```toml
# crates/markd-acp/Cargo.toml（第二期追加，示意）
[dependencies]
reqwest = { version = "0.12", default-features = false, features = ["json", "stream", "rustls-tls"] }
futures-util = "0.3"
tokio = { version = "1", features = ["rt", "sync", "time", "macros", "process", "signal", "fs", "io-util"] }
tokio-util = { version = "0.7", features = ["sync"] }   # CancellationToken
```

> 注：具体版本与 feature 以实施时 `cargo add` 校验为准；`rustls` 避免额外 OpenSSL 依赖，与 Markd 现有「不引 OpenSSL」的偏好一致（`git2` 也走 vendored）。

---

## 4. 总体架构

### 4.1 启动路径

```text
markd acp serve
   │
   ├─ 参数解析（在 markd-app/src/main.rs 最前面，eframe 初始化之前）
   ├─ 初始化 stderr 日志（tracing）
   ├─ 构造 AcpAgentServer（markd-acp::agent）
   │    ├─ 绑定 stdin/stdout（ACP v1 JSON-RPC 2.0）
   │    ├─ 等待 initialize
   │    ├─ 注册 session 管理器
   │    └─ 进入事件循环
   └─ 进程退出时取消所有进行中的轮次、关闭 HTTP 流
```

关键约束：

- **stdout 只能出现 ACP JSON-RPC 消息**。任何 `println!`、库的默认输出、panic hook 默认 stdout 输出都要禁止；panic 输出重定向到 stderr，日志写 stderr；
- `markd acp serve` 是纯 `main` 分支，不创建窗口、不加载字体、不初始化 wgpu；
- 收到 `SIGINT/SIGTERM` 或 stdin EOF 时优雅退出。

### 4.2 模块划分

```text
crates/markd-acp/src/agent/
├── mod.rs              # AgentServer、启动入口
├── protocol.rs         # Agent 侧 initialize/session/prompt 方法适配 SDK
├── session.rs          # SessionStore：session_id → AgentSession
├── loop_turn.rs        # 一轮 prompt 的模型↔工具循环
├── provider/
│   ├── mod.rs          # ModelProvider trait、流式事件
│   ├── openai.rs       # OpenAI 兼容 Chat Completions（SSE 流式 + tool calls）
│   └── anthropic.rs    # Anthropic Messages（可选第二实现）
├── tools/
│   ├── mod.rs          # ToolRegistry、JSON Schema、执行器
│   ├── workspace.rs    # list/read/write/search/outline 等 Markdown 工具
│   └── client_bridge.rs# 优先走 ACP Client fs/terminal，回退本地
├── permission.rs       # 向 Client 发 session/request_permission 并等待选择
├── cancel.rs           # CancellationToken 管理、session/cancel 处理
├── config.rs           # 模型/服务配置
└── prompts.rs          # 系统提示词与工具说明
```

### 4.3 分层关系

```text
ACP Client（Zed 等编辑器）
        │ stdio JSON-RPC
        ▼
markd-acp::agent
  ├─ SessionStore（会话、上下文、取消令牌）
  ├─ AgentLoop（调模型 → 工具调用 → 继续/结束）
  │     ├─ ModelProvider（HTTP 流式）
  │     └─ ToolExecutor（Markdown 文档工具）
  │            ├─ 优先 ACP Client fs/terminal 请求
  │            └─ 回退本地文件系统
  └─ 权限代理（写操作/命令前请求 Client 授权）
        │
        ▼
~/.markd/acp-server/config.json / 环境变量 / 本地工作区文件
```

---

## 5. 协议交互设计（Agent 侧）

### 5.1 `initialize`

Client 发起 `initialize`，Agent 返回：

- `protocolVersion`：协商后的 v1 版本；
- `agentCapabilities`：按实际能力声明（例如是否支持 `loadSession`、prompt 内容类型、MCP 等，第一版只声明已实现项）；
- `authMethods`：第一版无认证需求时为空数组；若未来接入需登录的账号体系再补充；
- `agentInfo`：`{ "name": "Markd", "version": "<cargo version>" }`。

同时记录 Client 的 `clientCapabilities`（如 `fs.readTextFile`、`fs.writeTextFile`、`terminal`），放入连接上下文，供工具执行器决定走宿主桥接还是本地回退。

### 5.2 `authenticate`

第一版不需要认证时，`authMethods` 为空，不主动调用；若未来接入认证，则按 `methodId` 处理并返回成功或错误。

### 5.3 `session/new`

入参：`{ cwd, mcpServers }`。

- 校验 `cwd` 为绝对路径且存在、是目录；
- 创建 `session_id`，保存工作区根（`cwd` 作为可操作边界）、Client 能力、模型配置快照；
- `mcpServers`：第一版接受但记录日志，不建立 MCP 连接；若 Client 传入非空列表，可在响应 `_meta` 或日志提示暂不支持，不阻断会话；
- 返回 `sessionId`（可选返回模式/配置项，第一版尽量简单）。

### 5.4 `session/prompt`

入参：`{ sessionId, prompt: [ContentBlock] }`。

- 支持处理的内容块：文本（`text`）、资源链接（`resource_link`，作为文件路径提示扩展为「请参考该文件」）；图片/音频等块第一版忽略并在回复中说明能力限制；
- 若该会话已有进行中的轮次，拒绝新的 prompt（返回 JSON-RPC 错误，如 `invalid_request` 或协议定义的忙错误）；
- 执行轮次：

```text
收到 prompt
  ├─ 创建/复用 CancellationToken
  ├─ 把用户消息加入会话历史
  ├─ 调用 ModelProvider 流式生成
  │     ├─ 文本增量 → session/update(agent_message_chunk)
  │     ├─ 思考增量 → session/update(agent_thought_chunk)（模型支持时）
  │     └─ 工具调用请求 → 进入工具执行
  ├─ 工具执行
  │     ├─ 需要权限 → session/request_permission 等待 Client 选择
  │     ├─ 读操作 → Client fs/read_text_file 或本地读取
  │     ├─ 写操作 → Client fs/write_text_file 或本地原子写
  │     └─ 工具结果 → 作为 tool 消息回填，继续模型轮次
  ├─ 无工具调用且模型结束 → 返回 session/prompt { stopReason: "end_turn" }
  ├─ 收到取消 → 中止 HTTP/工具，回 { stopReason: "cancelled" }
  └─ 达到步数/输出限制 → 回对应 stopReason（如 max_turn_requests / max_tokens）
```

- `session/update` 里的工具调用通知按协议填写 `toolCallId`、`title`、`kind`、`status`、`content` 等字段，让 Client 渲染工具卡片；
- 文本以 Markdown 片段流式发送，Client 侧自行渲染；不要等整段生成完再一次性发送；
- 出错时优先用 JSON-RPC error 返回，或在流中发送 `session/update` 的 agent 文本说明后以合理 stopReason 结束；日志记录详细错误，返回给 Client 的错误信息不包含密钥。

### 5.5 `session/cancel`

Client 发来 `session/cancel` 通知（无响应）：

- 取消对应 `CancellationToken`；
- 中断正在进行的模型 HTTP 流与工具任务；
- 当前 `session/prompt` 请求返回 `stopReason: "cancelled"`；
- 清理挂起的 `session/request_permission`（按取消处理，不再等待用户）。

### 5.6 Agent 反向请求

- **`session/request_permission`**：在写文件或执行敏感操作前发送，携带 `sessionId`、`toolCall`、`options`（允许一次/始终允许/拒绝等）。等待 Client 返回选中的 `optionId`；被拒绝或取消则不执行工具，并把「用户拒绝」作为工具结果回填给模型；
- **`fs/read_text_file` / `fs/write_text_file`**：Client 声明能力时优先使用，使 Agent 能看到编辑器未保存内容并写入编辑器缓冲区；路径必须是绝对路径且位于会话 `cwd` 内；Client 返回错误（如越界、不支持）时按错误处理而不是偷偷改写本地文件（避免绕过权限/一致性）；若 Client 未声明能力，才回退到本地文件系统读写；
- **`terminal/*`**：第一版不将其作为主工具；若后续增加 shell 类工具，必须通过 Client 的终端能力执行并走权限确认，不在未授权情况下直接 `std::process::Command` 执行命令。

### 5.7 可选：`session/load` 与持久化

- 第一版可以不声明 `loadSession`，会话仅存内存；
- 若实现持久化：`~/.markd/acp-server/sessions/<session_id>.jsonl` 保存消息与工具摘要，`session/load` 时重放历史并通过 `session/update` 回传给 Client（或按规范重放）；
- 模型上下文窗口有限，长会话需做上下文裁剪（保留系统提示 + 最近 N 轮 + 摘要），避免无限增长。

---

## 6. 工具集设计（Markdown 助手）

第一版定位是「面向 Markdown 文档的助手」，工具保持少而清晰，便于模型稳定调用和权限控制：

| 工具 | 输入 | 行为 | 权限 |
| --- | --- | --- | --- |
| `read_file` | `path`（相对 cwd）、`start_line?`、`end_line?` | 优先 Client `fs/read_text_file`（读到未保存内容），否则本地读取；UTF-8 | 读操作默认允许（路径必须在 cwd 内） |
| `write_file` | `path`、`content` | 优先 Client `fs/write_text_file`（可撤销），否则本地原子写；写前请求权限 | **需要权限** |
| `edit_file` | `path`、`old_text`、`new_text`（或按行替换） | 读取当前内容 → 精确替换（唯一匹配否则失败）→ 走 `write_file` 链路 | **需要权限** |
| `list_files` | `path?`、`glob?`、`max_depth?` | 列出工作区内文件（忽略 `.git`、`target` 等大目录，设上限） | 允许（不越界） |
| `search_text` | `query`、`path?`、`glob?` | 工作区内文本搜索，返回路径+行号+摘要，限制结果数 | 允许（不越界） |
| `get_outline` | `path` | 解析 Markdown 标题层级，返回大纲（可复用 `markd-core-ast`） | 允许 |

设计原则：

- 所有路径参数相对于 `session.cwd` 解析，解析后（含符号链接与 `..`）必须仍在 `cwd` 内，否则返回工具错误；
- 写/改工具必须经过权限请求；权限选项由 Client 返回，第一版每次写操作都请求（除非 Client 选择「始终允许」）；
- 工具结果以文本返回给模型，包含足够上下文但不倾倒整个大文件；单文件读写大小设上限（如 1 MB），超出报错；
- 文件写入采用原子写（临时文件 + rename），避免中途失败损坏文档；
- 系统提示词明确：以当前工作区和 Markdown 文档为中心，修改前先读，尽量小范围编辑，不编造不存在的路径。

---

## 7. 模型与配置

### 7.1 Provider 抽象

```rust
#[async_trait]
pub trait ModelProvider: Send + Sync {
    async fn stream_chat(
        &self,
        request: ModelRequest,
        cancel: CancellationToken,
        on_delta: &mut (dyn FnMut(ModelDelta) + Send),
    ) -> Result<ModelTurn, ModelError>;
}
```

- `ModelRequest`：系统提示词、消息历史（user/assistant/tool）、工具 JSON Schema 列表、模型名、温度等；
- `ModelDelta`：文本增量、思考增量（若支持）、工具调用增量（聚合完成后在 `ModelTurn` 中给出完整调用）；
- 第一实现：**OpenAI 兼容 Chat Completions**（`base_url` 可指向 OpenAI 或兼容服务/本地模型），支持 SSE 流式与 `tools` 字段；第二实现：Anthropic Messages（按需）；
- 请求超时、连接失败、4xx/5xx、流中断均转成可读错误并结束本轮（不 panic、不退出进程）；
- 不做自动重试无限循环；网络类错误可重试一次并记录日志。

### 7.2 配置

`~/.markd/acp-server/config.json`（示例）：

```json
{
  "version": 1,
  "provider": "openai-compatible",
  "model": "gpt-4.1-mini",
  "base_url": "https://api.openai.com/v1",
  "api_key_env": "OPENAI_API_KEY",
  "max_turns": 12,
  "max_output_tokens": 8192,
  "request_timeout_secs": 120,
  "log_level": "info"
}
```

- API Key **只从环境变量读取**（`api_key_env` 指向变量名），不把密钥明文写入配置文件示例；如果用户坚持写配置文件，则文件权限必须为 0600 并在文档中警告；
- 环境变量可覆盖：`MARKD_ACP_PROVIDER`、`MARKD_ACP_MODEL`、`MARKD_ACP_BASE_URL`、`MARKD_ACP_API_KEY` 等（具体命名以实现为准）；
- 配置文件损坏时回退默认值并在 stderr 提示，不直接崩溃退出（除非缺少模型配置导致无法服务，此时在首个 prompt 返回明确错误）。

### 7.3 上下文与轮次限制

- 系统提示词 + 最近消息 + 工具调用/结果组成上下文；超过 token 预算时裁剪最早消息并插入摘要说明；
- `max_turns` 限制单次 prompt 内模型↔工具循环次数，超出返回 `max_turn_requests`；
- 工具输出超长截断并提示模型；
- 并发：同一会话串行，多个会话可并行但共享进程 HTTP 连接池，需要限流避免资源耗尽。

---

## 8. 安全与稳定性

- **信任模型**：ACP Client 负责向用户展示权限请求与 Agent 消息；Markd 作为 Agent 仍应最小化权限使用，不默认提供 shell；
- **工作区边界**：所有文件工具只能操作 `session.cwd` 内路径，拒绝越界、符号链接逃逸、目录/设备文件；
- **密钥保护**：不支持把 API Key 打印到日志/错误/JSON-RPC 响应；错误信息只给通用原因与状态码；
- **stdout 纯净**：所有日志、panic hook、依赖库输出必须导向 stderr，启动时做一次断言/测试保证 stdout 首字节是 JSON-RPC；
- **资源保护**：限制并发会话数、单次输出、工具结果大小、搜索文件数；HTTP 请求可取消；
- **取消正确性**：取消令牌贯穿模型流与工具执行，取消后不继续向 Client 发 `session/update`（或仅发必要收尾）；
- **退出清理**：stdin EOF / 信号触发退出时取消所有任务，进程在有限时间内结束。

---

## 9. 里程碑

| 阶段 | 内容 | 交付物 | 预估 |
| --- | --- | --- | --- |
| **S0 协议骨架** | `markd acp serve` 启动路径；Agent 侧 `initialize` / `session/new` / `session/prompt` 接上 SDK；mock 模型回固定流式文本；`session/cancel` | 能与 mock ACP Client 完成一轮文本对话；stdout 纯净性测试 | 1–2 天 |
| **S1 模型接入** | `ModelProvider` + OpenAI 兼容 SSE 流式 + 工具调用协议；配置读取；错误处理 | 用真实模型完成流式问答（无工具） | 2–4 天 |
| **S2 工具与权限** | Markdown 工具集（read/write/edit/list/search/outline）；Client fs 桥接与本地回退；`session/request_permission`；取消贯穿 | 通过 ACP Client 修改工作区文件，权限卡片生效，可取消 | 3–5 天 |
| **S3 会话完善** | 历史裁剪、上下文预算、日志脱敏、并发与限流；可选 JSONL 持久化与 `session/load` | 长会话稳定；重启可恢复（可选） | 2–3 天 |
| **S4 集成验证** | 用 ACP 兼容性测试工具 + 真实 ACP Client（Zed 等）联调；修复边界问题；补齐文档 | 端到端验收通过，使用说明 | 2–3 天 |

---

## 10. 测试与验收

### 10.1 自动化测试

- Agent 协议单测/集成测试（进程内 stdio JSON-RPC harness）：
  - `initialize` 能力与版本协商；
  - `session/new` cwd 校验与 `mcpServers` 容忍；
  - `session/prompt` 流式 `session/update` 顺序与 `stopReason`；
  - `session/cancel` 中断模型流与工具并正确返回；
  - 权限请求：允许/拒绝/取消三条路径，拒绝时不写文件；
  - 路径越界（`..`、绝对路径越界、符号链接逃逸）全部被拒绝；
  - Client 声明 fs 能力时走 Client 接口（包括读写编辑器未保存内容），未声明时回退本地；
  - 模型错误、超时、流中断的错误路径；
  - stdout 仅含 JSON-RPC、日志全部在 stderr。
- 工具测试：`edit_file` 唯一匹配校验、大文件上限、原子写、搜索上限；
- 配置测试：环境变量覆盖、缺失 API Key 的友好错误、日志不泄露密钥。

### 10.2 联调与验收标准

1. 在真实 ACP Client（如 Zed）中配置启动命令 `markd acp serve`；
2. Client 完成 `initialize`，创建会话（cwd 指向一个 Markdown 笔记目录）；
3. 输入「读一下当前目录的 README，列出标题并改一个小节」，Agent 先读后请求写权限；
4. Client 弹出权限确认，允许后文件内容更新（优先更新编辑器缓冲区且可撤销，或落盘）；
5. 回复过程流式展示，工具调用有状态卡片；
6. 中途取消能立即停止且 `session/prompt` 返回 cancelled；
7. 进程无 GUI 窗口，退出后无残留进程；日志中无 API Key。

---

## 11. 风险与待确认

### 11.1 风险

- **模型能力与工具稳定性**：不同模型对并行工具调用、JSON Schema 支持差异大；系统提示词与工具描述需要实测迭代；
- **ACP Agent 侧细节多**：`session/update` 字段、权限选项、stopReason、工具调用状态流转须严格对照协议 Schema，建议用官方兼容性测试套件校验；
- **上下文长度**：长文档/长会话易超上下文；需要裁剪与摘要，可能导致信息丢失；
- **成本与耗时**：模型调用有费用和延迟，需要可取消、超时与明确错误展示；
- **安全**：虽不做 shell 工具，但写文件仍具破坏性，权限请求和 cwd 边界必须可靠；
- **标准演进**：SDK v2 草案已存在；继续锁定 v1 适配层，升级单独评估。

### 11.2 待确认（实施前）

1. **模型路线**：直连 OpenAI 兼容接口/Anthropic，还是经 `markd-backend` 代理转发？第一期不依赖后端，若第二期要走后端需先扩展后端接口与鉴权；
2. **首期支持哪些 provider**：先 OpenAI 兼容一家，还是同时做 Anthropic？
3. **是否允许 shell/终端类工具**：不建议第一版开放；如需要，只能通过 Client `terminal/*` 并逐次请求权限；
4. **是否需要会话持久化与 `session/load`**：放 S3 还是先不做；
5. **是否支持 MCP servers**：`session/new` 携带的 MCP 列表是否要真正接入（工作量较大，建议后续）。

---

## 12. 参考

- ACP v1 总览：<https://agentclientprotocol.com/protocol/v1/overview>
- ACP 初始化：<https://agentclientprotocol.com/protocol/v1/initialization>
- ACP 会话建立：<https://agentclientprotocol.com/protocol/v1/session-setup>
- ACP 提示轮次：<https://agentclientprotocol.com/protocol/v1/prompt-turn>
- ACP 文件系统：<https://agentclientprotocol.com/protocol/v1/file-system>
- ACP 终端：<https://agentclientprotocol.com/protocol/v1/terminals>
- ACP 工具调用与权限：<https://agentclientprotocol.com/protocol/v1/tool-calls>
- ACP 错误与 Schema：<https://agentclientprotocol.com/protocol/v1/schema>
- ACP 兼容性测试套件：<https://agentclientprotocol.com/libraries/testing>
- Rust SDK：<https://crates.io/crates/agent-client-protocol/3.1.0>
- Rust SDK 文档：<https://docs.rs/agent-client-protocol/3.1.0>