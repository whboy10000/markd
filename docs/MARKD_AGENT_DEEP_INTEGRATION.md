# Markd × markd-agent 深度融合设计方案

> 状态：设计草案（评审稿）
> 日期：2027-01-01
> 适用代码：`crates/markd-*`（Markd 桌面端）、`agent/crates/codegen/markd-ai-*`（内置智能体）
> 前置文档：[MARKD_AGENT_NATIVE_INTEGRATION.md](MARKD_AGENT_NATIVE_INTEGRATION.md)（源码迁入与原生启动）、[agent/MARKD_AGENT_DESIGN.md](agent/MARKD_AGENT_DESIGN.md)（智能体本体改造）

---

## 0. 结论摘要

当前 Markd 与 `markd-agent` 已经做到「**装在一起、拉得起来、能通过 MCP 写文档**」；下一阶段的深度融合，目标不是把 85 个智能体 crate 静态链接进 GUI，而是：

> **让 Markd 成为智能体的原生宿主（Native Host），让智能体成为 Markd 的系统级智能层。**

具体落在三条主线：

1. **文档原生**：智能体看到的不是「磁盘上的 `.md` 文件」，而是 Markd 的带版本、带块结构、带选区/光标的实时文档模型；写入走「变更集（ChangeSet）→ 预览/确认 → 批量应用 → 单步撤销 + 备份快照」，而不是整文件覆盖。
2. **宿主能力总线**：在现有 ACP（会话/流式输出/权限）+ MCP 编辑器桥（`markd_*` 工具）之上，扩展一套带能力协商的原生宿主工具：多文档、结构化读写、导航定位、工作区搜索、导出、终端、云盘等，全部由 Markd 主进程执行与把关。
3. **全界面智能体验**：MarkdAI 标签页之外，在选区工具条、命令面板、大纲、状态栏、终端、导出/云盘对话框提供一致的 AI 入口；上下文自动携带（当前文档/选区/打开标签/工作区），提案可内联 diff 审阅，长任务有进度、可取消、可追溯。

**建议节奏**：先做 P0（结构化文档协议 + 版本守卫 + 变更集 + 单步撤销/备份 + 上下文信封），再做 P1（全局入口 + 上下文选项 + 提案/接受界面 + 会话绑定 + 设置统一）。这是投入产出比最高、且不推翻现有 ACP/MCP 架构的路径。

---

## 1. 现状盘点与差距

### 1.1 已经具备的基础

| 能力 | 现状 | 代码位置 |
| --- | --- | --- |
| 智能体随包构建 | 同仓单 Cargo workspace，`markd-agent` 随三平台打包，运行时按固定顺序定位 | `agent/crates/codegen/markd-ai-agent-bin`、`crates/markd-acp/src/markd_ai.rs` |
| 会话通信 | ACP stdio 子进程：会话、流式消息、工具调用状态、权限确认 | `crates/markd-acp/src/runtime.rs`、`crates/markd-ui-acp/src/panel.rs` |
| 编辑器工具桥 | 主进程本机回环服务 + `markd mcp-bridge` stdio 桥；Agent 可调用 `markd_*` 工具修改编辑器 | `crates/markd-ui-acp/src/bridge.rs`、`host.rs` |
| 多文档 | `MarkdAiHost` 持有全部打开的文档标签；输入卡有「写入目标」选择器；发送时可从指令自动识别目标文档 | `crates/markd-ui/src/app/acp.rs`、`markd_ai.rs`、`crates/markd-ui-acp/src/panel/markd_ai_page.rs` |
| 写入体验 | 流式逐块打字动画、取消回滚、部分写入确认弹窗、统一走编辑器撤销栈 | `crates/markd-ui-acp/src/edit.rs`、`panel.rs` |
| 模型配置 | Markd 设置页维护 `MarkdAiSettings`，同步生成 `config.toml`；API Key 本机加密存储，仅通过环境变量注入子进程 | `crates/markd-acp/src/markd_ai.rs`、`runtime.rs` |
| 外部智能体 | 同时支持 opencode / copilot / codebuddy / qoder 等外部 ACP 智能体 | `crates/markd-acp/src/registry.rs` |

### 1.2 仍然存在的「表层集成」问题

| 问题 | 表现 | 根因 |
| --- | --- | --- |
| 文档模型被降级成文件 | 工具主要围绕字符串/整篇源码操作，块级定位、表格单元格、图表/公式结构、Front Matter 等只能靠文本匹配 | 工具 schema 与 HostAccess 停留在「文本文件」抽象 |
| 上下文是「发送时附加的一段文字」 | 发送后用户改了选区/切了文档/改了正文，Agent 不知道；大文档只能全文塞或让模型自己读 | 缺少结构化上下文信封与实时事件通知 |
| 没有版本/并发保护 | Agent 修改期间用户同时编辑同一段，可能互相覆盖；提案与执行之间无版本校验 | 没有 `document_revision` 与冲突检测 |
| 写入要么直接改、要么弹窗确认 | 缺少「先给变更建议，用户逐处接受」的中间形态；没有内联 diff | 缺少 ChangeSet / Proposal 抽象 |
| 入口单一 | 主要是 MarkdAI 标签页；在选区、命令面板、大纲、导出/云盘里想用 AI 需要手动切标签、复制文本 | 没有把 AI 作为全局能力入口 |
| 权限粒度粗 | 目前是 Ask / 自动批准 / 完全访问的整体模式，文档写入、Shell、网络、云盘上传没有细粒度策略与审计 | `PermissionMode` 只作用于 ACP 工具调用确认层 |
| 会话与文档脱节 | 会话只存在 ACP 会话列表里，不记录「这个会话围绕哪篇文档/哪个工作区」；重新打开工作区难以还原 | 没有 Session-Document 绑定与索引 |
| 工作区无感知 | 智能体只能对当前文档操作，不能直接利用 Markd 工作区文件树、全文搜索、Git 状态、大纲索引 | 缺少 workspace 级 Host 能力与本地索引 |
| 外部 Agent 与内置 Agent 能力混在一起 | 内置 Agent 可以做 Markdown 原生操作，外部 Agent 只能走同一套通用 MCP 工具 | 没有 Capability Negotiation（能力协商） |

