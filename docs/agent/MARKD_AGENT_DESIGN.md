# Markd 自有智能体设计方案

> 基于 `grok-build-main` 裁剪改造：去掉富文本终端（TUI），保留 Agent 运行时，模型层改为 API Key 直连（OpenAI / Anthropic 通用协议），并支持 provider 原生联网搜索（§6.7）。
> 日期：2027-01-01　状态：方案评审稿（未动代码）

---

## 0. 结论摘要（TL;DR）

| 项 | 结论 |
| --- | --- |
| 源码底座 | `grok-build-main` 是一个 Rust 虚拟 workspace，共 **108 个 crate**（约 193 万行 `.rs`），天然分成两条互不纠缠的线：**TUI 前端线**（`xai-grok-pager*`，可整体删除）和 **Agent 运行时线**（`xai-grok-shell` 及其 81 个依赖，全部保留）。`xai-grok-shell` **不依赖** pager，这是能干净剥离的结构前提。 |
| 去掉富文本终端 | 删除 19 个 TUI 专属 crate（其中 4 个是 `third_party` 下的 mermaid/dagre 依赖，合计**约 70 万行**）、6 个孤儿/测试工具 crate，`xai-grok-pager-bin`（3.9k 行，`grok` 可执行文件）也不保留，替换为一个 ~300 行的新入口 `markd-agent`，直接调 `xai_grok_shell::agent::app::run_stdio_agent`。 |
| 换成我们的模型 | 采样层 `xai-grok-sampler` **已经实现了三种线上协议**：OpenAI Chat Completions、OpenAI Responses、Anthropic Messages，并且 `[model.*]` / `[model_providers.*]` 配置体系已经支持 `base_url / api_key / env_key / api_backend / extra_headers / context_window`。真正要做的是：把 xAI 账户体系（OAuth、cli-chat-proxy、远程目录预取、遥测、更新）拆掉，给 Anthropic 协议补齐真实 API 所需细节（`anthropic-version`、`x-api-key`、`max_tokens`），收敛成「协议预设 + API Key」，并把默认模型/辅助模型/提示词换成本地配置。 |
| 内部 crate 全量改名 | 保留闭包内的 **82 个内部 crate 全部改名为 `markd-ai-*`**：`xai-grok-<x>` → `markd-ai-<x>`、`xai-<x>` → `markd-ai-<x>`、`prod-mc-cli-chat-proxy-types` → `markd-ai-chat-proxy-types`；新入口包名 `markd-ai-agent-bin`（二进制仍叫 `markd-agent`）。放在删完 TUI 之后、模型层改造之前，以脚本化「单次机械提交」完成（详见 §5）。 |
| 和 Markd 的关系 | 保留 `grok agent stdio` 这条 **ACP over stdio** 服务端通道（`MvpAgent` 已实现 `initialize / session/new / prompt / cancel / set_session_mode / set_session_model / set_session_config_option` 等），Markd 的 ACP 客户端（`markd-acp` / `markd-ui-acp`）直接把它当内置智能体拉起，界面落在已建好的 `MarkdAI` 标签页。 |
| 联网搜索 | **支持 provider 原生（服务端）联网搜索工具**，不是可选项：在既有 `HostedTool::WebSearch` 基础上按协议适配——OpenAI Responses 注入 `{"type":"web_search"}`，Anthropic Messages 注入服务端工具 `web_search_20250305` 并补齐 `server_tool_use` / `web_search_tool_result` / `citations` 的流式解析与多轮回传，Chat Completions 提供 `web_search_options` / 自定义网关原始工具两种预设；同时把原有的「函数工具 + 独立搜索请求」链路改成协议无关的工具模式，作为不支持 hosted 的模型兜底。统一 `[web_search] mode = auto|hosted|tool|off` 开关（详见 §6.7）。 |
| 工作量估计 | 7 个阶段（P0 / P1 / P1.5 改名 / P2 / P2.5 联网搜索 / P3 / P4），约 13–25 人日（详见 §8）。 |

---

## 1. 现状分析

### 1.1 仓库与构建

- 根 `Cargo.toml` 是虚拟 workspace（`resolver = "2"`），成员分布在 `crates/codegen`（业务 crate）、`crates/common`、`crates/build`、`third_party`、`prod`；Rust 工具链锁定 **1.94.0**（`rust-toolchain.toml`）。
- 许可证：**Apache License 2.0**，`LICENSE` 版权头为 `Copyright 2023-2026 SpaceXAI`，另有 `THIRD-PARTY-NOTICES`。改造后必须保留许可证与声明文件，并在被修改文件中标注变更（Apache-2.0 §4(b)）。
- 生产构建 `xai-grok-shell/build.rs` 在 release 下会下载并打包 ripgrep 15.0.0（可用 `GROK_SHELL_BUNDLE_RG_PATH` 覆盖）；debug 的 `cargo check` 不触发。

### 1.2 两条产品线

```
┌────────────────────────────── 前端线（TUI，全部删除）───────────────────────────────┐
│ xai-grok-pager-bin   可执行文件 `grok`（3.9k 行；clap 子命令：默认 TUI / agent / wrap / │
│                      login / models / sessions / update / dashboard / doctor …）      │
│ xai-grok-pager       540k 行 / 649 文件：app/、scrollback/、views/、minimal/、         │
│                      headless/、slash/、voice/、settings/、leader_cluster/、wrap_*、   │
│                      terminal_restore、agent_runtime.rs（约 80 行，启动胶水）           │
│ 渲染依赖：xai-grok-pager-render / pager-diff / pager-minimal / pager-pty-harness、      │
│           xai-ratatui-inline / xai-ratatui-textarea、xai-grok-markdown(-core)、        │
│           xai-grok-mermaid（+ dagre_rust / graphlib_rust / mermaid-to-svg /            │
│           ordered_hashmap）、xai-grok-voice、dashboard-store、gboom、active-sessions、  │
│           crash-handler、xai-grok-update，以及 ptyctl / ptyctl-cli                       │
└──────────────────────────────────────────────────────────────────────────────────────┘
                 │ 只依赖（单向）
                 ▼
┌────────────────────────────── Agent 运行时线（全部保留）──────────────────────────────┐
│ xai-grok-shell      会话 actor（AcpSession/MvpAgent）、ACP 服务端（run_stdio_agent）、  │
│                     headless/leader 入口、启动引导（init）、权限规则、压缩、反馈…       │
│ 依赖 81 个 crate：xai-grok-sampler / sampling-types / models / agent / tools /         │
│   tools-api / tool-runtime / workspace(-client/daemon/types) / sandbox / shell-terminal │
│   / mcp / hooks / memory / permission-rules / compaction / session-events /            │
│   session-search / acp-lib / plugin-marketplace / subagent-resolution / image /        │
│   worktree / sqlite-journal / …  + xai-grok-login / auth / secrets / telemetry / otel /│
│   cloud-config / announcements / feedback / diag-server / status-line / …              │
└──────────────────────────────────────────────────────────────────────────────────────┘
```

依赖闭包（用 `Cargo.toml` 生产依赖逐层展开实测）：

| 集合 | crate 数 | `.rs` 行数（含测试） |
| --- | ---: | ---: |
| 全 workspace | 108 | ~1,929,000 |
| `xai-grok-shell` 闭包（保留） | 82 | ~1,229,000 |
| `xai-grok-pager-bin` 闭包 − shell 闭包（**TUI 专属**） | 19 | ~701,600 |
| 两条线都到不了（测试/实验工具） | 6 | — |

### 1.3 入口与运行拓扑

`grok` 二进制（`xai-grok-pager-bin/src/main.rs`）按子命令分派：

| 命令 | 实际行为 | 本次去留 |
| --- | --- | --- |
| `grok`（无参） | 启动全屏富文本 TUI（pager） | **删** |
| `grok agent stdio` | 调 `xai_grok_shell::agent::app::run_stdio_agent`（`agent/app.rs:220`），**ACP 协议走 stdin/stdout**，pager 只是它的一个客户端 | **留，作为主入口** |
| `grok agent headless / serve / leader` | 走 grok.com WebSocket relay / 共享 leader 守护进程 / WebSocket 服务端；`run_headless` 源码里明确写着 "Headless mode requires a grok.com session" | **删**（均为 xAI 账户体系服务） |
| `grok -p "…"` / 其它子命令 | 无交互一次性调用 / 登录 / 会话管理 / 自更新 / 诊断 / wrap / share / trace … | **删** |

ACP 服务端（`xai-grok-shell/src/agent/mvp_agent/acp_agent.rs`）基于 `agent-client-protocol = 0.10.4`，已实现的方法：

- `initialize`（回传 `model_state` 等 `_meta`）
- `authenticate`（当前是 xAI OAuth / `xai.api_key` 等方法）
- `new_session` / `load_session` / `list_sessions` / `resume_session` / `close_session`
- `prompt` / `cancel`
- `set_session_mode` / `set_session_model` / `set_session_config_option`
- `ext_method` / `ext_notification`

这意味着「新界面」只需要做一个 ACP 客户端，协议层不需要我们发明。

### 1.4 模型调用链现状

```
ACP session/prompt
  └─ MvpAgent::prompt
       └─ session/acp_session_impl/sampler_turn.rs   ← 组装 SamplingConfig
            └─ xai-grok-sampler::SamplingClient
                 ├─ EndpointTemplate(base_url)  →  {base}/chat/completions  (ApiBackend::ChatCompletions)
                 │                                  {base}/responses        (ApiBackend::Responses)
                 │                                  {base}/messages         (ApiBackend::Messages)
                 ├─ 鉴权：AuthScheme::Bearer（默认，Authorization: Bearer）| XApiKey（x-api-key）
                 ├─ 重试 / 限流退避 / 空闲超时 / SSE 增量解码
                 │   stream/chat_completions.rs(875) · responses.rs(1670) · messages.rs(619)
                 └─ SamplingEvent → 会话 actor → 工具调用（xai-grok-tools / workspace / MCP）→ 持久化
```

关键现状（决定改造量）：

| 能力 | 代码位置 | 状态 |
| --- | --- | --- |
| OpenAI Chat Completions 请求/流 | `xai-grok-sampling-types/src/conversation/chat_completions.rs`、`sampler/src/stream/chat_completions.rs` | ✅ 完整 |
| OpenAI Responses 请求/流 | `conversation/responses.rs`、`stream/responses.rs` | ✅ 完整 |
| Anthropic Messages 请求/流 | `conversation/messages.rs`、`stream/messages.rs` | ✅ 较完整：text / tool_use / tool_result / image(base64) / thinking / redacted_thinking / cache_control / stop_reason / usage 均有 |
| 自定义模型 | `shell/src/agent/config.rs`（`ModelEntryConfig`、`resolve_model_list` 5 层合并）、`model_providers.rs` | ✅ `base_url / api_key / env_key / api_base_url / api_backend / extra_headers / query_params / context_window / context_windows / max_completion_tokens / temperature / top_p / reasoning_effort(s) / model_family` 全部可配 |
| 命名 Provider | `[model_providers.<id>]`（可被 `[model.X].model_provider = "<id>"` 引用） | ✅ 存在；但**没有 `auth_scheme` 字段**（只能写在模型级），也**没有协议预设** |
| BYOK 防泄漏 | `resolve_model_list` 对非 xAI 的 `base_url` 强制 `auth_provider = fail_closed`；`resolve_credentials` 只在 xAI URL 上才可能带 session token | ✅ 已有 |
| 默认模型目录 | `xai-grok-models/default_models.json`（xAI Grok 系列），`default_model_entries(&cfg.endpoints)` | ❌ xAI 专用，需要替换为「配置为准」 |
| 凭据解析顺序 | `resolve_credentials`：`api_key` → `env_key` → `auth_provider` 缓存 token → session token → `XAI_API_KEY` 环境变量 | ⚠️ 需要砍掉后两项 |
| Anthropic 真实接口适配 | 全仓库 `grep anthropic-version` 为 0 处；`AuthScheme` 默认 `Bearer`；`build_messages_request` 里 `max_tokens = req.max_output_tokens.unwrap_or(0)` | ❌ 三处缺口（详见 §6.4） |

**一句话**：协议适配和采样器的 90% 工程已经在这个仓库里，缺的是把「xAI 账户体系 + 默认值 + 品牌」剥掉，并补齐 Anthropic 直连的协议细节。

### 1.5 与 xAI 强绑定的部分（改造清单依据）