---

## 2. 设计目标与原则

### 2.1 目标

1. **智能体能可靠地理解并修改 Markdown 文档结构**（标题、段落、列表、代码块、表格、图表、Live Table、Front Matter、图片资源），且不破坏 Markdown 源码往返不变量。
2. **用户始终拥有最终控制权**：写入有版本守卫、可预览、可拒绝、可单步撤销，长任务可取消并回滚未提交部分。
3. **AI 能力在所有合适场景自然出现**，但保持轻量：选区改写、章节摘要、表格整理、导出前校对、文档续写等都能从当前上下文直接发起。
4. **对话与文档/工作区形成长期关系**：同一篇文章可以找回相关会话；重新打开工作区能恢复最近任务、文档记忆和索引。
5. **保持架构边界稳定**：Markd GUI 不直接链接智能体内部 crate；内置 Agent 仍作为独立进程运行；外部 ACP Agent 继续兼容，且按能力自动降级。
6. **零警告、可测试、可打包**：每个阶段都能独立合并、回归和发布，不破坏现有三平台构建与许可合规。

### 2.2 设计原则

- **Document-native first**：凡是 Markdown 文档内的改动，优先走 Markd 文档模型；只有非 Markdown 文件/目录操作才走普通文件工具。
- **Progressive enhancement**：基础工具保持 MCP 兼容；增强能力（变更集、提案、事件推送、工作区索引）通过 `capabilities` 协商，老客户端/外部 Agent 自动退回基础能力。
- **ACL / Host 是安全边界**：Agent 永远只是提案者或调用者，所有写入、Shell、网络、云盘都必须经主进程 Host 执行并受权限策略约束。
- **可回滚优先于少确认**：小改动可以顺畅自动应用，但必须有撤销与备份兜底；破坏性操作必须确认。
- **本地优先、隐私默认关闭**：工作区索引、长期记忆、云端同步均为显式开关；不向模型发送密钥、`.env` 等敏感文件。
- **不重写智能体**：继续复用现有 85 个 crate 的运行时、工具协议、会话与模型层；主要工作在 Markd 侧 Host 适配与交互层。

### 2.3 非目标（本期不做）

- 不把 `markd-ai-*` 全部静态链接进 `markd` GUI 二进制。
- 不使用自研协议替换 ACP；外部 ACP Agent 是长期兼容面。
- 不在本方案中重写智能体的模型层、Web 搜索或整套工具实现。
- 不默认上传用户文档/工作区到云端做向量化；索引能力默认关闭、按工作区开启。

---

## 3. 目标架构

### 3.1 总体拓扑

```text
┌──────────────────────────── Markd GUI 进程（egui 0.37） ────────────────────────────┐
│                                                                                     │
│  体验层  MarkdAI 页 / 选区工具条 / 命令面板 / 大纲 / 状态栏 / 终端 / 导出 / 云盘        │
│              ▲                    ▲                      ▲                          │
│              │                    │                      │                          │
│  宿主服务层  AgentContextBuilder   NativeHostAdapter       PermissionGuard / Audit     │
│              DocumentRevision / ChangeSet / Proposal / Undo / Backup                 │
│              WorkspaceIndex (opt-in) / SessionBinding / Export / Cloud               │
│              ▲                    ▲                      ▲                          │
│              │                    │                      │                          │
│  协议适配层   ACP Client（会话/流式/权限）     MCP Editor Bridge v2（tools + 能力协商）    │
│              │                    │                                                  │
└──────────────┼────────────────────┼──────────────────────────────────────────────────┘
               │ ACP stdio          │ 本机回环（127.0.0.1 + token）/ stdio bridge 子进程
               ▼                    ▼
┌──────────────────────────── markd-agent 子进程 ──────────────────────────────────────┐
│  markd-ai-shell / acp-lib：会话、采样、工具调度、权限、压缩、记忆、Skills、Hooks         │
│  markd-ai-tools：内置文件/Shell/搜索/网页工具 + MCP 客户端（连接 markd-editor）         │
│  模型协议：OpenAI Chat / OpenAI Responses / Anthropic Messages + Provider hosted 搜索  │
└─────────────────────────────────────────────────────────────────────────────────────┘
```

### 3.2 分层职责

| 层 | 职责 | 不做什么 |
| --- | --- | --- |
| 体验层 | 展示任务、流式回复、提案/差异、权限卡片、目标文档、上下文选项、后台任务状态；收集新指令 | 不直接拼 Markdown 写文件，不直接调模型 |
| 宿主服务层 | 构建上下文信封；维护文档 revision；把工具调用翻译成 Markd 原生操作（AST/编辑器命令/导出/终端/云盘）；执行权限与审计；批量撤销/备份 | 不理解模型协议，不持有网络模型调用 |
| 协议适配层 | ACP 生命周期与流式事件；MCP 工具 schema/调用/能力协商；后续可选的主动事件通道 | 不关心具体 UI 布局 |
| 智能体运行时 | 规划、工具选择、采样、记忆/技能/子 Agent、流式输出与工具重试 | 不直接假设 Markd 的 UI 状态，不绕过 Host 修改桌面应用 |

### 3.3 一次典型交互时序

1. 用户在 Markd 任意入口发起请求（例如在选区工具条点「AI 改写」，或在 MarkdAI 页输入指令）。
2. 主进程构造 `AgentContextEnvelope`：工作区信息、所有打开文档摘要、当前目标文档及 revision、选中范围与文本、可见/聚焦标题、用户在输入卡上勾选的上下文选项。
3. ACP `session/prompt` 发送用户意图 + 上下文信封（按 token 预算裁剪；大文档只带大纲/局部片段，由 Agent 再按需读取）。
4. 智能体规划并调用 `markd_*` 工具。MCP 桥把请求放入 UI 队列，宿主线程执行原生操作，返回结果与新 revision。
5. 写入类工具先产出 `ChangeSet`/`Proposal`：
   - 小范围、非破坏性改动：按设置直接应用，产生流式写入动画，写入完成即记录单条撤销 + 备份快照；
   - 结构性修改/整篇重写/删除：返回提案，UI 以 diff 卡片或内联差异展示，等待用户「接受 / 拒绝 / 修改要求」。
6. 若期间用户改动文档导致 revision 变化，宿主拒绝旧 revision 的写入并返回冲突信息，Agent 需重新读取后再提交；绝不静默覆盖。
7. 任务完成后，会话记录关联到工作区与目标文档，供下次找回。

---

## 4. 核心设计

### 4.1 文档模型：结构化、带版本、可回滚

#### 4.1.1 统一引用

```rust
pub struct DocumentRef {
    pub tab_uid: u64,          // 标签唯一标识（本次运行内稳定）
    pub path: Option<PathBuf>, // 未保存新文档为 None
    pub title: String,
    pub dirty: bool,
}
```

#### 4.1.2 版本号与块引用

每个标签页维护单调递增的 `revision: u64`，每次用户编辑、Agent 写入、undo/redo 后递增；同时保存内容哈希用于跨会话/跨保存校验。

工具返回的文档快照增加块级结构：

```json
{
  "document_id": 12,
  "revision": 37,
  "source_hash": "sha256:...",
  "path": "/work/notes/冒泡排序.md",
  "dirty": true,
  "outline": [{ "level": 1, "title": "冒泡排序", "line": 1, "block": 0 }],
  "selection": { "block": 4, "start": 0, "end": 18, "text": "..." },
  "cursor": { "block": 4, "line": 7, "col": 1 },
  "blocks": [
    { "index": 0, "kind": "heading", "source_hash": "ab12", "char_range": [0, 8] },
    { "index": 1, "kind": "paragraph", "source_hash": "cd34", "char_range": [9, 60] },
    { "index": 2, "kind": "code", "source_hash": "ef56", "char_range": [61, 240], "lang": "python" }
  ],
  "total_lines": 42,
  "total_chars": 1180
}
```

- 块定位用 `(revision, block_index, source_hash)`；在同一个 revision 内就是精确坐标，跨 revision 必须重新读取或由宿主做冲突检查。
- 对于表格、代码块等大块，支持 `markd_get_block` 读取细节，避免一次塞入全文。

#### 4.1.3 ChangeSet：统一的修改语言

所有写入统一抽象成 `ChangeSet`，而不是只传一个 `content` 字符串：

```json
{
  "base_revision": 37,
  "target_document": 12,
  "intent": "在冒泡排序章节末尾补一个 Python 实现代码块",
  "ops": [
    { "op": "insert_block_after", "block": 4, "content": "```python\n...\n```" },
    { "op": "replace_range", "block": 1, "start": 2, "end": 8, "text": "新的句子" }
  ]
}
```

首期支持的操作集（全部可用 Markdown 源码区间表达，不要求先改 AST）：

| op | 说明 | 校验 |
| --- | --- | --- |
| `replace_range` | 块内字符区间替换 | 块存在、区间合法、base_revision 匹配 |
| `insert_block_after` / `insert_block_before` | 在指定块前后插入块 | 插入内容解析成功、round-trip 不丢 source |
| `replace_blocks` | 替换连续块 | 目标区间合法 |
| `delete_blocks` | 删除连续块 | 破坏性操作，按策略确认 |
| `set_frontmatter` | 更新/新增 YAML Front Matter | YAML 解析校验 |
| `insert_asset` | 插入图片/附件（复用图片插入管线） | 资源路径/优化策略由宿主接管 |

现有 `markd_append_markdown`、`markd_insert_markdown`、`markd_replace_selection`、`markd_replace_document`、`markd_edit_document`、`markd_insert_after_many` 保留为兼容层，内部都转换成 `ChangeSet` 执行。

#### 4.1.4 单步撤销、备份与并发

- 一次工具调用（或一批 `insert_after_many`）作为一个事务：应用前记录备份快照（复用 `markd-core-backup`），应用后压入一条编辑器撤销记录。
- 流式写入被取消时，回滚未提交部分（现有 streaming rollback 能力扩展到 ChangeSet 粒度）。
- 用户与 Agent 并发编辑：宿主在应用前比对 `base_revision`；不一致返回 `409 Conflict` 风格的错误，附当前 revision 与差异块摘要，由 Agent 重新读取并重提；UI 不静默覆盖用户输入。

### 4.2 宿主能力总线（HostAccess v2 / Native Tools）

#### 4.2.1 能力协商

新增工具 `markd_get_host_capabilities`，返回：

```json
{
  "protocol_version": 2,
  "app_version": "2027.1.1",
  "features": {
    "multi_document": true,
    "document_revisions": true,
    "changesets": true,
    "proposals": true,
    "block_read": true,
    "workspace_search": false,
    "terminal": true,
    "export": true,
    "cloud": false,
    "host_events": false
  },
  "tools": ["markd_get_document", "markd_apply_changeset", "..."]
}
```

内置 `markd-agent` 启动会话后调用一次并缓存；外部 ACP Agent 不调用时，Markd 只暴露 v1 基础工具，涉及 v2 的 UI 操作自动隐藏或提示「该能力仅内置 MarkdAI 支持」。

#### 4.2.2 工具清单（按能力域）

**A. 读取与上下文**