| 绑定 | 位置 | 耦合程度 | 处理策略 |
| --- | --- | --- | --- |
| OAuth / OIDC / session token / token 自动刷新 | `xai-grok-login`（`AuthManager`）；`xai-grok-shell` 中 **84 个文件 663 处**引用 `xai_grok_login::`；ACP `initialize` 的 `auth_methods` 由 `agent/auth_method.rs::build_auth_methods` 生成 | 深 | **不物理删除 crate**，做「单一 API Key 模式」收口：见 §6.3 |
| 启动期外联 | `run_stdio_agent` 里 `create_auth_manager` + `start_proactive_refresh` + `xai_grok_cloud_config::managed_config::ensure_managed_policy_present` + `resolve_boot_startup_settings`（远程 settings、模型预取） | 中 | 在入口/启动引导处删除，统一改为本地配置同步读取 |
| 远程模型目录预取 | pager-bin 启动前 `prefetch_models` → `{models_base_url}/models`；`resolve_boot_startup_settings` | 中 | 删；模型列表只来自本地配置 |
| 自更新 / 版本策略 | `xai-grok-update`（只在 pager-bin 闭包内，删 pager-bin 后自动消失） | 低 | 随 TUI 一起删 |
| 遥测 / 打点 | `xai-grok-telemetry`（shell 内 **960 处**）、`xai-grok-otel`、`xai-mixpanel`、`xai-grok-diag-server`、`xai-grok-feedback`、`xai-grok-announcements` | 深（遥测） | 一期：运行时全部关掉（不发任何请求）；不删 crate、不批量改调用点 |
| 云端配置 / 灰度 | `xai-grok-cloud-config`（68 处引用） | 中 | 同上：断网/本地配置兜底 |
| xAI 模型专属字段 | `compactions_remaining`（`x-compactions-remaining` 头）、`compaction_at_tokens`（`x-compaction-at` 头）、`deployment_id_from_key`、doom-loop、`model_family: "xai"` 分支、`prompt_cache_key` 仅 Responses 转发 | 中 | 非 xAI 模型这些字段留空即不生效；模型条目里统一不写 |
| `web_search` 工具与托管搜索 | `xai-grok-shell/src/tools/config.rs` 默认指向 `default_web_search_model()`；`tools/implementations/web_search/client.rs` 写死 Responses 协议 + Bearer；另有一条服务端托管工具链路 `HostedTool::WebSearch`（`sampling-types/src/conversation.rs:496`、`sampler/src/client.rs:168`、`stream/responses.rs:497`、`acp_session_impl/tool_dispatch.rs:96`） | 中 | **必须支持**：按三种协议适配 provider 原生联网搜索（hosted），并把函数工具式搜索改成协议无关兜底，见 §6.7 |
| 辅助小模型 | `config/mod.rs`（516/563/620/624 行）：`web_search`、`session_summary`、`image_description` 默认取 `default_*_model()`（xAI 模型 ID） | 低 | 未配置时一律回落到用户默认模型 |
| 人设 / 品牌 | `xai-grok-agent/templates/prompt.md` 首句 `You are ${{ system_prompt_label }} released by xAI.`；`default_agent_type() = "grok-build-plan"`；app 名 `grok`；HOME 目录 `~/.grok`（可用 `GROK_HOME` 覆盖，`xai-dirs/src/lib.rs`） | 低 | 文案替换 + 入口固定 `GROK_HOME` 到 Markd 自己的目录 |
| xAI 域名 | `api.x.ai`、`auth.x.ai`、`cli-chat-proxy.grok.com`、`grok.com`、`accounts.x.ai` | 中 | 代码中默认值集中替换/清空；运行期不允许回落到 xAI 域名 |

---

## 2. 目标与设计原则

### 2.1 目标

1. **G1 去终端化**：交付物里不再有 TUI / ratatui / 终端渲染 / 主题 / 快捷键 / 斜杠命令界面 / 终端恢复等任何「富文本终端」代码；它是一个**无界面的智能体内核 + ACP 服务端**，界面由 Markd 提供。
2. **G2 通用模型接入**：只用 API Key 方式调用模型，支持三种线上协议：
   - OpenAI Chat Completions（及所有 OpenAI 兼容网关）
   - OpenAI Responses
   - Anthropic Messages
   地址、模型名、Key、上下文窗口全可配；不再有 xAI 登录、不再默认打 xAI 域名。
3. **G3 保留全部 Agent 能力**：工具集（文件读写编辑、终端命令、搜索、计划、子智能体…）、工作区与 Git 集成、MCP、Hooks、Skills、Memory、权限规则/审批、沙箱、压缩（auto-compact）、会话持久化、搜索、Checkpoint 等原样可用。
4. **G4 成为 Markd 内置智能体**：Markd 的 `MarkdAI` 标签页通过 ACP 驱动它；API Key / 模型在 Markd 设置里配置；后续可演进为进程内库。
5. **G5 内部 crate 全量改名**：保留范围内所有内部 crate 统一改名为 `markd-ai-*`（Cargo 包名、目录名、Rust 引用路径、workspace 依赖表），不再出现 `xai-*` 命名；见 §5。
6. **G6 Provider 原生联网搜索**：支持模型供应商原生的服务端联网搜索工具（OpenAI Responses `web_search`、Anthropic Messages `web_search_20250305`、Chat Completions `web_search_options`/网关原始工具），回答带可点击引用来源；并保留协议无关的工具式搜索作为不支持 hosted 的模型的兜底；见 §6.7。

### 2.2 设计原则

- **先摘叶、再修枝、最后换根**：TUI 是叶子（零反向依赖），先删；xAI 账户/遥测是枝条，先切断运行时行为；模型层是根，按需替换。
- **能留则留**：用户要求「代码都要，只去不要的」。凡不是 TUI 专属、不是 xAI 运行时必需的外联，都保留（哪怕暂时用不到）。除 §5 规定的统一改名为独立机械提交外，不做其它大规模重构。
- **最小侵入**：模型层优先在「配置解析 + 凭据解析 + 启动引导」三个汇点做收敛，而不是沿着 663 处引用逐一改。
- **可回退**：每个阶段独立可编译、可用测试验证；删除文件前记录清单。

### 2.3 非目标（本期不做）

- 多模态输入输出以外的能力扩展（图片输入沿用已有 `ContentPart::Image`）。
- ~~把 xAI 内部 crate 全部改名~~ → 已升级为 **G5**（见 §5，全量改名为 `markd-ai-*`）。仅以下「兼容性标识」不随改名变动：线协议/落盘格式里的字段与字符串、第三方依赖 crate 名、版权头。
- TUI 之外的其它客户端形态（VS Code 插件、Web UI 等）。

---

## 3. 目标架构

### 3.1 总体拓扑（推荐：一期走 ACP 子进程）

```
┌───────────────────────────── Markd 桌面端（egui，macOS/Windows/Linux）─────────────────────────────┐
│  MarkdAI 标签页（app/markd_ai.rs）                                                                 │
│    ├─ 会话 UI：消息流 / 思考 / 工具调用卡片 / diff / 权限审批条                                        │
│    ├─ 模型选择器：来自 ACP initialize 的 _meta.model_state（即 markd-agent 的模型目录）                │
│    └─ 设置页「智能体 → MarkdAI」：协议预设 / base_url / 模型 / API Key / 上下文窗口 / 测试连接          │
│            │ 凭据库（markd-auth 加密文件，不起钥匙串弹窗）                                              │
│            ▼                                                                                        │
│  ACP 客户端（markd-acp / markd-ui-acp 的 stdio JSON-RPC 通道）                                        │
└────────────┼──────────────────────────────────────────────────────────────────────────────────────┘
             │  stdin/stdout：initialize · session/new · session/prompt · session/cancel · session/update …
             ▼
┌─────────────────────────── markd-agent（新入口二进制，ACP server）─────────────────────────────┐
│  main：解析参数 → 设 HOME/日志 → 读 config → run_stdio_agent(cfg, None, memory_cfg)               │
│  ┌──────────────────────── xai-grok-shell（原样保留）─────────────────────────────┐             │
│  │  MvpAgent（ACP）→ Session actor → 工具运行时 / 工作区 / MCP / Hooks / Memory   │             │
│  │       └─ sampler_turn：resolve_model_list → resolve_credentials → SamplingClient│            │
│  └────────────────────────────────────────────┬──────────────────────────────────┘             │
│                                               ▼                                                  │
│    SamplingClient ── HTTPS ──> {base_url}/chat/completions | /responses | /messages             │
│                         OpenAI · Anthropic · 任意 OpenAI 兼容网关（DeepSeek/通义/OpenRouter/Ollama…）│
└──────────────────────────────────────────────────────────────────────────────────────────────────┘
```

为什么一期选 ACP 子进程而不是进程内库：

| 维度 | ACP 子进程（推荐） | 进程内链接（二期可选） |
| --- | --- | --- |
| 复用度 | 直接复用已写好的 `run_stdio_agent` + `MvpAgent`（几十个 ACP 方法零成本） | 需要自己驱动 `SessionActor`/`MvpAgent` 并转事件，工作量大 |
| 与 Markd 现状衔接 | Markd 已有完整 ACP 客户端，外部智能体就是这么接的 | 需新写桥接（tokio↔egui 通道） |
| 稳定性 | 子进程崩溃不拖垮编辑器；可随时换成本地/远程 ACP 智能体 | 共享进程，需要隔离 panic/阻塞 |
| 开销 | 一个子进程（tokio 运行时） | 零 IPC |
| 数据通道 | JSON-RPC 足够承载流式文本/工具事件 | 可零拷贝拿内部事件 |

因此：**一期 ACP 子进程**；把 MarkdAI 做成「内置 ACP 智能体描述符」，与现有 opencode / CodeBuddy 等外部智能体走同一套 `markd-acp` 事件管线。二期如果要更深的 UI（例如把 token 级事件直接接进编辑器续写），再把 `xai-grok-shell` 作为库链接进 Markd（届时 `xai-grok-shell` 本身已经是纯库+薄入口）。

### 3.2 改造后的 workspace 结构

> 下表的 crate 名沿用改名前旧名，统一改名后的包名对照见 §5.4（例如 `xai-grok-shell` → `markd-ai-shell`，新入口包 `markd-ai-agent-bin`）。

| 类别 | 内容 |
| --- | --- |
| **删除** | 19 个 TUI 专属 crate（§4.1）+ 4 个 orphan 工具 crate（§4.2）+ `xai-grok-pager-bin` |
| **新增** | `crates/codegen/markd-ai-agent-bin`（包名 `markd-ai-agent-bin`，`[[bin]] name = "markd-agent"`）：唯一可执行文件 `markd-agent`（~300 行），产物随后打进 Markd 安装包资源目录 |
| **新增（可选小 crate）** | `markd-ai-protocol`（协议预设/默认头/配置示例的唯一真源，~200 行，避免预设逻辑散落在 shell 里） |
| **保留（行为改造，改名为 `markd-ai-*` 见 §5）** | `xai-grok-shell`、`xai-grok-sampler`、`xai-grok-sampling-types`、`xai-grok-models`（目录改为空/内置默认模型指向配置）、`xai-grok-agent`、`xai-grok-tools*`、`xai-grok-workspace*`、`xai-grok-mcp`、`xai-grok-hooks`、`xai-grok-memory`、`xai-grok-sandbox`、`xai-grok-shell-terminal`、`xai-grok-compaction`、`xai-grok-session-*`、`xai-grok-permission-rules`、`xai-acp-lib`、`xai-tool-runtime` 等 |
| **保留但运行时禁用** | `xai-grok-login`（仅保留空壳 `AuthManager` 接口，见 §6.3）、`xai-grok-cloud-config`、`xai-grok-telemetry` / `xai-otel` / `xai-mixpanel`、`xai-grok-feedback`、`xai-grok-announcements`、`xai-grok-diag-server`、`xai-grok-plugin-marketplace`（远程插件市场请求关闭） |

> 关于「终端」的边界：`xai-grok-shell-terminal` 是**智能体执行 shell 命令的 PTY 工具层**（工具 `run_terminal_cmd` 等用它），必须保留；要删的是**把模型输出画成富文本终端的 TUI**（`xai-grok-pager*`、`xai-ratatui-*`、`xai-grok-markdown*`、`xai-grok-mermaid`、`xai-grok-voice`、`xai-grok-dashboard-store`、`status-line` 的绘制部分等）。

---

## 4. 富文本终端剥离方案

### 4.1 整 crate 删除（TUI 专属 19 个 + `xai-grok-pager-bin` + 孤儿工具）

| crate | 建议动作 | 说明 |
| --- | --- | --- |
| `xai-grok-pager` | 删除 | TUI 主程序（540k 行 / 649 文件）：app/、scrollback/、views/、minimal/、slash/、settings/、voice/、wrap_*、leader_cluster/、headless/、export_cmd、share_cmd… |
| `xai-grok-pager-bin` | 删除，替换为 `markd-ai-agent-bin`（bin `markd-agent`） | 可执行入口；见 §4.3 需要抢救的胶水 |
| `xai-grok-pager-render` / `xai-grok-pager-diff` / `xai-grok-pager-minimal` | 删除 | TUI 渲染 / 内联 diff 渲染 / minimal 模式 |
| `xai-grok-pager-pty-harness` / `ptyctl` / `ptyctl-cli` | 删除（孤儿） | 只被 pager 的 PTY 测试用 |
| `xai-ratatui-inline` / `xai-ratatui-textarea` | 删除 | ratatui 内联视口与文本域控件 |
| `xai-grok-markdown` / `xai-grok-markdown-core` / `xai-grok-mermaid` | 删除 | TUI 用 Markdown → ANSI 渲染与 mermaid 终端图；**不影响** Markd 自己的 Markdown 渲染 |
| `dagre_rust` / `graphlib_rust` / `mermaid-to-svg` / `ordered_hashmap`（third_party） | 删除 | 上述 mermaid 终端渲染的依赖 |
| `xai-grok-voice` | 删除 | 语音输入（TUI 专属） |
| `xai-grok-dashboard-store` / `xai-grok-active-sessions` | 删除 | TUI dashboard / 本地会话面板数据存储 |
| `xai-grok-gboom` | 删除 | 崩溃前 TUI 截图回放（pager-bin 专用） |
| `xai-crash-handler` | 删除（或评估替换） | pager-bin 崩溃处理；Markd 侧不需要 |
| `xai-grok-update` | 删除 | 自更新（只被 pager 系引用），我们的分发走 Markd 安装包 |
| `xai-grok-markdown-fuzz`（fuzz crate） | 删除 | 随 markdown 一起 |