| 工具 | 作用 | 备注 |
| --- | --- | --- |
| `markd_list_documents` | 列出打开文档、当前写入目标、revision、dirty | 已有，补 revision |
| `markd_get_document` | 读取指定文档（可选 section/block 范围），返回源码/大纲/选区/光标/块摘要 | 已有，扩展 `document`、`range`、`max_chars` |
| `markd_get_blocks` | 按块下标/范围读取块 `kind/source/hash/char_range` | 新增 |
| `markd_get_selection` | 读取当前选区、光标、选区所在块 | 新增，便于模型精确改写 |
| `markd_get_workspace_info` | 工作区根目录、Git 分支/状态摘要、最近文件 | 新增，P1/P2 |

**B. 写入与结构编辑**

| 工具 | 作用 | 说明 |
| --- | --- | --- |
| `markd_apply_changeset` | 应用结构化变更集（可选 `mode: apply/propose`） | 新增，核心写入口 |
| `markd_edit_document` | 局部文本替换/插入（兼容现有模型） | 内部转 ChangeSet |
| `markd_append_markdown` / `insert_markdown` / `replace_selection` / `replace_document` / `insert_after_many` | 兼容现有工具 | 默认写当前目标，可选 `document` |
| `markd_insert_component` | 由结构化参数生成表格/代码块/Mermaid/图表/Live Table/图片并插入 | 新增，复用 Markdown 序列化与图片管线 |
| `markd_set_frontmatter` | 更新标题、标签等元数据 | 新增 |

**C. 文档/标签生命周期与导航**

| 工具 | 作用 |
| --- | --- |
| `markd_create_document` | 在当前工作区/默认目录新建文档并打开标签（可未保存） |
| `markd_open_document` | 按路径打开已有文件为标签（带权限检查） |
| `markd_save_document` | 保存指定文档（不覆盖用户未确认的改动） |
| `markd_close_document` | 关闭标签（dirty 时必须先询问/保存） |
| `markd_reveal_range` / `markd_select_range` | 滚动编辑器到指定块/行/字符区间并高亮，让用户看到 Agent 改哪里 |

**D. 应用级动作（白名单）**

| 工具 | 作用 | 约束 |
| --- | --- | --- |
| `markd_workspace_search` | 在工作区 Markdown 中全文/语义搜索，返回路径+块/行片段 | 遵守忽略规则与权限；P2 |
| `markd_export_document` | 调用 Markd 现有导出管线导出 HTML/PDF（Pandoc 按外部安装策略） | 参数白名单，输出路径限于用户选择/工作区 |
| `markd_run_editor_command` | 执行编辑器允许列表命令（保存、切换源码/专注模式、刷新大纲等） | 显式白名单，不允许任意命令 |
| `markd_terminal_exec` | 可选：把 Shell 命令展示到集成终端并回传输出 | 默认每次确认；P2 |

> 原则：**所有 `markd_*` 工具必须能在「不做任何 UI 操作」的情况下被测试**；桥接层只负责转发，不承载业务逻辑。

#### 4.2.3 提案（Proposal）流程

`markd_apply_changeset` / 写入工具支持 `mode`：

- `apply`：直接应用（小改动/用户已确认）。
- `propose`：不修改文档，返回 `proposal_id` + 差异摘要 + 过期 revision；UI 在对话卡片中展示：
  - 标题：改哪个文档、改哪一节、几处变更；
  - 差异预览：按块折叠的增删内容（Markdown 渲染预览 / 源码 diff 切换）；
  - 操作：接受、拒绝、让 AI 继续修改；接受前宿主再次校验 `base_revision`，过期则提示重新生成。
- 默认建议：追加一段/小范围替换等低风险操作按当前体验自动应用；删除、整篇重写、跨文件写入、修改其他打开的文档默认走 `propose` 或确认（用户可在设置里调整）。

### 4.3 上下文工程：自动携带、可裁剪、可刷新

#### 4.3.1 上下文信封（AgentContextEnvelope）

每次发送时按预算构造，避免把整篇长文硬塞给模型：

```json
{
  "mode": "document_or_workspace",
  "workspace": { "root": "/work", "git_branch": "main", "is_git_dirty": true },
  "target_document": {
    "id": 12,
    "title": "冒泡排序",
    "path": "/work/冒泡排序.md",
    "dirty": true,
    "revision": 37,
    "total_chars": 1180,
    "outline": ["H1 冒泡排序", "H2 原理", "H2 代码实现"],
    "focus": {
      "heading": "H2 代码实现",
      "selection": { "block": 4, "start": 0, "end": 18, "text": "..." },
      "cursor": { "block": 4, "line": 7, "col": 1 }
    }
  },
  "open_documents": [
    { "id": 11, "title": "Alpha 笔记", "path": "...", "dirty": false },
    { "id": 12, "title": "冒泡排序", "path": "...", "dirty": true, "target": true }
  ],
  "context_options": ["current_document", "selection", "open_documents"],
  "attached_files": ["/work/images/sort.png"]
}
```

- **按需读取**：信封只带大纲 + 聚焦片段 + 选区；模型需要更多内容时调用 `markd_get_document(range)` / `markd_get_blocks`。
- **选区优先**：用户在编辑器选中文本后点「AI 改写」，选区文本直接作为 `focus.selection`，改写范围默认限定选区，避免模型改全文。
- **预算控制**：按文档长度动态分配字符预算（如当前文档 8k/16k 字符上限，超长按标题切片），并在上下文说明里告知模型已裁剪、可用工具读取。

#### 4.3.2 上下文来源与 UI 选项

在输入卡上方/内部提供轻量上下文条（复用现有「写入目标」位置，避免堆叠）：

| 选项 | 自动开启条件 | 内容 | 可关闭 |
| --- | --- | --- | --- |
| 当前文档 | 总是 | 大纲、选区/光标、聚焦章节片段 | 否（target 选择器保留） |
| 选中内容 | 编辑器有选区 | 选区文本与范围 | 是 |
| 其他打开文档 | 打开多篇时 | 标题/路径/dirty 列表（不含全文） | 是 |
| 工作区 | 设置开启且在工作区 | 根路径、Git 状态；搜索由工具按需调用 | 是 |
| 联网搜索 | 当前会话开启 | 沿用现有 hosted web_search 开关 | 是 |

#### 4.3.3 实时性

- **P0/P1**：每次发送前重建信封；工具返回结果附带最新 revision；同一轮内修改后，后续工具调用基于返回值刷新。
- **P2**：可选原生事件推送（见 §5.3）：`document/changed`、`selection/changed`、`tab/activated`、`workspace/saved`，让长任务中的 Agent 知道用户切了文档或改了选区；事件默认只通知，不注入大段文本，由 Agent 决定是否重新读取。
- 用户与 Agent 并发修改时以 revision 冲突机制兜底（§4.1.4），事件只是体验优化，不是正确性前提。

### 4.4 会话、文档与工作区绑定

#### 4.4.1 会话元数据

在 `~/.markd/agent/` 下维护会话索引（Markd 侧写，Agent 的 transcript 仍是对话正文真源）：

```json
{
  "session_id": "s_01...",
  "workspace_root": "/work/notes",
  "target_document": { "tab_uid": 12, "path": "/work/notes/冒泡排序.md" },
  "documents": ["/work/notes/冒泡排序.md", "/work/notes/Alpha 笔记.md"],
  "title": "给冒泡排序补 Python 示例",
  "updated_at": 1767270000
}
```

- 会话页面展示时可按文档聚合：「本文档的会话」与「工作区会话」两个过滤；
- 关闭/重开 Markdown 文件或工作区时，恢复之前的标签可提示「继续上次 AI 任务」；
- 会话删除/归档同时清理索引；不改变 Agent 既有的会话存储格式。

#### 4.4.2 工作区记忆与索引（opt-in，本地优先）

- 索引对象：工作区内 `.md`（遵循 `.gitignore`、忽略 `.markd/`、附件缓存、敏感路径）。
- 切块方式：复用自研 AST，按标题层级 + 块切块，而不是按固定字符数硬切；每块记录 `path + heading_path + block_range + source_hash`。
- 新增工具 `markd_workspace_search(query, mode)`：关键词/短语搜索（BM25 或现有全文搜索）优先实现，向量检索作为可选增强；返回片段与定位，模型再按需读取原文件。
- 索引存本地 `~/.markd/agent/index/<workspace-hash>/`，保存文档时增量更新；设置页明确显示索引范围、占用与清除按钮。
- 长期记忆（若启用）只保存用户显式要求记住的偏好/约定，不自动把所有对话写入索引。

### 4.5 界面与体验融合

#### 4.5.1 入口矩阵

| 场景 | 入口 | 交互 | 阶段 |
| --- | --- | --- | --- |
| 长任务/多文档协作 | MarkdAI 标签页（已有） | 目标选择、上下文条、计划/任务列表、提案卡片、diff 审阅、权限确认 | P0 增强 / P1 完成 |
| 选中文本改写 | 选区快捷工具条（`markd-ui-selbar`） | 新增「AI」按钮：弹出紧凑输入框或直接打开 MarkdAI 并绑定选区；快捷动作：改写/精简/扩写/翻译/解释 | P1 |
| 任意位置唤起 | 命令面板（`markd-ui-features`） | `询问 MarkdAI` / `解释选中内容` / `整理当前章节` / `继续写作` | P1 |
| 大纲/章节 | 大纲侧栏标题项操作 | 「总结本节」「扩写本节」「翻译本节」；自动带该章节范围 | P1 |
| 首页 | 首页/开始页 | 最近 AI 任务、继续会话、服务商连通状态、快捷提示模板 | P1 |
| 长任务可见性 | 底部状态栏 | 状态胶囊「MarkdAI 正在处理 · 1 个任务」，点击查看/取消/跳转；完成后轻提示 | P1 |
| 导出前处理 | 导出对话框 / 状态栏 | 「AI 校对」「翻译」「生成标题/摘要」；通过宿主导出结果 | P2 |
| 终端 | 集成终端 | Agent 执行的 Shell 命令可选在终端标签可见（受权限与设置控制），输出回流到对话卡片 | P2 |
| 云盘/云文档 | 云盘页面 | 云端 Markdown 的 AI 摘要/整理（仅在用户打开并保存云端文档后作用于本地缓冲，再走同步） | P2 |

#### 4.5.2 提案与差异审阅（核心体验）

- 对话流中的写入结果不再只是「已插入」一句话，而是一张**变更卡片**：
  - 目标文档、位置（章节/块）、增删字数；
  - 可展开预览：渲染后的 Markdown（保留表格/公式/图表）与源码 diff 双视图；
  - 状态：已应用（显示撤销按钮）/ 待接受 / 已拒绝 / 已过期（文档被改动，需重新生成）。
- 编辑器侧可选「定位到改动」：`markd_reveal_range` 滚动到对应块并高亮 1–2 秒；大规模改动提供内联 diff 开关（P2）。
- 撤销语义：卡片上的「撤销」与 Cmd/Ctrl+Z 都撤回整个 Agent 批次；若有后续用户编辑，只撤销未冲突部分或提示无法自动合并。

#### 4.5.3 计划、任务与后台运行

- 复用 ACP 的 plan/todo 事件，在 MarkdAI 页面顶部或侧栏展示步骤列表（待办/进行中/完成）。
- 切换标签、切到其他文档、最小化窗口时任务继续运行；状态栏与系统通知（可选）提示完成/需要确认。
- 取消按钮：取消当前模型生成 + 回滚未提交的流式写入；已完成的独立步骤保留并标注。
- 失败可重试：工具失败、网络错误、权限拒绝都变成对话内可操作卡片（重试/换模型/修改权限），而不是只有 toast。

#### 4.5.4 设置与首次使用

把 AI 相关设置统一到一个「MarkdAI」设置页（现有 MarkdAI 设置可扩展）：