### 4.2 其它孤儿（不在任何保留闭包里）

`xai-grok-pager-pty-harness`、`ptyctl`、`ptyctl-cli`（已列上表）、`xai-grok-test-support`、`xai-test-utils`、`xai-grok-markdown/fuzz`：建议一并删掉，避免 workspace 成员悬空。

### 4.3 新入口 `markd-agent` 要「抢救」的启动胶水

`xai-grok-pager-bin/src/main.rs` 里 `Command::Agent` 分支有约 300–400 行与 TUI 无关的启动逻辑，需要搬进新 bin crate（或下沉到 `xai-grok-shell` 的一个新 `entrypoints` 模块）：

必带：
- clap 参数（极简）：`markd-agent [--version] [--config <path>]`，默认即 ACP stdio；可选 `--model <id>`、`--cwd <dir>`（ACP `session/new` 会带 cwd，可不加）。
- `Config` 装载：`load_effective_config` → `AgentConfig::new_from_toml_cfg`（`xai-grok-shell::agent::config`）。
- 日志：`tracing` 初始化写到 **stderr**（stdout 被 ACP JSON-RPC 占用）。
- 终态清理：沿用 `run_stdio_agent` 自带逻辑（它内部会关闭 PTY、drain 上传、清理 fs watcher）；`agent_command.rs` 的 `spawn_signal_flush` 可精简保留（去掉遥测 flush）。
- 设置 `GROK_HOME`（若由 Markd 拉起，由 Markd 传 env；独立运行时默认 `~/.markd/agent` 由 `xai-dirs` 补丁或入口兜底设置）。

不带：
- `auto_update` / `enforce_version_policy_or_exit` / `xai_grok_update`
- `prefetched_models` 远程预取、`remote_settings` 拉取、`xai_grok_cloud_config::managed_config` 策略同步
- telemetry flush、leader 解析（`resolve_leader_mode`）、`AgentRuntime`（77 行，依赖 pager 的 `app::LeaderMode`）
- 任何 `Command::Dashboard / Login / Wrap / Share / Trace / Tutorial / Doctor / Mcp…` 子命令

入口骨架（目标形态示意）：

```rust
// crates/codegen/markd-ai-agent-bin/src/main.rs
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 1. stderr tracing；2. 确定 HOME（env 优先，否则 <Markd data>/agent）
    // 3. raw = load_effective_config()?; cfg = Config::new_from_toml_cfg(&raw)?;
    // 4. xai_grok_shell::agent::app::run_stdio_agent(&cfg, None, cfg.memory_config.clone()).await
}
```

### 4.4 保留 crate 内的「TUI 残留」怎么办

- `xai-grok-status-line` 虽被 shell 等处引用，但只产出字符串模型、不画界面 → **保留不动**（不触发编译错误即可）。
- `xai-grok-shell` 内部为 pager 提供的部分 `ext_method` / 事件字段（如状态栏文案、tips）一期**保留**（ACP 客户端不消费即可），避免动大文件。
- 原则：**一期只保证编译期不再链接任何 ratatui/crossterm/pager crate**；保留闭包里的零散 UI 分支在后续迭代中随改随删。

### 4.5 验收标准（P1）

1. `cargo check --workspace` 通过（workspace 成员 108 → 约 83：删 19 个 TUI 专属 + 6 个孤儿 + pager-bin，新增 1 个 `markd-ai-agent-bin`）。
2. `cargo tree -p markd-agent | grep -E "ratatui|crossterm|xai-grok-pager|xai-grok-markdown|xai-grok-mermaid"` 无输出。
3. 新二进制启动后：`initialize` → `session/new` → `session/prompt`（对 mock OpenAI 服务）能流式返回文本并落盘会话。

---

## 5. xAI 内部 crate 全量改名（`xai-*` → `markd-ai-*`）

> 要求：**保留范围内的所有内部 crate 全部改名为 `markd-ai-*`**。这是独立于「去 TUI」和「换模型」的一步纯机械改名，单独一个阶段（P1.5）、单独一个提交完成。

### 5.1 改名范围与命名规则

- **参与改名**：`xai-grok-shell` 闭包内的 **82 个内部 crate**（见 §5.4 映射表）+ 新建的入口 crate `markd-ai-agent-bin`。
- **不参与改名**：已随 TUI 删除的 26 个 crate（19 个 TUI 专属 + 6 个孤儿 + `xai-grok-pager-bin`，直接消失，不需要新名字）；第三方依赖 crate（`agent-client-protocol` 等保持原名）；`LICENSE` 与版权头。

| 原前缀 / 原名 | 新前缀 / 新名 | 示例 |
| --- | --- | --- |
| `xai-grok-<x>` | `markd-ai-<x>` | `xai-grok-shell` → `markd-ai-shell`；`xai-grok-tools` → `markd-ai-tools`；`xai-grok-sampling-types` → `markd-ai-sampling-types`；`xai-grok-login` → `markd-ai-login` |
| `xai-<x>` | `markd-ai-<x>` | `xai-acp-lib` → `markd-ai-acp-lib`；`xai-dirs` → `markd-ai-dirs`；`xai-tool-runtime` → `markd-ai-tool-runtime`；`xai-proto-build` → `markd-ai-proto-build` |
| `prod-mc-cli-chat-proxy-types` | `markd-ai-chat-proxy-types` | 唯一不以 `xai-` 开头的内部 crate（目录 `prod/mc/cli-chat-proxy-types` → `prod/mc/markd-ai-chat-proxy-types`） |
| 新入口 | `markd-ai-agent-bin`（二进制名 `markd-agent`） | `crates/codegen/markd-ai-agent-bin`，`[[bin]] name = "markd-agent"` |

规则要点：

1. **不留 grok 字样**：`xai-grok-<x>` 去掉 `grok-` 段直接变 `markd-ai-<x>`，不允许出现 `markd-ai-grok-*`。
2. **目录名 = 包名**：`crates/codegen/xai-grok-shell` → `crates/codegen/markd-ai-shell`、`crates/common/xai-circuit-breaker` → `crates/common/markd-ai-circuit-breaker`、`crates/build/xai-proto-build` → `crates/build/markd-ai-proto-build`、`prod/mc/cli-chat-proxy-types` → `prod/mc/markd-ai-chat-proxy-types`；保留 `codegen / common / build / prod` 的目录分组。
3. **Rust 路径随包名自动转 snake_case**：`xai_grok_shell::` → `markd_ai_shell::`、`xai_dirs::` → `markd_ai_dirs::`、`xai_grok_tools_api::` → `markd_ai_tools_api::`。
4. **一次到位、不留旧名别名**（不保留 `package = "xai-grok-shell"` 的依赖别名），避免长期双名并存。
5. 重名检查已做过：82 个新包名互不冲突，也不与外部依赖冲突（如 `xai-grok-agent` → `markd-ai-agent`，与 `xai-agent-lifecycle` → `markd-ai-agent-lifecycle` 不同名）。

### 5.2 不做机械改名的内容（二次审计时逐条归类）

机械替换**只**作用于 crate 名的两种形态：kebab（`xai-grok-shell`）与 snake（`xai_grok_shell`）。不替换裸 `xai` 单词，也不在字符串字面量里盲目替换。以下类别单独处理：

| 类别 | 例子 | 处理 |
| --- | --- | --- |
| 版权 / 许可 | `LICENSE`、文件头 `Copyright 2023-2026 SpaceXAI`、`THIRD-PARTY-NOTICES` | **不改**（Apache-2.0 要求保留归属声明） |
| 线协议 / 落盘格式 | ACP JSON-RPC 方法名与 `_meta` 键、`session/update` 事件名、HTTP 头名、protobuf 字段名/服务名、SQLite 表名与 SQL | **不改**，避免破坏与 Markd 客户端及历史会话/数据库的兼容 |
| User-Agent / 日志 target 等产品字符串 | `"xai-grok-cli"`、`"xai-grok-build/{version}"`、`x_xai_token_auth=xai-grok-cli` | 不强制；随 P4 品牌清理逐条改或删，不改也能正常工作 |
| 环境变量与配置目录 | `GROK_HOME`、`XAI_API_KEY`、`~/.grok`、`[model.*]` 配置键 | 配置键不改；`GROK_HOME` 在 P4 增加 `MARKD_AI_HOME`（旧名兼容读取一个版本）；`XAI_API_KEY` 随 P2 凭据改造删除 |
| 行为相关内部字符串 | `model_family: "xai"`、认证方法 id `"xai.api_key"` | `model_family` 默认不填（新配置无此值）；认证方法 id 在 P2 收敛为 `api_key`，届时一并替换 |
| 文档与测试中的旧名 | crate 内 `README.md` / `AGENTS.md`、断言写死的 `xai-grok-shell` 命令、`crates/codegen/xai-grok-shell/AGENTS.md` 路径字符串 | 编译相关（`include_str!` / 路径字符串 / 命令字符串）随改名列一起改；纯文档可随后统一扫一遍 |
| 代码内的 `include_str!("../../xai-grok-xxx/…")` 跨 crate 路径 | 少数 crate 引用邻居的模板/资产 | 属于 kebab 形态，会被脚本覆盖；编译报错兜底 |

### 5.3 执行方式（脚本化 + 单次机械提交）

**时点**：P1（删 TUI）之后、P2（模型层改造）之前；独立提交，改名前冻结其他改动以免冲突。P1.5 之后所有 crate 名以 `markd-ai-*` 为准（本文其余章节若出现旧名，按 §5.4 对照）。

步骤：

1. **映射表入库**：把 §5.4 落成 `docs/crate_rename_map.tsv`（列：`old_pkg / new_pkg / old_dir / new_dir`），作为脚本与审计的唯一真源。
2. **文本替换脚本**（Python，一次性、可重跑校验）：遍历保留闭包内全部 `Cargo.toml` / `*.rs` / `build.rs` / 文档等文件，对 82 组映射按**长名优先**顺序替换两种形态：
   - kebab：`xai-grok-shell` → `markd-ai-shell`（覆盖 `members`、路径依赖 `path = "../xai-grok-x"`、feature 引用 `xai-grok-shell/test-support`、`package = "…"`、`[[bin]] path`、`include_str!` 相对路径、测试里的 `cargo test -p …` 字符串）；
   - snake：`xai_grok_shell` → `markd_ai_shell`（覆盖 `use xai_grok_shell::…`、`xai_grok_shell::Foo` 全限定路径、宏展开里的 crate 路径）；
   - 裸 `xai` / `xai_grok` 单独出现（如 `xai.api_key`、`XAI_API_KEY`、`api.x.ai`）**不动**。
3. **目录改名**：`git mv` 每个 crate 目录到新名（保持 `crates/codegen|common|build`、`prod/mc` 分组）；更新根 `Cargo.toml` 的 `members` 与 `[workspace.dependencies]` 的 key 和 `path`。
4. **重建锁文件**：`Cargo.lock` 中的包名会随 `cargo check` 自动刷新（或用 `cargo metadata` 生成），确认无旧包名残留。
5. **编译修复**：预计残余几十处，逐条人工改——`build.rs` 里按包名拼的路径、`cfg(feature = "xai-grok-…")` 之类字符串、测试命令、跨 crate 资产路径。
6. **审计**：
   - `cargo metadata --no-deps`：除白名单外，所有 `name` 以 `markd-ai-` 开头、目录不存在 `xai-` 前缀；
   - `grep -rnE "\bxai[-_](grok[-_])?" crates/ prod/ Cargo.toml` 的剩余命中逐条归类（预期只剩版权头、线协议字符串、待 P2/P4 清理项）；
   - `cargo check --workspace`；`cargo test -p markd-ai-sampler -p markd-ai-sampling-types`；`markd-ai-shell` 关键单测；`markd-agent` 对 mock LLM 跑通一轮 ACP 会话（回归 §4.5）。

### 5.4 完整改名映射表（82 个保留 crate + 1 个新入口）