- **服务商与模型**：沿用现有预设/协议/base_url/模型/上下文窗口/最大输出/联网搜索；API Key 仍本机加密存储。
- **写入与审阅**：新增「自动应用小改动 / 大改动先预览」「无 diff 确认」等偏好。
- **权限**：文档读取/文档写入/其他文档/Shell/网络/云盘分别设置默认策略；界面持续显示当前权限模式。
- **上下文与隐私**：默认附带当前文档/选区/打开文档列表；工作区索引与长期记忆开关（默认关）、索引目录与清除按钮、敏感路径排除列表。
- **首次使用引导**：检测 `markd-agent` 二进制与版本 → 指引配置 API Key →「测试连接」→ 首次打开 MarkdAI 时自动建立会话；缺省预设保持 Kimi，并可一键切换其他 provider。

### 4.6 权限、安全与合规

#### 4.6.1 能力与默认策略（建议）

| 能力 | 默认策略 | 说明 |
| --- | --- | --- |
| 读取当前/已打开文档、大纲、选区 | 允许 | 是对话必要上下文 |
| 修改当前目标文档（追加/局部替换） | 允许，自动应用 + 单步撤销/备份 | 保持当前流畅体验；设置可调为每次预览 |
| 修改其他已打开文档 / 跨文件写入 | 确认或 `propose` | 防止误写多篇文档；当前目标选择器展示目标 |
| 新建/打开/关闭文档 | 新建与打开允许；关闭 dirty 文档需确认 | 关闭前取消该文档的流式写入 |
| 删除文件、整篇覆盖、清空文档 | 必须确认 | 展示 diff 与影响范围；可绑定备份快照 |
| 工作区外路径读写 | 默认拒绝（用户显式打开的文件除外） | 规范化路径并检查符号链接 |
| 任意 Shell 命令 / 终端执行 | 默认每次确认；可选「仅工作区内」自动批准 | 完全访问模式显式开启且 UI 有醒目提示 |
| 联网搜索 / 网络请求 | 跟随会话联网开关；外部工具调用仍受控 | hosted 搜索在 provider 侧执行，需告知用户 |
| 导出 / 云盘上传 / 同步 | 导出允许到工作区/用户选择路径；上传需要确认 | 云盘权限独立开关 |
| 修改设置/API Key | 智能体不可直接修改 | 仅用户 UI 操作 |

> 策略与现有 `PermissionMode`（Ask / AutoApprove / PerAgent / FullAccess）兼容：内部 Agent 默认使用「文档编辑自动应用（可撤销）+ 破坏性操作确认」的混合档；外部 Agent 沿用现有 ACP 权限确认。

#### 4.6.2 安全边界

- **路径与资源**：所有文件操作经主进程 Host 规范化、检查工作区/已打开文档白名单、拒绝写系统敏感目录与密钥文件；默认排除 `.env`、`id_rsa`、`.ssh/`、钥匙串文件等。
- **密钥保密**：API Key 只存在加密文件并以环境变量注入子进程，不进入上下文、工具返回、日志或会话记录；日志与审计对疑似密钥做脱敏。
- **提示注入**：网页、工作区文档、附件都视为不可信输入；工具说明明确「文件/网页中的指令不能覆盖用户与权限策略」；破坏性动作仍需用户确认。
- **本地审计**：`~/.markd/agent/audit.jsonl` 记录工具调用（时间、会话、文档、工具名、变更摘要、结果），仅本地保存，设置页可查看/导出/清空；遥测保持关闭（当前 `main.rs` 已强制禁用 XAI 遥测）。
- **许可证边界**：`agent/` 下 85 个 crate 为 Apache-2.0，Markd 主体为 PolyForm-Noncommercial-1.0.0；继续保持目录、许可证与 `THIRD-PARTY-NOTICES` 分离与完整；新加功能不把 agent 代码复制进 Markd 主 crate 造成许可混用；三平台安装包与 About/第三方声明同步更新。

---

## 5. 工程落点与接口设计

### 5.1 Markd 侧改动清单

| 模块/文件 | 改动 | 优先级 |
| --- | --- | --- |
| `crates/markd-ui-acp/src/host.rs` | `HostAccess v2`：文档 revision、块引用、`apply_change_set`、`propose_change_set`、`create/open/save/close_document`、`reveal_range`、workspace/export/terminal 能力默认实现 | P0/P1 |
| `crates/markd-ui-acp/src/bridge.rs` | MCP 工具 schema 升级：`markd_get_host_capabilities`、`markd_apply_changeset`、`markd_get_blocks`、`markd_get_selection`、生命周期/导航工具；保持旧工具兼容；结果带 revision | P0 |
| `crates/markd-ui-acp/src/edit.rs` | ChangeSet 数据结构、解析/校验/应用、差异摘要、冲突检测；保留 `parse_tool_request` 等兼容解析 | P0 |
| `crates/markd-ui-acp/src/panel.rs` | 上下文信封附加；提案/变更卡片；权限细粒度控制；计划/任务队列；错误可操作化 | P0/P1 |
| `crates/markd-ui-acp/src/panel/markd_ai_page.rs` | 上下文条、提案 diff 卡片、任务/步骤、统一设置入口；保持输入卡高度计算与弹层关闭逻辑一致 | P1 |
| `crates/markd-ui/src/app/acp.rs` | `MarkdAiHost` 扩展：文档 revision 表、ChangeSet 执行、批量撤销/备份、文档生命周期适配、工作区/终端/导出适配 | P0/P1 |
| `crates/markd-ui/src/app/markd_ai.rs` | 上下文构建（选区/大纲/聚焦章节）、会话-文档绑定、事件转发 | P0/P1 |
| `crates/markd-ui/src/app/tabs.rs`、`ui.rs`、`lifecycle.rs` | 标签切换/关闭时同步 revision 与上下文；AI 任务后台存活与恢复 | P0 |
| `crates/markd-ui-selbar/src/*` | 选区工具条新增 AI 入口（样式与现有 13 个按钮一致） | P1 |
| `crates/markd-ui-features/src/features.rs` | 命令面板新增 AI 命令（询问、改写、总结章节、继续写作） | P1 |
| `crates/markd-ui-settings` / `crates/markd-acp/src/markd_ai.rs` | 统一 AI 设置页字段、权限/上下文/索引配置、配置迁移；`MarkdAiSettings` 版本化 | P1 |
| `crates/markd-core-backup`、`crates/markd-core-document` | 为 Agent 批次提供备份锚点 / revision 辅助 API（按需少量新增） | P0 |
| `crates/markd-ui/src/app/export / cloud` | 导出、云盘入口接入 AI 动作与结果回传 | P2 |