| 原包名 | 新包名 | 原目录（改名后目录同构换名） |
| --- | --- | --- |
| `prod-mc-cli-chat-proxy-types` | `markd-ai-chat-proxy-types` | `prod/mc/cli-chat-proxy-types` |
| `xai-acp-lib` | `markd-ai-acp-lib` | `crates/codegen/xai-acp-lib` |
| `xai-agent-lifecycle` | `markd-ai-agent-lifecycle` | `crates/codegen/xai-agent-lifecycle` |
| `xai-chat-state` | `markd-ai-chat-state` | `crates/codegen/xai-chat-state` |
| `xai-circuit-breaker` | `markd-ai-circuit-breaker` | `crates/common/xai-circuit-breaker` |
| `xai-codebase-graph` | `markd-ai-codebase-graph` | `crates/codegen/xai-codebase-graph` |
| `xai-compaction-transcript` | `markd-ai-compaction-transcript` | `crates/codegen/xai-compaction-transcript` |
| `xai-computer-hub-core` | `markd-ai-computer-hub-core` | `crates/common/xai-computer-hub-core` |
| `xai-computer-hub-mcp-adapter` | `markd-ai-computer-hub-mcp-adapter` | `crates/common/xai-computer-hub-mcp-adapter` |
| `xai-computer-hub-sdk` | `markd-ai-computer-hub-sdk` | `crates/common/xai-computer-hub-sdk` |
| `xai-dirs` | `markd-ai-dirs` | `crates/codegen/xai-dirs` |
| `xai-fast-worktree` | `markd-ai-fast-worktree` | `crates/codegen/xai-fast-worktree` |
| `xai-file-utils` | `markd-ai-file-utils` | `crates/codegen/xai-file-utils` |
| `xai-fsnotify` | `markd-ai-fsnotify` | `crates/codegen/xai-fsnotify` |
| `xai-fuzzy-file-search` | `markd-ai-fuzzy-file-search` | `crates/codegen/xai-fuzzy-file-search` |
| `xai-gix-status` | `markd-ai-gix-status` | `crates/codegen/xai-gix-status` |
| `xai-grok-agent` | `markd-ai-agent` | `crates/codegen/xai-grok-agent` |
| `xai-grok-announcements` | `markd-ai-announcements` | `crates/codegen/xai-grok-announcements` |
| `xai-grok-auth` | `markd-ai-auth` | `crates/codegen/xai-grok-auth` |
| `xai-grok-bundle` | `markd-ai-bundle` | `crates/codegen/xai-grok-bundle` |
| `xai-grok-cloud-config` | `markd-ai-cloud-config` | `crates/codegen/xai-grok-cloud-config` |
| `xai-grok-compaction` | `markd-ai-compaction` | `crates/common/xai-grok-compaction` |
| `xai-grok-config` | `markd-ai-config` | `crates/codegen/xai-grok-config` |
| `xai-grok-config-types` | `markd-ai-config-types` | `crates/codegen/xai-grok-config-types` |
| `xai-grok-diag-server` | `markd-ai-diag-server` | `crates/codegen/xai-grok-diag-server` |
| `xai-grok-egress-proxy` | `markd-ai-egress-proxy` | `crates/codegen/xai-grok-egress-proxy` |
| `xai-grok-env` | `markd-ai-env` | `crates/codegen/xai-grok-env` |
| `xai-grok-external-agent-migration` | `markd-ai-external-agent-migration` | `crates/codegen/xai-grok-external-agent-migration` |
| `xai-grok-extra-ca` | `markd-ai-extra-ca` | `crates/codegen/xai-grok-extra-ca` |
| `xai-grok-feedback` | `markd-ai-feedback` | `crates/codegen/xai-grok-feedback` |
| `xai-grok-file-lock` | `markd-ai-file-lock` | `crates/codegen/xai-grok-file-lock` |
| `xai-grok-foreign-sessions` | `markd-ai-foreign-sessions` | `crates/codegen/xai-grok-foreign-sessions` |
| `xai-grok-hooks` | `markd-ai-hooks` | `crates/codegen/xai-grok-hooks` |
| `xai-grok-http` | `markd-ai-http` | `crates/codegen/xai-grok-http` |
| `xai-grok-image` | `markd-ai-image` | `crates/codegen/xai-grok-image` |
| `xai-grok-lifecycle` | `markd-ai-lifecycle` | `crates/codegen/xai-grok-lifecycle` |
| `xai-grok-login` | `markd-ai-login` | `crates/codegen/xai-grok-login` |
| `xai-grok-mcp` | `markd-ai-mcp` | `crates/codegen/xai-grok-mcp` |
| `xai-grok-memory` | `markd-ai-memory` | `crates/codegen/xai-grok-memory` |
| `xai-grok-models` | `markd-ai-models` | `crates/codegen/xai-grok-models` |
| `xai-grok-otel` | `markd-ai-otel` | `crates/codegen/xai-grok-otel` |
| `xai-grok-paths` | `markd-ai-paths` | `crates/codegen/xai-grok-paths` |
| `xai-grok-permission-rules` | `markd-ai-permission-rules` | `crates/codegen/xai-grok-permission-rules` |
| `xai-grok-plugin-marketplace` | `markd-ai-plugin-marketplace` | `crates/codegen/xai-grok-plugin-marketplace` |
| `xai-grok-sampler` | `markd-ai-sampler` | `crates/codegen/xai-grok-sampler` |
| `xai-grok-sampling-types` | `markd-ai-sampling-types` | `crates/codegen/xai-grok-sampling-types` |
| `xai-grok-sandbox` | `markd-ai-sandbox` | `crates/codegen/xai-grok-sandbox` |
| `xai-grok-secrets` | `markd-ai-secrets` | `crates/codegen/xai-grok-secrets` |
| `xai-grok-session-events` | `markd-ai-session-events` | `crates/codegen/xai-grok-session-events` |
| `xai-grok-session-search` | `markd-ai-session-search` | `crates/codegen/xai-grok-session-search` |
| `xai-grok-shared` | `markd-ai-shared` | `crates/codegen/xai-grok-shared` |
| `xai-grok-shell` | `markd-ai-shell` | `crates/codegen/xai-grok-shell` |
| `xai-grok-shell-base` | `markd-ai-shell-base` | `crates/codegen/xai-grok-shell-base` |
| `xai-grok-shell-session-support` | `markd-ai-shell-session-support` | `crates/codegen/xai-grok-shell-session-support` |
| `xai-grok-shell-terminal` | `markd-ai-shell-terminal` | `crates/codegen/xai-grok-shell-terminal` |
| `xai-grok-status-line` | `markd-ai-status-line` | `crates/codegen/xai-grok-status-line` |
| `xai-grok-subagent-resolution` | `markd-ai-subagent-resolution` | `crates/codegen/xai-grok-subagent-resolution` |
| `xai-grok-telemetry` | `markd-ai-telemetry` | `crates/codegen/xai-grok-telemetry` |
| `xai-grok-tools` | `markd-ai-tools` | `crates/codegen/xai-grok-tools` |
| `xai-grok-tools-api` | `markd-ai-tools-api` | `crates/codegen/xai-grok-tools-api` |
| `xai-grok-version` | `markd-ai-version` | `crates/codegen/xai-grok-version` |
| `xai-grok-workspace` | `markd-ai-workspace` | `crates/codegen/xai-grok-workspace` |
| `xai-grok-workspace-client` | `markd-ai-workspace-client` | `crates/codegen/xai-grok-workspace-client` |
| `xai-grok-workspace-daemon` | `markd-ai-workspace-daemon` | `crates/codegen/xai-grok-workspace-daemon` |
| `xai-grok-workspace-types` | `markd-ai-workspace-types` | `crates/codegen/xai-grok-workspace-types` |
| `xai-hooks-plugins-types` | `markd-ai-hooks-plugins-types` | `crates/codegen/xai-hooks-plugins-types` |
| `xai-hunk-tracker` | `markd-ai-hunk-tracker` | `crates/codegen/xai-hunk-tracker` |
| `xai-interjection-core` | `markd-ai-interjection-core` | `crates/common/xai-interjection-core` |
| `xai-message-delivery-core` | `markd-ai-message-delivery-core` | `crates/common/xai-message-delivery-core` |
| `xai-mixpanel` | `markd-ai-mixpanel` | `crates/codegen/xai-mixpanel` |
| `xai-prompt-queue` | `markd-ai-prompt-queue` | `crates/codegen/xai-prompt-queue` |
| `xai-proto-build` | `markd-ai-proto-build` | `crates/build/xai-proto-build` |
| `xai-sqlite-journal` | `markd-ai-sqlite-journal` | `crates/codegen/xai-sqlite-journal` |
| `xai-system-power` | `markd-ai-system-power` | `crates/codegen/xai-system-power` |
| `xai-token-estimation` | `markd-ai-token-estimation` | `crates/codegen/xai-token-estimation` |
| `xai-tool-protocol` | `markd-ai-tool-protocol` | `crates/common/xai-tool-protocol` |
| `xai-tool-runtime` | `markd-ai-tool-runtime` | `crates/common/xai-tool-runtime` |
| `xai-tool-types` | `markd-ai-tool-types` | `crates/common/xai-tool-types` |
| `xai-tracing` | `markd-ai-tracing` | `crates/common/xai-tracing` |
| `xai-tracing-macros` | `markd-ai-tracing-macros` | `crates/codegen/xai-tracing-macros` |
| `xai-tty-utils` | `markd-ai-tty-utils` | `crates/codegen/xai-tty-utils` |
| `xai-workflow` | `markd-ai-workflow` | `crates/codegen/xai-workflow` |
| （新增） | `markd-ai-agent-bin`（`[[bin]] name = "markd-agent"`） | `crates/codegen/markd-ai-agent-bin` |

### 5.5 验收标准（P1.5）

1. §5.4 映射 82/82 生效；`cargo metadata --no-deps` 所有内部包名以 `markd-ai-` 开头（唯一例外是第三方 `agent-client-protocol`）。
2. 仓库内 crate 引用形态的 `xai-grok-` / `xai_` 为 0；剩余字符串命中全部有归类记录。
3. `cargo check --workspace` 通过；`markd-ai-sampler` / `markd-ai-sampling-types` 测试通过；`markd-agent` ACP 冒烟通过。
4. 该提交为**纯改名 diff**（仅包含包名 / 路径 / 标识符 / 必要的字符串归类修正），不混入任何行为改动，可整体回退。

---

## 6. 模型层改造方案（核心）

### 6.1 目标协议矩阵

| 我们对外称的协议 | 代码里的 `api_backend` | 默认 `auth_scheme` | 默认必需头 | 推理路径 | 状态 |
| --- | --- | --- | --- | --- | --- |
| `openai-chat` | `chat_completions` | `bearer` | `Authorization: Bearer <key>` | `{base_url}/chat/completions` | ✅ 已有 |
| `openai-responses` | `responses` | `bearer` | 同上 | `{base_url}/responses` | ✅ 已有 |
| `anthropic-messages` | `messages` | `x_api_key`（**需修正，见 5.4**） | `x-api-key: <key>` + `anthropic-version: 2023-06-01` | `{base_url}/messages` | ⚠️ 补 3 处细节 |

> 说明：`base_url` 按 OpenAI 习惯写到 `/v1`（如 `https://api.openai.com/v1`）；`EndpointTemplate` 会在其后拼 `/chat/completions` 等（`xai-grok-sampler/src/client.rs:367,411`）。Anthropic 填 `https://api.anthropic.com/v1` 即得到 `…/v1/messages`；若用户填了以 `/messages` 结尾的完整地址，需要做一次容错归一（见 5.4）。

### 6.2 用户配置面（收敛后）

沿用仓库已有的 `[model_providers.<id>]` + `[model.<id>]` 结构（`resolve_model_list` 无需重写），只做**两个增量**：

1. `[model_providers.<id>]` 新增 `protocol` 字段（`openai-chat | openai-responses | anthropic-messages`），解析时展开为 `api_backend` + `auth_scheme` + 默认头；显式写的 `api_backend` / `auth_scheme` / `extra_headers` 优先。
2. `ModelProviderConfig` 增加 `auth_scheme: Option<AuthScheme>` 与 `thinking_budget: Option<u32>`（Anthropic thinking 预算，可选），由 provider 继承给模型。
3. provider / 模型条目新增 `web_search` 能力声明（`responses-hosted | anthropic-hosted | chat-options | gateway-raw | none`），随 `protocol` 预设展开、可覆盖；联网搜索总开关与搜索专用 Provider 见 §6.7。

最终形态的 `config.toml`（保存在 Markd 管理的目录，如 `~/Library/Application Support/…/markd/agent/config.toml` / `~/.markd/agent/config.toml`）：

```toml
# ── Provider 预设：三种协议 ──────────────────────────────
[model_providers.openai]
protocol = "openai-responses"            # 也可 "openai-chat"
base_url = "https://api.openai.com/v1"
env_key = "OPENAI_API_KEY"               # 由 Markd 拉起时通过 env 注入；也可直接 api_key = "sk-…"

[model_providers.anthropic]
protocol = "anthropic-messages"
base_url = "https://api.anthropic.com/v1"
env_key = "ANTHROPIC_API_KEY"

[model_providers.compat]                 # 任意 OpenAI 兼容：DeepSeek / 通义 / OpenRouter / Ollama / vLLM …
protocol = "openai-chat"
base_url = "https://api.deepseek.com/v1"
env_key = "MARKD_AI_COMPAT_KEY"

# ── 模型条目 ────────────────────────────────────────────
[model."gpt-5.2"]
model_provider = "openai"
model = "gpt-5.2"
name = "GPT-5.2"
context_window = 400000
max_completion_tokens = 32768

[model."claude-sonnet-4.6"]
model_provider = "anthropic"
model = "claude-sonnet-4-6"
name = "Claude Sonnet 4.6"
context_window = 200000
max_completion_tokens = 16384

[model."deepseek-chat"]
model_provider = "compat"
model = "deepseek-chat"
name = "DeepSeek V3"
context_window = 128000

# ── 全局 ────────────────────────────────────────────────
[models]
default = "claude-sonnet-4.6"
# 不再内置任何 xAI 模型；辅助模型（会话标题、图片描述等）不配则统一回落到 default
```

补充规则：

- **没有内置默认模型**。`default_models.json` 不再作为用户可见列表（保留文件但清空内容或仅在单元测试里用）；`resolve_model_list` 只产出用户配置的条目。
- `[model.X]` 里不再允许省略 `model_provider`/`base_url`：两者都没有的条目在解析时报错提示（避免悄悄打 xAI）。
- 保留 `extra_headers`、`query_params`、`env_http_headers`（企业网关场景）。
- `context_window` 必填（缺省 200 000 并在启动日志告警，与原行为一致）。

### 6.3 认证与凭据：从「xAI 账户体系」到「单一 API Key」

现状：ACP `initialize` 通过 `build_auth_methods` 下发 `grok.com`（OAuth）/`oidc`/`xai.api_key` 等登录方式；`AuthManager` 负责 token 落盘、刷新、系统唤醒监听；`resolve_credentials` 的兜底是 session token 与 `XAI_API_KEY`。

改造（**收敛在 3 个汇点，不动 663 处调用点**）：

1. **`agent/auth_method.rs::build_auth_methods`**：只保留一个静态方法（id 叫 `api_key`，名称「API Key」，不提供登录 URL、不需要 `authenticate` 交互）。若不需要向客户端暴露登录流程，也可直接返回空 `auth_methods` —— Markd 侧只要有 key 就跳过认证。**建议返回单一 `api_key` 方法**，兼容那些「必须选一个 auth method」的 ACP 客户端。
2. **`xai-grok-login` 壳化**：保留 crate 与 `AuthManager` 类型签名（`current()` 恒为 `None`、`start_proactive_refresh` 空实现、`start_system_power_listener` 空实现、不读写 `~/.grok` 下的凭据文件、不发任何 auth 网络请求）。`read_xai_api_key_env` / `XAI_API_KEY` 相关常量不再被解析（返回 Err/None）。
3. **`resolve_credentials`**（`shell/src/agent/config.rs:4290` 附近）：优先级改为
   `模型 api_key` → `模型 env_key` → `provider api_key` → `provider env_key` → `None（报错：未配置 API Key）`。
   删除 `session_key` 参数、`AuthType::SessionToken` 分支、`enforce_disable_api_key_auth` 调用；保留 `auth_provider`（本地命令换取令牌，企业场景有用，且不联网到 xAI）。
   同时删除 `resolve_boot_startup_settings` 里对 `auth_manager` 的依赖与 `start_proactive_refresh`。

密钥的存放与传递（与 Markd 现有凭据方案对齐）：

- **唯一真源在 Markd**：设置页输入 Key → 存入 Markd 凭据库（`markd-auth` 的加密文件方案，macOS 上不调 `security` CLI、不弹钥匙串）。
- Markd 拉起 `markd-agent` 时把当前启用 provider 的 Key 以环境变量注入（按 provider 的 `env_key` 名；兼容网关统一用 `MARKD_AI_COMPAT_KEY`）。`config.toml` 里**不写明文 key**，只写 `env_key`。
- 也支持用户在 `config.toml` 手写 `api_key`（高级用户/CLI 独立运行），两者并存、后者优先。
- 日志与报错脱敏：`SamplingClient` 已有尾段片段比对（`sent_fragment_from_headers`），确认新错误文案不回显密钥；启动参数不打印 env。

### 6.4 三种协议必须补齐/验证的细节（代码审计结论）

**Anthropic Messages（缺口最大）**

| 项 | 现状 | 改造 |
| --- | --- | --- |
| 版本头 | 全仓库没有 `anthropic-version` | `protocol = "anthropic-messages"` 时默认注入 `anthropic-version: 2023-06-01`（可被 `extra_headers` 覆盖） |
| 鉴权头 | `AuthScheme` 默认 `Bearer` → 会发 `Authorization: Bearer sk-ant-…`，真 Anthropic 需要 `x-api-key` | 协议预设展开为 `auth_scheme = x_api_key`；`extra_headers` 里若用户自己写了 `x-api-key` 则以用户为准 |
| `max_tokens` | `build_messages_request` 用 `max_output_tokens.unwrap_or(0)`；Anthropic 要求 `max_tokens ≥ 1` 且必填 | Anthropic 协议下强制取 `max_completion_tokens`，未配置则默认 `8192`（可调）并写回请求；为 0 时拒绝发送 |
| URL 拼接 | `EndpointTemplate` 统一 `{base}/messages` | 若用户填写的 `base_url` 已以 `/messages` 结尾，归一化去掉重复段；若未带 `/v1`（如 `https://api.anthropic.com`），自动补 `/v1`（仅该协议） |
| `thinking` | 已有 `ThinkingConfig` 与 `redacted_thinking` 解析 | 新协议预设默认不发 thinking（`thinking = None`）；用户显式开启时提供 `thinking_budget`（见 5.2） |
| 缓存断点 | `apply_cache_breakpoints` 已按系统块/最近两轮打 `cache_control: ephemeral`，最多 4 个 | 保留；若网关不支持可加 `protocol` 变体/配置 `cache_control = false` |
| `stop_reason` / usage 映射 | 已有 `stream/messages.rs`（`stop_sequence`、`max_tokens`、`tool_use`） | 仅补集成测试 |
| 图片 / PDF / 文档块 | base64 image 已有；document 无 | 本期不做 |
| SSE 解析 | `stream/messages.rs` 已处理 `Ping`、心跳与 `Error` | 保留，补真接口回放夹层（fixture）测试 |

**OpenAI 两种协议（基本齐全，做兼容性兜底）**

- `api_backend = chat_completions`：任意 `/v1/chat/completions` 兼容网关；`extra_headers` / `query_params` 保留。
- `api_backend = responses`：`reasoning.effort`、`prompt_cache_key` 等已有；注意第三方网关多为 chat 形态，`protocol` 默认值明确为 `openai-chat`，`responses` 仅在 OpenAI 官方或确认支持的网关使用。
- 去掉的 xAI 专属头：`x-compactions-remaining`、`x-compaction-at`（模型字段留空即不发送）、`deployment_id_from_key`；`xai-grok-login::attribution` 的打点回调置空（不删除类型，只给空实现）。
- 模型族：新配置的模型 `model_family = None`，走通用分支（工具调用 mint 等按通用协议）。

**重试与错误**

- 保留 sampler 的限流退避、重试上限、chunk 空闲超时（`inference_idle_timeout_secs`）。
- 把「401/403 → 检测 Key」「404 → 检测 base_url/模型名」「429/5xx → 重试」做成清晰的错误码映射，并作为「测试连接」API 的输出（见 §6.8）。
- 不因为 xAI 401 去触发重新登录流程（删除 auth_retry / reauth 分支）。

### 6.5 模型目录、默认值与辅助模型

- **默认模型**：`[models].default`（Markd 设置页写入）；未设置时取第一个可用模型。启动校验：没有任何可用模型时，ACP `initialize` 仍成功但 `model_state` 为空，`session/prompt` 返回可读错误（"未配置模型，请在 Markd 设置 → 智能体 → MarkdAI 中配置 Provider"）。
- **删除远程目录**：`prefetch_models`（`GROK_MODELS_BASE_URL` / `GROK_MODELS_LIST_URL` / `/v1/models`）整条路径删除，`resolve_model_list(cfg, None)` 只吃本地配置。
- **辅助模型统一回落**：`xai-grok-shell/src/config/mod.rs` 中 `web_search` / `session_summary` / `image_description` / `goal_*` 等，未显式配置时一律用默认模型（不再用 `xai-grok-models::default_*_model()` 的 xAI slug）。
- **`web_search`**：不再默认关闭，改为按 §6.7 的 `[web_search] mode = "auto"` 运行；`model_web_search` 不再指向 xAI slug（取 `[web_search.tool]` 或当前默认模型），仅当主模型能力不支持 hosted 且未配置工具搜索 Provider 时才自动关闭。
- **`session_summary` / `image_description`**：走同一套采样层（对话式调用），无协议差异，保留。
- **`xai-grok-models`**：保留 crate（被 20+ 子模块引用），把 `default_models.json` 精简为空表，仅保留类型与 `default_model()` 返回 `None`/空串的处理；相关单元测试改为「配置驱动」。
- **默认 `agent_type`**：`"grok-build-plan"` 字符串保留（它只是内部 persona 路由 id，对模型不可见；若要彻底改名，全局替换即可，不影响逻辑）。

### 6.6 品牌与人设

- `xai-grok-agent/templates/prompt.md` 首句：`You are ${{ system_prompt_label }} released by xAI.` → `You are Markd AI, …`（或 `${{ system_prompt_label }}` 默认值 `Markd AI`）。
- `subagent_prompt.md`、`apply_patch_prompt.md`、goal_* 模板一起扫一遍 `grok` / `xAI` 字样（只改面向模型/用户的文案；crate 名已随 §5 统一改过，这里不再动标识符与线协议字段）。
- `system_prompt_label` 默认值由 `ModelInfo::system_prompt_label.unwrap_or(...)` 决定 → 设为 `"Markd AI"`。
- `GROK_HOME`：不改环境变量名（代码里引用太多），但 **Markd 启动时固定传 `GROK_HOME=<Markd 数据目录>/agent`**，使会话、日志、memory、配置全部落在 Markd 自己目录下，不碰 `~/.grok`。若用户机器上原来装过 grok，也不会串数据。
- 工具报错/提示文案里的 `grok` 产品名：低优先级，随 P4 清理。

### 6.7 Provider 原生联网搜索（web_search）

> **定位：必做项（G6），不是可选项。** 要求是使用**模型供应商原生的（服务端托管）联网搜索工具**：由模型服务商在服务端执行搜索并把结果交回模型（OpenAI `web_search`、Anthropic `web_search_20250305` 等），而不是本地爬虫或第三方搜索 SDK。原仓库已有的「函数工具 + 独立搜索请求」链路保留并改造，作为不支持 hosted 的模型/网关的兜底。

#### 6.7.1 现状：仓库里已有两条搜索链路

| 链路 | 代码位置 | 工作方式 | xAI 绑定点 |
| --- | --- | --- | --- |
| **A. 服务端托管工具（hosted）** | `sampling-types/src/conversation.rs:496` `HostedTool::WebSearch { options }`；`sampler/src/client.rs:168-171 / 2023 / 2060`（`extra_tool_entries` + `splice_extra_tool_entries` 把原始 JSON `{"type":"web_search"}` 拼进 Responses 请求的 `tools`）；`sampler/src/stream/responses.rs:497-537`（`ResponseWebSearchCallInProgress` → `SamplingEvent::BackendToolCallStarted`，`ResponseOutputItemDone(WebSearchCall)` → `BackendToolCallCompleted`）；`shell/src/session/acp_session_impl/tool_dispatch.rs:96 / 402`（转 ACP tool call）；`acp_session_impl/sampler_turn.rs:362-380`（`hosted_tools_for_turn`）；`shell/src/agent/config.rs:4649-4662`（`supports_backend_search` + 仅 xAI 信任路由才发 `no_inline_citations`） | 主对话请求携带 web_search 工具，模型在服务端自行搜索、翻页并给出引用；流式事件回传 `web_search_call` 结果，文本带 `url_citation` 注解 | `WebSearchOptions.excluded_domains` 是 xAI 扩展；`supports_backend_search` 被 `is_trusted_route` 限定到 xAI 路由；`no_inline_citations` 是 xAI 扩展 include；兄弟工具 `x_search` 为 xAI 专有 |
| **B. 客户端函数工具 `web_search`（tool）** | `tools/src/implementations/web_search/{tool,client,types}.rs`；`tools/src/registry/types.rs:1118-1124`（把 `WebSearchClient` 注入 Resources）；`shell/src/session/acp_session_impl/spawn.rs:537-567`（构造 `WebSearchConfig::Enabled`）；`shell/src/tools/config.rs:183-199`（`web_search_sampling_config`，默认模型取 `default_web_search_model()`）；`shell/src/agent/mvp_agent/agent_ops.rs:2255-2300`（`prepare_web_search_sampling_config`，`disable_web_search` kill-switch） | 模型调用本地函数工具 `web_search(query, allowed_domains)`；实现里**再发一次独立请求**（`WebSearchClient` 手写 Responses 请求体、`tools:[WebSearch]`、Bearer 鉴权），把结果规整成 `WebSearchOutput` 返回给模型 | 默认模型是 xAI slug；写死 Responses 协议 + `Authorization: Bearer`（不支持 `x-api-key`）；域名过滤来自 `[toolset.web_search]` |