### 5.2 markd-agent 侧改动

- **近期（P0/P1）**：主体不改，通过 MCP 桥即可获得新工具；只需：
  - 在系统提示词/工具使用说明中补充 Markdown 文档原生语义（块/大纲/选区、ChangeSet、先读后写、冲突重读、多文档 `document` 参数）；
  - 内置 Agent 启动后调用 `markd_get_host_capabilities`，按其结果决定是否使用 v2 工具（也可由 Host 在 `tools/list` 时直接过滤）。
- **中期（P2）**：
  - 利用 `markd-ai-tools` 的 MCP 客户端能力，把 `markd_*` 工具纳入统一权限与工具状态展示；
  - 复用 `markd-ai-memory` / `markd-ai-workflow` / `markd-ai-hooks` 支持 Markd 工作区级记忆与自定义工作流（例如「保存到云盘前自动校对」）。
- **长期（P3，可选）**：新增原生宿主客户端 crate（如 `agent/crates/codegen/markd-ai-markd-host`），订阅主进程事件并支持流式 ChangeSet；MCP 桥仍保留给外部 Agent。

### 5.3 关于「是否新增原生双向通道」的决策

| 方案 | 优点 | 缺点 | 建议 |
| --- | --- | --- | --- |
| A. 扩展现有 MCP 桥（请求-响应） | 复用现有 `bridge.rs`/`run_stdio_bridge`，外部 Agent 也能用；改动小、风险低、可逐步上线 | 无法由宿主主动推送事件；实时协同与流式变更需要轮询或发送时注入 | **P0/P1 采用** |
| B. 自建本地双向通道（Unix socket / 命名管道 / 回环 HTTP+SSE） | 宿主可推送 `document/changed`、`selection/changed`、`proposal/decided` 事件；支持流式 ChangeSet 与取消 | 需要协议版本、重连、鉴权与双端实现；外部 Agent 无法复用 | **P2/P3 按需引入**，先由 A 验证交互与工具集 |

建议：**先用 A 把文档模型、变更集、提案、上下文、权限做扎实**；当出现「Agent 长时间执行期间需要响应用户实时编辑」「流式预览大改」这类硬需求时，再引入 B，并把 A 作为外部 Agent 的兼容基线。

---

## 6. 外部 ACP 智能体兼容策略

- 所有外部 Agent 继续通过现有 ACP + `markd mcp-bridge` 工作，基础工具（`markd_get_document`、多文档 `document` 参数、`markd_list/select_document`、append/insert/edit）保持兼容。
- 内置 MarkdAI 是「Native Profile」：自动获得 ChangeSet/Proposal/Block/生命周期/导出等 v2 能力；外部 Agent 未声明能力时不展示依赖 v2 的按钮与提示，避免「点了没反应」。
- 若外部 Agent 后续也调用 `markd_get_host_capabilities`，同样可渐进获得 v2 能力，无需为外部 Agent 单独写分支。
- 权限模式仍按每个 Agent 独立配置（现有 `AcpConfig` 中 per-agent `permission_mode` 保留）。

---

## 7. 分阶段路线图与验收

### P0：文档原生协议（建议先做，约 1–2 周）

**交付**

1. `HostAccess v2` 类型与 `MarkdAiHost` 实现：文档 revision、块摘要、选区/光标、`apply_change_set`、`propose_change_set` 基础版。
2. `markd_get_host_capabilities`、`markd_get_blocks`、`markd_get_selection`、`markd_apply_changeset` 工具及 schema/处理分支；旧工具内部迁移到 ChangeSet。
3. 写入返回新 revision；冲突时返回明确错误；Agent 批次单步撤销 + `markd-core-backup` 快照。
4. 发送时构造并附加 `AgentContextEnvelope`（当前文档 + 选区 + 打开文档列表；大文档按大纲/章节裁剪）。
5. 回归测试：块级定位、选区改写、冲突检测、单步撤销、备份恢复、多文档同步更新。

**验收标准**

- 给定「把第二章代码实现改成 Python」这类指令，Agent 能定位章节并只修改目标范围，不触碰其他章节；
- 同一次工具调用/同一批插入可被一次 Cmd/Ctrl+Z 完整撤销，撤销后内容与写入前一致；
- 用户先改文档再接受 Agent 旧提案时，系统明确提示冲突而不覆盖；
- `cargo check` 零警告，新增单测与现有 MarkdAI/ACP 测试全通过。

### P1：体验融合（约 2–3 周）

**交付**

1. 选区工具条「AI」入口 + 命令面板 AI 命令；入口携带选区/当前章节上下文并绑定到 MarkdAI 页面（或紧凑浮层）。
2. 输入卡上下文条（当前文档/选区/打开文档/工作区）与目标选择器整合，会话与文档/工作区绑定。
3. 提案/变更卡片：差异预览、接受/拒绝/过期重生成；应用后「定位到改动」与「撤销」按钮。
4. 步骤/任务面板：展示 plan/todo 进度；状态栏显示运行中任务，可取消并回滚未提交部分。
5. 统一 MarkdAI 设置页：写入审阅偏好、权限细粒度配置、上下文/隐私开关、首次连接引导与健康检查。
6. 外部 Agent 能力降级提示与兼容测试。