改造方向：**让 A 在三种协议上原生工作；把 B 改成协议无关的兜底搜索通道**。

#### 6.7.2 协议能力矩阵与原生接入方式

每个 provider / 模型条目新增能力声明 `web_search`（由协议预设自动填默认值，可覆盖）：

| 协议 | `web_search` 取值（默认） | 请求侧 | 响应 / 流式解析 | 说明 |
| --- | --- | --- | --- | --- |
| **OpenAI Responses** | `responses-hosted`（OpenAI 官方 + `protocol = openai-responses` 的默认） | `tools` 数组追加 `{"type":"web_search"}`；域名白名单用 `{"filters":{"allowed_domains":[...]}}`（只发 `allowed_domains`；`excluded_domains` 仅在网关声明支持该扩展时发，默认不发）；`include: ["no_inline_citations"]` 改由 provider 级开关 `inline_citation_policy` 控制（**默认关**，不再按 xAI 路由判断） | 已有 `web_search_call` 生命周期（`ResponseWebSearchCallInProgress/Searching/Completed`、`ResponseOutputItemDone(WebSearchCall)`）；补齐输出文本 `annotations` 中 `url_citation {start_index, end_index, url, title}` 的解析并回传引用 | 去掉 `is_trusted_route` 限制；`extra_response_includes` 不再自动注入 xAI 扩展 |
| **Anthropic Messages** | `anthropic-hosted`（Anthropic 官方默认） | `tools` 数组追加服务端工具 `{"type":"web_search_20250305","name":"web_search","max_uses":<N>,"allowed_domains":[...],"blocked_domains":[...],"user_location":{...}}`（日期版本号随预设，允许 `web_search_tool_version` 覆盖为供应商支持的新版本）；`max_uses` 可配（默认 5）；必须同时带 `anthropic-version` 头（§6.4） | **缺口，需新增**：`stream/messages.rs` 的 `BlockType` 目前只有 Text / Thinking / ToolUse / RedactedThinking；需新增 `server_tool_use`（`id / name / input.query`）与 `web_search_tool_result`（`tool_use_id / content`：`web_search_result[]` 或 error 对象）两类内容块，以及文本块上的 `citations[]`（含流式 `citations_delta`）；映射到 `BackendToolCallStarted/Completed` 并产出 `Citation` 列表 | **多轮回传约束**：Anthropic 要求下一轮请求把上一轮 assistant 的 `server_tool_use` 与 `web_search_tool_result` 块**原样回传**（含 `encrypted_content`），不能只截 text / tool_use，见 §6.7.3 |
| **OpenAI Chat Completions** | 默认 `none`；可选 `chat-options`（OpenAI 官方搜索模型）／`gateway-raw`（自定义网关原始工具 JSON） | `chat-options`：请求体追加 `web_search_options`（`search_context_size` 可选）；`gateway-raw`：由配置项 `web_search_tool_json` 提供工具条目原样拼进 `tools`（不同网关形态不一，不写死） | `chat-options`：流式 `delta.annotations` / 最终 `message.annotations` 中的 `url_citation`；`gateway-raw`：按网关返回的 tool_calls / 注解透传 | 默认不发，避免对不认识字段的网关报 400；这类模型优先走工具模式（§6.7.4） |

统一抽象：`HostedTool::WebSearch` 保留为协议无关的意图，但「序列化成哪种协议的什么字段」下沉到各自协议的请求构造器（responses / messages / chat），不再只有 Responses 的 raw JSON splice；`extra_tool_entries` 机制保留给 `gateway-raw` 与自定义工具。

预设默认速查：

| Provider 预设 | 协议 | `web_search` 默认 |
| --- | --- | --- |
| OpenAI | `openai-responses` | `responses-hosted` |
| OpenAI | `openai-chat` | `chat-options` |
| Anthropic | `anthropic-messages` | `anthropic-hosted` |
| 自定义 / 兼容网关 | 任意 | `none`（用户可手填 `gateway-raw` + `web_search_tool_json`，或走工具模式） |

#### 6.7.3 对话模型与多轮回传（改造重点）

现有 `sampling-types/src/conversation.rs` 的 `ConversationItem` 面向 Responses 设计，已把 `web_search_call` 压缩为 `[backend web_search] …` 文本摘要（`conversation.rs:335`）。两种协议对「历史回放」的要求不同：

- **OpenAI Responses**：`web_search_call` 是 output item，历史里保留调用摘要 + 来源 URL 即可；若个别 `store=false` 网关拒收回放，加 provider 开关 `replay_hosted_tool_calls = false` 自动省略。文本结论里的 `url_citation` 注解在本地转成结构化 `Citation` 挂在消息上（不污染发给模型的文本；UI 渲染引用角标/来源列表）。
- **Anthropic Messages**：
  1. assistant 消息回传顺序必须保持 `thinking`（已有）→ `server_tool_use` → `web_search_tool_result` → `text`；`server_tool_use.id` 与 `web_search_tool_result.tool_use_id` 必须成对，`encrypted_content` 原样保留。
  2. 新增「协议原生块直通」载体：`ConversationItem::HostedWebSearchCall { protocol, raw_call: serde_json::Value（原始 server_tool_use 块）, raw_result: serde_json::Value（原始 web_search_tool_result 块，含 encrypted_content）, query, sources: Vec<Citation> }`。Messages 序列化时把 `raw_call` / `raw_result` 原样写回 assistant content 数组；Responses 序列化时忽略或降级成 `web_search_call` 摘要；Chat 不产生该条目。
  3. token 估算 / 压缩：`encrypted_content` 不参与本地 token 估算但必须保留；`session/compaction.rs` 压缩时把较老的 hosted 调用折叠为「查询 + 来源摘要」文本（保留最近 N 轮原样、更早折叠），并针对两个协议各做一次回放冒烟。
  4. 失败结果（`web_search_tool_result` 为 error，如 `max_uses_exceeded` / `too_many_requests` / `invalid_input` / `unavailable`）映射为 `SamplingEvent::BackendToolCallCompleted { ok: false }` → ACP `Failed`（`tool_dispatch.rs:116, 415` 已有失败分支，无需新造语义）。

#### 6.7.4 工具模式（B）：改造成协议无关的兜底搜索通道

保留「函数工具 `web_search(query, allowed_domains)` + 独立搜索请求」这条链路，但把 `WebSearchClient` 从「写死 Responses + Bearer + xAI 默认模型」改为复用我们自己的采样层：

- 新增 `[web_search.tool]` 配置段：`api_backend`（响应/消息/对话任一协议）、`base_url`、`env_key` / `api_key`、`model`、`max_uses`、`allowed_domains` / `excluded_domains`。**未单独配置时回落到当前默认模型**，前提是该模型声明了 hosted 能力；否则工具模式不可用并在启动日志说明原因。
- `WebSearchClient` 内部构造一次单轮 `SamplingRequest`（只带 `HostedTool::WebSearch`、不带本地工具、`max_output_tokens` 限小），走通用 `SamplingClient`（自动获得 Anthropic 头、重试、SSE 解析），再把返回中的 citations / `web_search_call` sources 规整为 `WebSearchOutput`（title / url / snippet）。这样 Anthropic、Responses、`chat-options` 模型都能作为搜索后端。
- 模型侧工具定义（`WebSearchInput { query, allowed_domains }`）与权限规则里对 `web_search` 的识别（`xai-grok-permission-rules`）保持不变；配置里的 allow/block 列表仍是权威覆盖（沿用 `client.rs::resolve_filters` 现有逻辑：模型自选的 `allowed_domains` 不能绕过配置）。
- 走 B 的场景：主模型 `web_search = none`（如 DeepSeek 等多数兼容网关）但用户配置了搜索 Provider；用户显式选择「工具模式」（希望搜索与主模型分开计费/分开供应商）；hosted 调用被网关 400 拒绝后的自动降级。

#### 6.7.5 开关、配置与门控（替换哪些闸门）

新增统一配置（Markd 设置页写入，用户也可手改 `config.toml`）：

```toml
[web_search]
mode = "auto"                  # auto | hosted | tool | off，默认 auto
max_uses = 5                   # 单轮搜索次数上限（Anthropic 原生支持；其它协议作提示/截断）
allowed_domains = []           # 与 excluded_domains 互斥
excluded_domains = []
search_context_size = "medium" # chat-options / responses 可选

[web_search.tool]              # 仅 mode = tool，或 auto 降级时使用；不填则回落默认模型
api_backend = "anthropic-messages"
base_url = "https://api.anthropic.com"
env_key = "ANTHROPIC_API_KEY"
model = "claude-sonnet-4-5"
```

门控收敛点（替换现有 xAI 逻辑）：

- `agent/config.rs::response_include_extensions`：不再用 `is_trusted_route` 判断；改为读 provider 的 `inline_citation_policy`（默认 `none`）。
- `supports_backend_search` 字段保留但语义改为「该模型支持原生 hosted 搜索」，由 §6.7.2 的 `web_search` 能力声明推导；`resolve_model_list` 合并规则不动。
- `acp_session_impl/spawn.rs:537-567`：`WebSearchConfig::Enabled` 的构造改读 `[web_search]`；`disable_web_search` kill-switch 保留（等价 `mode = off`）；删掉对 `default_web_search_model()` 的回落。
- `tools/config.rs::web_search_sampling_config`：默认模型不再取 xAI slug，取 `[web_search.tool].model` 或当前默认模型。
- `sampler_turn.rs::hosted_tools_for_turn`：`auto` 模式下「主模型能力支持 → 注入 hosted 工具；否则有工具配置 → 只暴露函数工具；都没有 → 不注入并记一条 debug 日志」。
- 会话内可切换：ACP `set_session_config_option` 暴露 `webSearch` 选项（`on` / `off`），Markd 对话工具条与设置页可热切换；`session/new` 继承配置默认值。
- **降级重试**：hosted 请求因工具不被识别返回 400（错误体涉及 `tool` / `web_search` 且属协议校验失败）时，`auto` 模式自动剥离 hosted 工具重发一次，并在本次会话内缓存「该模型不支持 hosted 搜索」；UI 提示「当前模型不支持原生联网搜索，已切换为工具模式 / 已禁用」。`hosted` / `tool` 显式模式下不自动切换，直接报错并给出解决提示。

#### 6.7.6 引用来源的承载与 Markd 侧呈现

- 结构化引用统一类型：`Citation { url, title, start_index?, end_index?, cited_text?, snippet? }`，随 assistant 消息经 ACP `session/update` 下发；ACP 标准无 citations 字段，放 `_meta` 扩展（不破坏协议）。
- `MarkdAI` 标签页：
  - 回答正文中引用处显示编号角标（OpenAI 用 `start_index/end_index` 定位，Anthropic 用 `cited_text` 匹配定位；定位失败则只在消息底部展示来源列表）。
  - 每次搜索渲染为可折叠卡片「联网搜索 · N 个来源」，展开显示 query 与来源域名；流式期间用现有 `BackendToolCallStarted` 显示「正在搜索…」状态。
  - 来源链接点击走 Markd 现有外链打开逻辑；链接不进 Markdown 正文污染模型文本。
- 设置页「智能体 → MarkdAI」新增「联网搜索」小组：总开关（默认开，`auto`）、模式下拉（自动 / 原生服务端 / 工具模式 / 关闭）、单轮最大搜索次数、域名限制（可选）、工具模式搜索 Provider（可选，留空回落默认模型）。

#### 6.7.7 隐私与成本提示

- hosted 模式下搜索由模型提供商在服务端执行：查询词与模型输入一样发送给同一 provider；设置页文案注明「联网搜索由所选模型提供商执行，将按该 provider 计费」。
- 工具模式会额外产生一次搜索侧请求（按搜索 Provider 计费），UI 显示搜索 Provider 与模型名。
- 域名 allow / block 互斥且配置为权威（沿用 `WebSearchOptions::validate` 的互斥校验）；单次工具调用参数受协议上限约束，会话级 `max_uses` 不受此限。

#### 6.7.8 联网搜索验收（P2.5）

- 三协议 mock（wiremock）：Responses 请求体含 `{"type":"web_search"}`、Anthropic 请求体含 `{"type":"web_search_20250305",...}` 且带 `anthropic-version`、Chat 请求体含 `web_search_options`；SSE 回放断言产出 `BackendToolCallStarted/Completed` 与 `Citation` 列表。
- Anthropic 多轮回放 fixture：第二轮请求体里 `server_tool_use` 与 `web_search_tool_result` 原样出现且顺序正确（含 `encrypted_content`）。
- 工具模式：主模型 `web_search = none` + 搜索 Provider 分别为 Anthropic 与 Responses，各跑一轮断言 `web_search` 函数工具被调用且结果含来源 URL。
- 降级：mock 返回 400 unknown tool，断言 `auto` 模式只自动剥离重发一次并缓存降级结果；显式 `hosted` 模式直接报可读错误。
- 真实 API 冒烟：OpenAI（Responses）与 Anthropic（Messages）各完成一次带联网搜索的回答，`MarkdAI` 页能看到来源链接与折叠搜索卡片。
- 关闭开关（`mode = off` / 会话内关闭）后请求体不出现任何 `web_search` / `web_search_options` 相关字段。

---

### 6.8 「测试连接」与设置页交互（Markd 侧）

Markd 设置页（「智能体」分组下的 `MarkdAI` 子页）字段：

| 分组 | 字段 |
| --- | --- |
| Provider | 预设下拉：OpenAI / Anthropic / 自定义（OpenAI 兼容）；协议（随预设自动选，可改）；Base URL；API Key（密文输入 + 粘贴）；模型名；上下文窗口；最大输出 tokens；（高级）额外请求头、temperature/top_p |
| 模型目录 | 多个已保存模型条目列表、默认模型、增删改 |
| 测试 | 「测试连接」按钮：Markd 侧直接按协议发一个最小请求（Anthropic：`POST /v1/messages` 带 `max_tokens=1` + `anthropic-version`；OpenAI：`GET /models` 或 `POST /chat/completions` `max_tokens=1`），展示 HTTP 状态与错误体摘要；不经过 agent 进程 |
| 生效 | 保存后写 `config.toml`（无明文 Key）+ 下一轮 `session/prompt` 生效；新会话天然生效 |

### 6.9 模型层验收（P2）

- 单元测试：`protocol` 展开（3 协议 → `api_backend/auth_scheme/headers`）；Anthropic 请求体断言（`max_tokens`、`anthropic-version`、`x-api-key`、无 `Authorization`）；`resolve_credentials` 新优先级；`resolve_model_list` 无 xAI 默认条目。
- 集成测试：对本地 mock server（`wiremock`/`httpmock`，仓库测试已大量使用）回放三协议 SSE，断言 `SamplingEvent` 序列（text、thinking、tool_call、usage、done、error）。
- 真实 API 冒烟（手动/CI 可选）：OpenAI、Anthropic、至少一个 OpenAI 兼容网关（如 DeepSeek）各完成一次「读文件 → 改文件」的工具调用。
- 断网/无 Key 启动：进程正常启动、ACP 可握手，不发起任何 xAI 域名请求（用 `tcpdump`/日志断言）。

---

## 7. 与 Markd 的集成设计

### 7.1 MarkdAI 内置智能体描述符

在 Markd 的 ACP 智能体列表里新增一个**内置（不可删除/不可改命令）**条目：

```jsonc
{
  "id": "markd-ai",
  "name": "MarkdAI",
  "command": "<app_bundle>/Resources/agent/markd-agent",   // Windows/Linux 同等映射
  "args": [],                                              // 默认 ACP stdio
  "env": { "GROK_HOME": "<app_data>/markd/agent" },
  "cwd": "<当前工作区目录>",
  "builtin": true
}
```

- 与外部智能体（opencode / CodeBuddy 等）共用 `markd-acp` 客户端与事件映射（`session/update` → 流式文本 / 工具调用卡片 / diff / 计费事件），不需要另写协议层。
- 模型选择器：解析 `initialize` 返回的 `_meta.modelState`（`availableModels` / `currentModelId`），切换时发 `session/set_model`。
- 权限：工具执行前 agent 发 `session/request_permission`，MarkdAI 页渲染审批条（允许一次 / 始终允许 / 拒绝），「始终允许」写回 agent 的权限规则（`xai-grok-permission-rules` 已支持持久化）。
- 取消：MarkdAI 页「停止」→ `session/cancel`。
- 新建/切换会话：`session/new`（每个 Markd 工作区/对话一个 ACP session）；历史会话可选用 `session/list` + `session/load`（一期可不做历史列表 UI）。

### 7.2 目录与数据

| 内容 | 位置 | 说明 |
| --- | --- | --- |
| `markd-agent` 二进制 | 打进 Markd 安装包资源目录（macOS `.app/Contents/Resources/agent/` 等） | 随 Markd 发布，用户无感 |
| `GROK_HOME` | `<Markd 数据目录>/agent` | `config.toml`、sessions、logs、memory、plugin cache 都在这里 |
| `config.toml` | `$GROK_HOME/config.toml` | 由 Markd 设置页读写（TOML 局部写）；**不含明文 Key** |
| API Key | Markd 凭据库 + 启动时 env 注入 | 见 §6.3 |
| 工作区 | `session/new` 的 `cwd` = Markd 当前打开的工作区 | 工具读写都发生在这里；现有 workspace 抽象负责快照/回滚/审批 |

### 7.3 Markd 侧代码落点（提醒）

- `crates/markd-ui/src/app/markd_ai.rs`：占位页 → 会话界面（可拆分为 `app/markd_ai/` 目录：会话列表、消息流、工具卡片、审批条、模型选择）。
- `crates/markd-acp` / `markd-ui-acp`：新增内置智能体预设；进程启动时注入 `GROK_HOME` 与 Key 环境变量。
- 设置页（`markd-ui-settings`）：「智能体」分组下新增 `MarkdAI` 子页（Provider / Key / 测试连接），与现有续写三通道设置风格一致。
- `markd_ai_view` 里不要写成嵌入终端——只做结构化渲染（Markdown、代码块、diff、工具卡片），与 Markd 正文渲染能力复用。

### 7.4 协议版本核对（首批联调必做）

- `grok-build-main` 使用 `agent-client-protocol = 0.10.4`；Markd 使用 `agent-client-protocol = 3.1.0`（`crates/markd-acp/Cargo.toml`）。
- 两边是 JSON-RPC 线协议通信，互不依赖对方的 Rust 类型，但需要在联调第一步核对：`initialize` 的 `protocolVersion`、能力声明（`promptCapabilities` / `mcpCapabilities` 等）与 `_meta` 字段、`session/update` 的具体变体命名（agent 侧可能输出 Markd 客户端尚未识别的变体，需要容错与映射表）。若有差异，优先在 Markd 客户端做兼容解析，而不是改 agent 协议。

---

## 8. 实施路线图（阶段 / 任务 / 验收 / 估算）

> 阶段顺序：P0 → P1（删 TUI）→ **P1.5（全量改名，§5）** → P2（模型层）→ **P2.5（Provider 原生联网搜索，§6.7）** → P3（Markd 联调）→ P4（清理加固）。P1.5 之后 crate 名一律以 `markd-ai-*` 为准；下文及前文出现的旧名按 §5.4 对照。

### Phase 0：基线与合规（1–2 人日）

- [ ] 在改造仓库打基线 tag / 分支；确认 `cargo check -p xai-grok-shell` 可在本机通过（Rust 1.94 toolchain）。
- [ ] 记录本机 `cargo test -p xai-grok-sampler`、`-p xai-grok-sampling-types`、`-p xai-grok-shell` 的基线结果（哪些测试本来就过/不过）。
- [ ] 保留 `LICENSE`、`THIRD-PARTY-NOTICES`；新增 `NOTICE`/变更说明（Apache-2.0 §4(b)）。
- [ ] 定名：新二进制 `markd-agent`；新 bin crate 包名/目录 `markd-ai-agent-bin` / `crates/codegen/markd-ai-agent-bin`；同时把 §5.4 映射表固化为 `docs/crate_rename_map.tsv`。

**验收**：基线测试报告存档；目录就绪。

### Phase 1：剥离富文本终端（2–4 人日）

- [ ] 从根 `Cargo.toml` 的 `members` 移除 §4.1 的 19 个 crate，删除目录。
- [ ] 新建 `markd-ai-agent-bin`（bin `markd-agent`），从 `xai-grok-pager-bin/src/main.rs` 抢救 §4.3 的启动代码；删掉 pager-bin。
- [ ] 处理编译连带问题（预计集中在 `xai-grok-shell` 的 `#[cfg(feature)]` 或可选依赖引用、测试辅助）。
- [ ] `cargo tree` 校验无 TUI 依赖；对 mock OpenAI 跑通 ACP 握手 + 一轮对话。

**验收**：§4.5 三条。

### Phase 1.5：内部 crate 全量改名 `markd-ai-*`（1–2 人日）

> 独立机械提交：在 P1 之后、P2 之前完成，期间不混入行为改动（详见 §5）。

- [ ] 生成并提交 `docs/crate_rename_map.tsv`（82 个保留 crate + 新入口，见 §5.4）。
- [ ] 跑改名脚本：对保留闭包做 kebab / snake 两种 crate 名形态替换（长名优先，不碰裸 `xai`）。
- [ ] `git mv` 重命名全部 crate 目录（`crates/codegen|common|build`、`prod/mc` 分组不变）；更新根 `Cargo.toml` 的 `members` 与 `[workspace.dependencies]` 的 key / `path`。
- [ ] 刷新 `Cargo.lock`；修编译残余（`build.rs` 拼接路径、feature 字符串、`include_str!` 跨 crate 路径、测试命令字符串）。
- [ ] 审计：`cargo metadata --no-deps` 包名全为 `markd-ai-*`（第三方白名单除外）；`grep -rnE "\bxai[-_](grok[-_])?"` 剩余命中逐条归类（§5.2）。
- [ ] 回归：`cargo check --workspace`；`markd-ai-sampler` / `markd-ai-sampling-types` 测试；`markd-agent` 对 mock LLM 的 ACP 会话冒烟。

**验收**：§5.5 四条全部满足；本次提交为纯改名 diff，可整体回退。

### Phase 2：模型层去 xAI 化 + 通用 API Key（3–6 人日）

- [ ] `model_providers` 增加 `protocol` / `auth_scheme` / `thinking_budget`，解析展开并向下继承。
- [ ] Anthropic 补齐：`anthropic-version`、`x-api-key`（协议默认）、`max_tokens` 规则、URL 归一。
- [ ] `resolve_credentials` 新优先级；删除 session token / `XAI_API_KEY` 回落 / kill switch；`markd-ai-login`（原 `xai-grok-login`）壳化（空 `AuthManager`、无网络、无落盘）。
- [ ] `build_auth_methods` 收敛为单一 `api_key`；删掉 `authenticate` 里的 xAI 登录分支（保留方法本身，空实现即可）。
- [ ] 删启动外联：`prefetch_models`、`remote_settings`、`managed_config` 策略同步、`auto_update`。
- [ ] 模型目录：清空内置 xAI 目录；`[models].default`；辅助模型回落默认模型；`web_search` 相关先保持原样，统一在 Phase 2.5 改造。
- [ ] 提示词/品牌文案（`prompt.md` 等）；`system_prompt_label` 默认 `Markd AI`。
- [ ] 测试：§6.9。

**验收**：三协议 mock 全绿；真实 OpenAI + Anthropic 各跑通一轮带工具调用的会话；启动无任何 xAI 域名出站。

### Phase 2.5：Provider 原生联网搜索（2–4 人日）

> 必做项（G6），设计见 §6.7。在模型层（P2）跑通三协议之后做；P3 联调前需完成 mock 验收，真实 API 冒烟可与 P3 并行。

- [ ] 配置：新增 `[web_search]`（`mode = auto|hosted|tool|off`、`max_uses`、`allowed_domains`/`excluded_domains`、`search_context_size`）与 `[web_search.tool]`；provider / 模型条目新增 `web_search` 能力声明并随预设展开（OpenAI Responses → `responses-hosted`，Anthropic → `anthropic-hosted`，OpenAI Chat → `chat-options`，网关默认 `none`）。
- [ ] `HostedTool::WebSearch` 下沉到协议请求构造器：Responses 拼接 `{"type":"web_search"}`（`filters.allowed_domains` 可选）；Messages 追加 `web_search_20250305` 服务端工具（`max_uses` / 域名 / 版本可配）；Chat 支持 `web_search_options` 与 `gateway-raw` 原始工具 JSON。
- [ ] Responses：补齐输出文本 `annotations.url_citation` 解析 → `Citation`；`response_include_extensions` 去掉 `is_trusted_route` 限制，`no_inline_citations` 改为 provider 开关（默认关）。
- [ ] Messages：`stream/messages.rs` 新增 `server_tool_use` / `web_search_tool_result` 块与 `citations`（含 `citations_delta`）解析；新增 `ConversationItem::HostedWebSearchCall` 原生块直通，保证多轮回传 `server_tool_use` + `web_search_tool_result` 原样有序；`compaction.rs` 折叠老 hosted 调用。
- [ ] 工具模式：改造 `WebSearchClient` 复用通用 `SamplingClient`（三协议皆可作搜索后端），`[web_search.tool]` 未配置时回落默认模型；保留 `allowed_domains` 权威覆盖与权限规则；删除 `default_web_search_model()` 回落。
- [ ] 门控：`spawn.rs` 的 `WebSearchConfig` 构造、`tools/config.rs::web_search_sampling_config`、`sampler_turn.rs::hosted_tools_for_turn`、`supports_backend_search` 语义全部改按 §6.7.5；`set_session_config_option` 暴露 `webSearch` 开关；`auto` 模式 400 降级重试并缓存。
- [ ] ACP → Markd 引用通道：`Citation` 随 `session/update` 的 `_meta` 下发；`BackendToolCallStarted/Completed` 的 `web_search` 事件含 query 与来源摘要。
- [ ] 测试：§6.7.8 全部条目（三协议 wiremock、Anthropic 多轮 fixture、工具模式、降级、关闭开关无字段）。