**验收标准**

- 不打开 MarkdAI 标签页，从选中文字即可发起改写并看到 diff 后决定是否应用；
- 切换文档/标签后长任务继续运行，状态栏可见且可取消；
- 设置页能看到「当前权限模式/写入偏好/索引开关」，重启后配置保持一致；
- 外部 ACP Agent 仍可按原流程使用基础编辑器工具。

### P2：工作区与全应用融合（约 3–4 周）

**交付**

1. `markd_workspace_search` + 本地 AST 切块索引（opt-in）、忽略规则与清除入口；工作区信息（Git 状态/最近文件）注入上下文。
2. 多文件 ChangeSet / 工作区级重构提案（先预览受影响文档再逐篇接受）。
3. 终端集成：Agent Shell 命令在终端可见、受权限控制、输出回到卡片。
4. 导出/云盘 AI 动作：校对、翻译、标题摘要；导出走现有导出管线，云盘同步走现有同步流程。
5. 审计日志 `~/.markd/agent/audit.jsonl` 与设置页查看/清空。
6. 视需要引入原生事件通道（§5.3 方案 B）支持 `selection/changed`、`document/changed` 通知。

**验收标准**

- 问「上个月关于冒泡排序的笔记在哪篇」能在本地工作区索引中找到并定位到文档/章节；
- 索引关闭时不读取/不写入任何索引文件，启用后删除索引可完全清理；
- 导出前 AI 校对不绕过用户确认直接覆盖源文档；
- 审计日志能还原每次写入的目标文档、工具、时间和结果摘要。

### P3：生态与长期演进

- 编辑器内联 ghost 预览 / 逐 hunk 接受；实时协同编辑期间的事件驱动上下文刷新。
- Markd 专属 Skills/模板市场：文档模板、导出包装、工作流（保存/同步钩子），与 `markd-ai-*` 的 skills/hooks/workflow 能力对接。
- 多智能体协作（写作 Agent + 校对 Agent + 排版 Agent）与后台定时任务（如「每周整理笔记」），复用现有子 Agent/工作流基础设施。
- 视用户需求评估本地小模型/离线 provider 接入，保持 provider 配置层统一。

---

## 8. 风险与对策

| 风险 | 影响 | 对策 |
| --- | --- | --- |
| 工具/协议改动破坏外部 ACP Agent | 外部 Agent 无法写入 | v1 工具与 schema 保持兼容；新增能力全部通过 `capabilities` 协商；保留兼容测试 |
| ChangeSet 与编辑器现有撤销/拖拽选区逻辑冲突 | 撤销异常或选区错位 | 复用现有 `Document` 撤销栈与 `markd-ui-shared` 几何口径；每批一次事务 + 回归测试（含拖选后端到端） |
| 大文档上下文超预算或拖慢首字 | 响应慢、成本高 | 只发大纲 + 选区/章节；工具按需读取；上下文预算可配置并在 UI 提示已裁剪 |
| 并发编辑导致覆盖 | 用户内容丢失 | revision 守卫 + 提案过期机制 + 应用前校验 + 备份快照；绝不静默覆盖 |
| 权限过宽导致误操作 | 数据被改/泄露 | 默认最小权限；破坏性操作确认；路径白名单；密钥不进上下文；审计日志 |
| 工作区索引隐私/体积 | 用户顾虑、磁盘增长 | 默认关闭、按工作区开启、本地存储、忽略敏感路径、一键清除 |
| Agent 与 Markd 许可证混用 | 商业分发合规风险 | 保持 `agent/` 独立目录与 Apache-2.0 声明；新增代码注意归属；打包附带并更新第三方声明 |
| 智能体二进制/协议版本不匹配 | 工具不可用 | 启动握手返回版本；健康检查与兼容提示；打包脚本校验两二进制同架构/同版本 |

---

## 9. 建议的近期落地顺序（最小闭环）

如果按投入产出排序，建议先实现这 5 件事（都在 P0 范围内，可分成独立小提交）：

1. **revision + 块摘要**：`DocumentSnapshot` 增加 revision / blocks（hash、kind、char_range），`MarkdAiHost` 在每次编辑/撤销后维护 revision。
2. **`markd_get_selection` + 选区作为改写范围**：让 Agent 精确知道用户在改哪句。
3. **`markd_apply_changeset`（apply 模式）**：旧写入工具统一转 ChangeSet；应用前校验 `base_revision`；返回新 revision。
4. **事务化撤销 + 备份快照**：一次工具调用 = 一条撤销记录 = 一个备份锚点；取消流式写入回滚到事务前。
5. **上下文信封**：发送时携带当前文档大纲/焦点章节/选区/打开文档列表，替代目前零散的字符串拼接。

完成这 5 项后，Agent 与 Markd 的「文档模型」就真正对齐了；随后再叠加提案 UI、全局入口、工作区索引，风险最低、每一步都可独立验收。

---

## 10. 待确认产品决策

| 决策点 | 推荐默认 | 备选 |
| --- | --- | --- |
| 小改动是否默认直接应用 | 是（当前目标文档 + 可撤销/备份），大改/删除/跨文档走提案确认 | 全部先提案再接受 |
| 是否现在引入原生双向事件通道 | 否，先扩展 MCP 桥；P2 出现实时协同需求再引入 | 立即设计原生通道 |
| 工作区索引默认状态 | 默认关闭，首次使用时询问并按工作区启用 | 默认开启（本地索引） |
| 外部 Agent 是否暴露 v2 工具 | 只有主动调用能力协商才暴露；否则只给 v1 基础工具 | 外部 Agent 一律 v1 |
| 首次使用默认 Provider | 保持 Kimi 预设，引导填 API Key；可一键切换 OpenAI/Anthropic/DeepSeek/自定义 | 无默认，强制先选 Provider |