**验收**：§6.7.8 全绿；OpenAI（Responses）与 Anthropic（Messages）真实联网搜索各通一次并能在 `MarkdAI` 页看到来源列表。

### Phase 3：与 Markd 联调（2–4 人日，跨仓库）

- [ ] Markd：内置智能体描述符、`GROK_HOME` 与 Key 环境变量注入。
- [ ] Markd：`MarkdAI` 标签页会话 UI（消息流 / 工具卡片 / 审批 / 停止 / 模型切换）。
- [ ] Markd：设置页 `MarkdAI` 子页（Provider / Key / 测试连接 / 默认模型），写 `config.toml`。
- [ ] 核对 ACP 版本/能力/`session/update` 变体；补容错。
- [ ] 打包：三平台把 `markd-agent` 放进安装包资源目录；签名/公证（macOS）。

**验收**：在 Markd 中打开 `MarkdAI` 标签页，选模型、发一句「把当前文档的标题改成 X」，完成权限审批 → 文件被改 → 可在 Markd 中撤销/查看 diff。

### Phase 4：清理、加固与文档（2–3 人日）

- [ ] 运行时彻底断网化：telemetry / otel / mixpanel / diag-server / feedback / announcements / cloud-config / plugin marketplace 全部默认不发请求（能删的调用删，不能删的置空实现）。
- [ ] `grep -r "api.x.ai\|cli-chat-proxy\|grok.com\|auth.x.ai"` 清点剩余默认值，改为空/本地占位或 Markd 自己的地址。
- [ ] 错误文案、日志脱敏、无 Key 引导文案。
- [ ] 按 §5.2 清单处理剩余 `xai` 字符串（User-Agent、日志 target、文档路径等）；`GROK_HOME` 可加 `MARKD_AI_HOME` 新名（旧名兼容读取一个版本）。
- [ ] 文档：`markd-agent` 运行说明、`config.toml` 参考（含 `[web_search]` 段与三协议能力表）、ACP 方法清单、已知差异（如 xAI 专有 `x_search` 不支持；个别网关不支持 hosted 工具须走工具模式）。
- [ ] CI：`cargo check/test` 选中 crate、release 构建三平台。

**验收**：干净机器上仅凭 Markd + API Key 完成全流程；抓包无第三方打点。

### 工作量汇总

| 阶段 | 估算 | 风险 |
| --- | --- | --- |
| P0 基线 | 1–2 人日 | 低 |
| P1 去 TUI | 2–4 人日 | 中（workspace 成员裁剪带来的编译连带） |
| P1.5 全量改名 | 1–2 人日 | 中（机械替换误伤字符串 / 漏改路径；独立提交可整体回退） |
| P2 模型层 | 3–6 人日 | 中高（Anthropic 真实接口细节、login 663 处引用的壳化） |
| P2.5 联网搜索 | 2–4 人日 | 中（Anthropic 服务端工具块与多轮回传、三协议能力差异） |
| P3 Markd 联调 | 2–4 人日 | 中（ACP 版本差异、UI 工作量） |
| P4 清理加固 | 2–3 人日 | 低–中 |
| **合计** | **13–25 人日** | |

---

## 9. 风险与对策

| # | 风险 | 影响 | 对策 |
| --- | --- | --- | --- |
| R1 | `xai-grok-login` 被 84 个文件引用，壳化时编译牵连广 | P2 延期 | 第一阶段不删 crate，只保留类型与空实现；先让 `AuthManager` 所有方法可空跑，再逐个清调用点；编译错误集中在 `config.rs`/`init`/`acp_agent.rs` |
| R2 | Anthropic 协议细节不止三处（签名 thinking 回传、`tool_result` 顺序、`system` 块格式） | 真实接口 4xx | 以 `stream/messages.rs` 现有单测 + 抓真实 API 响应做 fixture 回放；P0 先跑通一次真实调用暴露问题 |
| R3 | 不同 OpenAI 兼容网关字段容忍度不一（`reasoning_effort`、`stream_options`、`max_completion_tokens` vs `max_tokens`） | 部分网关报错 | 协议预设细分为 `openai-chat`（保守字段）+ 能力开关（`supports_reasoning_effort` 等已有字段）；错误信息回显网关原文 |
| R4 | ACP 两端 SDK 版本差（0.10.4 vs 3.1.0） | 联调失败 | 先跑 `initialize`/`session/new` 实测；差异收敛在 Markd 客户端兼容层；必要时把 grok 侧 `agent-client-protocol` 升版（API 变动大，放最后手段） |
| R5 | 遥测/云端配置 960+ 处引用，无法一次物理删除 | 隐私/断网疑虑 | 运行时统一禁用（不初始化 exporter、不发 HTTPS）；保留代码但用同一开关门控；P4 再按需深入 |
| R6 | 许可证合规（修改第三方 Apache-2.0 代码） | 法律 | 保留 `LICENSE`、`NOTICE`、文件头版权声明；被改动文件加变更说明；对外分发时附带 `THIRD-PARTY-NOTICES` |
| R7 | 编译时间/二进制体积（保留闭包 82 crate / 123 万行） | 开发体验 | 开发用 `cargo check -p markd-agent`；release 用 LTO 配置沿用原 workspace profile；`jedmalloc` 等 pager-bin 专属依赖不迁移 |
| R8 | `GROK_HOME` 数据目录与已有 grok 用户冲突 | 数据串写 | Markd 拉起时强制传独立 `GROK_HOME`；入口在未设置时默认 `~/.markd/agent` |
| R9 | 工具执行权限模型与 Markd 权限/撤销体系不一致 | 体验割裂 | 用 ACP `request_permission` 走 Markd 审批条；文件修改由 agent 工作区完成，Markd 侧只读文件更新事件刷新编辑区 |
| R10 | 全量 crate 改名误伤字符串 / 漏改路径（`build.rs` 拼路径、`include_str!`、feature 引用、proto 服务名、测试命令） | 编译失败或运行期路径错误 | 只按「kebab + snake」两种 crate 名形态精确替换，不碰裸 `xai`；脚本 + 映射表（`docs/crate_rename_map.tsv`）入库；审计 grep + `cargo metadata` 断言 + ACP 冒烟；独立提交可整体回退 |
| R11 | 网关声称兼容但不支持 hosted 联网搜索（Returns 400 unknown tool / 忽略 `web_search_options`）；Anthropic 服务端工具要求多轮原样回传，漏回传会 400 | 联网搜索不可用或对话中断 | `auto` 模式探测 400 自动剥离重发一次并会话内缓存；provider 默认能力表保守（自定义网关 `none`）；工具模式兜底；Anthropic 多轮 fixture 回归 + compaction 后回放冒烟 |
| R12 | 引用定位偏移（OpenAI `start_index/end_index` 按字节还是字符、Anthropic `cited_text` 与渲染文本不完全一致） | 角标错位 | 解析时统一换算到字符边界并在越界时降级为「底部来源列表」；不把引用写进模型可见文本；待真实 API fixture 校准 |

---

## 10. 参考资料（代码位置索引）

| 主题 | 路径 |
| --- | --- |
| workspace 清单 / 依赖版本 | `Cargo.toml` |
| TUI 入口与子命令 | `crates/codegen/xai-grok-pager-bin/src/main.rs`、`crates/codegen/xai-grok-pager/src/app/cli.rs` |
| ACP 服务端实现 | `crates/codegen/xai-grok-shell/src/agent/mvp_agent/acp_agent.rs` |
| ACP stdio 启动 | `crates/codegen/xai-grok-shell/src/agent/app.rs:220`（`run_stdio_agent`） |
| pager 启动胶水 | `crates/codegen/xai-grok-pager/src/agent_runtime.rs`、`agent_command.rs`（pager-bin） |
| 模型配置与解析 | `crates/codegen/xai-grok-shell/src/agent/config.rs`（`ModelEntryConfig` / `ModelInfo` / `resolve_model_list` / `resolve_credentials`）、`src/agent/model_providers.rs` |
| 采样器 | `crates/codegen/xai-grok-sampler/src/client.rs`、`config.rs`、`stream/{chat_completions,responses,messages}.rs` |
| 协议数据类型 | `crates/codegen/xai-grok-sampling-types/src/{types.rs,conversation/*.rs,messages.rs}` |
| 默认模型目录 | `crates/codegen/xai-grok-models/default_models.json`、`src/lib.rs` |
| 认证方法列表 | `crates/codegen/xai-grok-shell/src/agent/auth_method.rs`、`crates/codegen/xai-grok-login/src/manager.rs` |
| 人设提示词 | `crates/codegen/xai-grok-agent/templates/prompt.md` 等 |
| 配置目录 | `crates/codegen/xai-dirs/src/lib.rs`（`GROK_HOME`）、`crates/codegen/xai-grok-shell/src/util/config/` |
| 联网搜索（hosted 链路） | `crates/codegen/xai-grok-sampling-types/src/conversation.rs:496`（`HostedTool`）、`src/tool_overrides.rs:157`（`WebSearchOptions`）、`crates/codegen/xai-grok-sampler/src/client.rs:168-171, 2023, 2060`、`src/stream/responses.rs:497-537`、`crates/codegen/xai-grok-shell/src/session/acp_session_impl/{sampler_turn.rs:362-380,tool_dispatch.rs:96,402}`、`src/agent/config.rs:4649-4662`（`response_include_extensions`） |
| 联网搜索（工具链路） | `crates/codegen/xai-grok-tools/src/implementations/web_search/{tool,client,types}.rs`、`src/registry/types.rs:1118-1124`、`crates/codegen/xai-grok-shell/src/tools/config.rs:183-199`、`src/session/acp_session_impl/spawn.rs:537-567`、`src/agent/mvp_agent/agent_ops.rs:2255-2300`、`src/config/mod.rs:516` |
| crate 改名映射（唯一真源，P1.5 落盘） | `docs/crate_rename_map.tsv`（内容同本文 §5.4） |
| Markd 侧集成点 | `crates/markd-acp`、`crates/markd-ui-acp`、`crates/markd-ui/src/app/markd_ai.rs`、`crates/markd-ui-settings` |

---

## 9. 实施进展（2027-01-01）

- **P1.5 全量改名已完成**：保留闭包的 84 个内部包（82 个设计表内包 + `xai-grok-test-support` + `xai-test-utils`）全部改为 `markd-ai-*`，目录名与 `Cargo.toml` 同步；映射表落盘在 `docs/crate_rename_map.tsv`。`markd-ai-agent-bin` 保持独立，二进制名仍为 `markd-agent`。
- **Hosted 联网搜索三种协议均已接入**：
  - OpenAI Responses：沿用 `web_search` hosted tool 与 `web_search_call` 事件（含 Kimi 多轮修复：`user` 消息内容使用 `input_text` 数组）。
  - Anthropic Messages：请求追加 `web_search_20250305`（支持 `allowed_domains` / `blocked_domains` / `max_uses`）；流式解析 `server_tool_use`、`web_search_tool_result`、`citations_delta`；新增 `HostedWebSearchRaw` 保存原始块，下一轮按原样回放（含 `encrypted_content`），并兼容部分兼容端点流式 `server_tool_use` 缺失 `id` 的情况。
  - OpenAI Chat：请求按模型能力发送 `web_search_options`；解析 `delta.annotations` 的 `url_citation` 并转成 `BackendToolCallStarted/Completed` 与 `HostedWebSearchRaw`，历史回放时不再生成重复 assistant 消息。
  - Markd 生成的 `config.toml` 对任一协议只要开启联网搜索就设置 `supports_backend_search = true`。
- **P4 清理与打包**：`markd-agent` 启动时强制关闭 xAI 遥测、托管配置拉取、图像/视频生成；生成的 `config.toml` 同步写入 `[features] telemetry=false / managed_config=false / image_gen=false / video_gen=false`。macOS 打包脚本（`scripts/package-macos.sh`）会把 `markd-agent` 放入 `.app/Contents/Resources/agent/`，由 `resolve_agent_command` 自动发现；可通过 `MARKD_AGENT_BIN_<ARCH>`、`MARKD_AGENT_BIN` 或 `vendor/agent/<arch>/markd-agent` 提供二进制。
- **自测**：Kimi `kimi-k3.2-flash` 实机通过 OpenAI Responses、OpenAI Chat、Anthropic Messages 冒烟；Anthropic hosted web_search 单轮与同 session 多轮（服务端工具块回放）通过；`markd-ai-sampler` / `markd-ai-sampling-types` 相关单测与 Markd `markd-acp` 单测通过。
