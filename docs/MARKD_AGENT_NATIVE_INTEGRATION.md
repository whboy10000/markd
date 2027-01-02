# MarkdAI 智能体源码迁入与原生启动集成设计

> 状态：已实施（2026-12-31）。最终落地采用**同仓单 Cargo workspace**，与下文 §3/§10 初稿的“嵌套独立 workspace”有差异，已落地内容以本节「实施记录」为准；下文保留原评审稿用于对照。
> 目标仓库：`/Users/whboy/Development/myprojects/markd`
> 来源仓库：`/Users/whboy/Development/myprojects/grok-build-main`（当前 `markd-agent` 分支 `abded61`）
> 相关文档：`/Users/whboy/Development/myprojects/grok-build-main/docs/MARKD_AGENT_DESIGN.md`
> 适用范围：Markd 桌面端（Rust / egui 0.37）、`markd-agent`（ACP stdio 智能体）、macOS / Windows / Linux 打包

---

## 0. 实施记录（最终落地：同仓单 workspace）

2026-12-31 按用户确认的两条原则（先解决版本冲突、智能体与 Markd 版本对齐；遇到智能体 bug 再修）完成迁移：

### 0.1 目录与 workspace

- 智能体源码整体位于 `markd/agent/`，不再存在 `agent/Cargo.toml` / 独立 `Cargo.lock`；Markd 根 `Cargo.toml` 统一管理两套 crate：
  - `members = ["crates/*", "agent/crates/*", "agent/crates/*", "agent/crates/*", "agent/crates/*"]`；
  - 根 `[workspace.dependencies]` 合并了智能体原来的 253 个依赖（本地路径改写为 `agent/...`）；
  - 保留 `[patch.crates-io] async-openai` 的 git fork 覆盖与 `[workspace.lints.clippy]`；
  - 统一后的 `Cargo.lock` 随仓库提交。
- 所有 85 个 `markd-ai-*` crate 的 `[package] version` 统一为 `2026.12.31`，与 Markd workspace 版本一致；许可证仍各自声明为 Apache-2.0（Markd 主仓为 PolyForm-Noncommercial-1.0.0）。

### 0.2 版本冲突的处理结果

| 依赖 | Markd 根（统一后） | 智能体原版本 | 处理 |
| --- | --- | --- | --- |
| `toml` | `1.2.3` | 0.9 | 统一到根 workspace |
| `toml_edit` | `0.25` | 0.22（且与 `proc-macro-crate` 锁定的 `toml_datetime 0.6.3` 冲突） | 升级到 `0.25` |
| `zip` | `2.2`（锁定 2.6.1） | `3` | `markd-ai-tools` 改用 `zip.workspace = true` + `deflate-flate2` |
| `zstd` | `0.14.6` | 0.13/0.14 | 统一用根 workspace |
| `rusqlite` | `0.44.0` + `bundled` + `fallible_uint` | `0.37` | 6 个智能体 crate 改用 `rusqlite.workspace = true`（保留 optional），并补 `fallible_uint` 修复 `u64: FromSql` |
| `uuid` | 增加 `v5` feature | 需要 v5 | 根依赖补 feature |

- `cargo metadata --no-deps` 确认 129 个包（44 Markd + 85 智能体），无重名，`markd-ai-*` 版本集合仅有 `2026.12.31`。
- 仍由第三方传递依赖造成的重复（如 `reqwest 0.12/0.13`、`sha2 0.10/0.11`、`base64 0.22/0.23`、`zip 2.6/3/8` 等）不阻塞构建。

### 0.3 原生启动与打包

- `markd-acp/src/markd_ai.rs::resolve_agent_command()` 查找顺序：`MARKD_AGENT_BIN` → 可执行文件同目录 `markd-agent(.exe)` → `<exe_dir>/agent/markd-agent(.exe)` → macOS `Contents/Resources/agent/markd-agent` → Linux `/usr/lib/markd/agent/markd-agent`、`/usr/local/lib/markd/agent/markd-agent` → `~/.markd/agent/bin/markd-agent` → PATH。
- 开发模式：`cargo build -p markd` / `cargo build -p markd-ai-agent-bin --bin markd-agent` 都输出到同一 `target/debug/`，`markd` 启动 MarkdAI 标签页时自动拉起同目录 `markd-agent`。构建智能体需要 `PROTOC`（脚本默认 `$HOME/.markd-tools/protoc-29.3/bin/protoc`）；CI 通过 `arduino/setup-protoc@v3`（29.3）安装。
- macOS `scripts/package-macos.sh`：一次产出三个 DMG——英特尔（`intel`，x86_64）、M 芯片（`apple-silicon`，arm64）、通用（`universal`，x86_64 + arm64）。脚本为两种架构分别构建 `markd` 与 `markd-agent`，打包时用 `lipo -archs` 校验每个 `.app` 内的 `markd` 与 `Contents/Resources/agent/markd-agent` 架构匹配，并用 `lipo -create` 合成通用版（`markd-agent` 合并失败直接中止，不回退单架构）；`MARKD_SKIP_AGENT=1` 仅本地调试用。
- Windows `packaging/windows/installer.nsi`：安装 `markd-agent.exe` 到 `<安装目录>\agent\` 并随卸载清理；CI `cargo build --release -p markd -p markd-ai-agent-bin`。
- Linux CI 打包：`.deb` / `.rpm` 安装到 `/usr/lib/markd/agent/markd-agent`，`.tar.gz` 带 `agent/markd-agent`。
- 用户数据目录不变：配置、会话、API Key 仍在 `~/.markd/agent/`（智能体子进程通过 `GROK_HOME` / `MARKD_AI_HOME` 指向该目录）。

### 0.4 实机验证

- 2026-12-31/2027-01-01 实测：`cargo check --workspace` 通过；`cargo build -p markd-ai-agent-bin -p markd` 通过；`target/debug/markd-agent --version` 输出 `markd-agent 2026.12.31`。
- `agent/scripts/acp_smoke.py` 对迁移后的 `target/debug/markd-agent` 用 Kimi `kimi-k3.2-flash` 实测三种协议全部 `SMOKE_RESULT=OK`：OpenAI Responses、OpenAI Chat、Anthropic Messages（含 hosted 联网搜索多轮，同 session 追问）。

### 0.5 与下文初稿的差异

- 初稿建议的“`agent/` 独立 workspace + 独立 lock + xtask 入口”**未采用**；改为根 workspace 直接包含全部智能体 crate，依赖冲突按 §0.2 显式对齐解决。
- `grok-build-main` 原仓库暂保持只读归档，未自动删除。

---

## 1. 背景与目标

### 1.1 背景

目前 Markd 已经完成了 MarkdAI 标签页、ACP 客户端和模型配置界面，`markd-agent` 也已完成：

- 裁剪掉 TUI，保留完整 agent 运行时（85 个 crate）；
- 模型层支持 OpenAI Chat / OpenAI Responses / Anthropic Messages 三种协议；
- 三种 provider 原生联网搜索（hosted web search）均已打通；
- 内部 crate 全部改名 `markd-ai-*`；
- 已做过 Kimi 实机单轮、多轮与三种协议冒烟。

但代码仍然放在 `grok-build-main` 仓库里，Markd 通过 `MARKD_AGENT_BIN`、手动拷贝到 `~/.markd/agent/bin` 或打包脚本参数才能找到 `markd-agent`。这带来三个问题：

1. 两个仓库割裂：Markd 的代码不完整，构建和打包依赖仓库外部的 `grok-build-main` 路径；
2. 开发者只运行 `cargo run -p markd` 时，如果本机没有额外编译/安装 `markd-agent`，MarkdAI 仍无法工作；
3. 安装包只有在额外传入二进制时才会内置智能体，尚未形成“构建 Markd = 自带智能体”的单一事实来源。

### 1.2 目标（本次要达成的结果）

1. 把 `grok-build-main` 里保留的全部智能体 crate 迁移到 `markd` 仓库内，Markd 仓库成为唯一源码仓库；
2. 运行 Markd（开发模式和安装后的 App）即可直接使用 MarkdAI，用户不需要手动安装、下载或配置 `markd-agent`；
3. 三种发布平台（macOS / Windows / Linux）的安装包都自动包含对应平台的 `markd-agent`；
4. 保留智能体现有的 85 个 crate 结构、能力和 `markd-ai-*` 命名，不重新写一遍；
5. 不破坏 Markd 现有的 44 个 crate 的依赖图、构建速度与许可证约束。

### 1.3 非目标（本次不做）

- 不把 85 个智能体 crate 直接静态链接进 Markd GUI 进程（原因见 §5.1）；
- 不把两套 Cargo workspace 强行合并成一个（原因见 §3.3 和 §10）；
- 不重写 ACP 协议、不重写 MarkdAI UI、不更改模型配置与 key 存储格式；
- 不在本次顺便清理 `grok-build-main` 的历史提交（历史归档方式见 §8 Phase 4）。

---

## 2. 现状盘点

### 2.1 两个仓库的体量

| 项目 | 仓库根 | crate 数 | 说明 |
| --- | --- | --- | --- |
| Markd | `markd/` | 44 | 根 workspace：`members = ["crates/*"]`，edition 2024，许可证 PolyForm-Noncommercial-1.0.0 |
| MarkdAI 智能体 | `grok-build-main/` | 85 | 71 个 `crates/codegen/*`、12 个 `crates/common/*`、1 个 `crates/build/*`、1 个 `prod/mc/*`；其中 `markd-ai-agent-bin` 产出二进制 `markd-agent` |

智能体源码约 55MB、2400+ 个 `.rs` 文件，直接移动即可，不需要逐文件改写业务逻辑。

### 2.2 Markd 当前如何找到 `markd-agent`

`crates/markd-acp/src/markd_ai.rs::resolve_agent_command()` 当前的查找顺序：

1. 环境变量 `MARKD_AGENT_BIN`；
2. 可执行文件同目录的 `markd-agent(.exe)`；
3. macOS：`.app/Contents/Resources/agent/markd-agent`（以及上一级回退路径）；
4. `~/.markd/agent/bin/markd-agent`；
5. PATH 里的 `markd-agent`。

启动时 Markd 用 ACP stdio 协议把 `markd-agent` 作为子进程拉起，并把 `MARKD_AI_HOME` / `GROK_HOME` 指向 `~/.markd/agent`。目前 `~/.markd/agent/bin/markd-agent` 还保留着一份手工拷贝的 debug 二进制，这正是迁移后要消除的“隐式外部依赖”。

### 2.3 智能体对构建环境的要求

- **protoc**：`markd-ai-tools-api` 通过 `markd-ai-proto-build` 调 `tonic_prost_build`，编译依赖 `PROTOC`（当前本机在 `~/.markd-tools/protoc-29.3/bin/protoc`）。这是迁移后必须让脚本/CI 自动解决的环境依赖。
- **git patch**：`grok-build-main/Cargo.toml` 有 `[patch.crates-io] async-openai = { git = "https://github.com/our-forks/async-openai.git", rev = "..." }`，必须随智能体 workspace 一起保留。
- **许可证**：智能体各 crate 的 `Cargo.toml` 是显式 `license = "Apache-2.0"`（不继承 Markd 的 PolyForm 许可证），迁移后必须保持 Apache-2.0 声明与相应 LICENSE/NOTICE 文件。

### 2.4 迁移前已发现的依赖冲突

Markd 根 `Cargo.toml` 已有 85 个 `[workspace.dependencies]`，智能体有 270 个；同名 17 个，其中真正有差异的关键项：

| 依赖 | Markd | 智能体 | 冲突影响 |
| --- | --- | --- | --- |
| `toml` | 1.2.3 | 0.9 | **主版本冲突**，API 不同 |
| `zip` | 2.2 | 3 | **主版本冲突** |
| `zstd` | 0.14.6 | 0.13 | **主版本冲突** |
| `image` | 默认关闭，features 含 webp 等 | 默认关闭，空 features | 可直接统一 |
| `arboard` / `base64` / `chrono` / `regex` / `serde` / `serde_json` / `sha2` / `syntect` / `tar` / `unicode-segmentation` / `uuid` | 版本号不同但 semver 兼容 | — | 统一版本影响可控 |

另外两套 workspace 的 profile、lints 也不一致：智能体根有 `[workspace.package] license = "Apache-2.0"`、`[profile.dev] panic = "abort"`、`[profile.release] panic = "abort"` 等；Markd 有自己的 dev/release 优化配置，且没有 `[workspace.lints]`。

这些冲突直接决定了下面的方案选择。

---

## 3. 推荐方案：同仓双 Workspace + ACP 子进程 + 随包内置二进制

### 3.1 总体结构

在 `markd` 仓库根下新增 `agent/` 目录，把 `grok-build-main` 的智能体相关文件**原样搬进去**，并在 `agent/` 内部保留它自己的 Cargo workspace：

```text
markd/
├── Cargo.toml                     # Markd 根 workspace，新增 exclude = ["agent"]
├── Cargo.lock                     # 只服务 Markd 的 44 个 crate，不变
├── crates/                        # Markd 原有 44 个 crate，不搬
├── docs/
│   ├── MARKD_AGENT_NATIVE_INTEGRATION.md   # 本文档
│   └── agent/
│       ├── MARKD_AGENT_DESIGN.md           # 原设计文档迁入
│       └── crate_rename_map.tsv            # 原改名映射表迁入
├── packaging/                     # mac / windows / linux 打包配置
├── scripts/
│   ├── package-macos.sh           # 扩展：构建并内置 markd-agent
│   └── build-agent.sh             # 新增：开发/CI 通用构建脚本
├── xtask/                         # 新增：统一开发/构建/打包入口（不从属于 crates/*）
└── agent/                         # 智能体源码，自身就是一个独立 workspace
    ├── Cargo.toml                 # 原 grok-build-main 根 Cargo.toml（保留 patch / lints / profile）
    ├── Cargo.lock                 # 智能体独立 lock，随迁移生成并提交
    ├── crates/
    │   ├── build/
    │   ├── codegen/               # 含 markd-ai-agent-bin（产出 markd-agent）
    │   └── common/
    ├── prod/mc/markd-ai-chat-proxy-types/
    ├── scripts/acp_smoke.py       # 随迁，改为从 target 查找二进制
    ├── LICENSE / THIRD-PARTY-NOTICES.md
    └── README.md                  # 说明来源、构建方式、与 Markd 的关系
```

Markd 根 `Cargo.toml` 只需要加一行：

```toml
[workspace]
resolver = "2"
members = ["crates/*"]
exclude = ["agent", "xtask"]
```

### 3.2 为什么保留独立 workspace，而不是塞进 Markd 根 workspace

1. **依赖冲突隔离**：`toml 0.9 vs 1.2.3`、`zip 2.2 vs 3`、`zstd 0.13 vs 0.14.6` 三个主版本差异如果强行放进同一个 workspace，要么改 3 个智能体 crate 的依赖版本并回归（风险大），要么降级 Markd 的依赖（影响编辑器已有功能）。独立 workspace 让两个 `Cargo.lock` 各管各的，零回归。
2. **许可证隔离**：智能体整体是 Apache-2.0，Markd 是 PolyForm-Noncommercial-1.0.0。独立 workspace 保留自己的 `[workspace.package] license`，不会因为 Cargo workspace 继承规则出现许可证混用。
3. **构建环境隔离**：智能体需要 `protoc`，Markd 不需要。独立 workspace 保证 `cargo build -p markd` / `cargo test -p markd-ui` 等原有日常命令完全不感知 protoc，不破坏现有开发与 CI。
4. **编译时间和增量隔离**：智能体 85 个 crate 是一棵很重的依赖树；独立 target 目录避免 Markd 的日常小改触发智能体重编译，也避免两套 profile（`panic = abort` vs unwind、opt-level 策略）互相掣肘。
5. **上游对齐方便**：未来需要和原 grok-build 上游做 diff/同步时，`agent/` 内部结构与原仓库一致，迁移成本最低。

### 3.3 这个方案怎么满足“只要运行我们的项目就能运行智能体”

分三层保证：

1. **仓库完整性**：智能体全部源码在 `markd/agent/`，不再依赖 `grok-build-main` 路径；
2. **开发者入口**：新增根目录 `xtask`，提供 `cargo xtask run`（= 先构建 `markd-agent` 到 `target/debug/markd-agent`，再 `cargo run -p markd`）作为标准开发命令；`scripts/build-agent.sh` 可在任意 shell 单独构建并放置二进制；
3. **发布包完整性**：macOS / Windows / Linux 打包脚本统一先构建 `markd-agent`，再放进安装包固定位置；运行时由 Markd 自动按顺序定位，用户只需要启动 Markd、打开 MarkdAI 标签页。

> 说明：`cargo run -p markd` 单独使用时，只要本机之前用 `cargo xtask run` 或 `scripts/build-agent.sh` 构建过一次 `target/debug/markd-agent`，也能直接工作（现有同目录查找规则就会命中）。首次克隆后的推荐命令是 `cargo xtask run`。

---

## 4. 代码迁移方案

### 4.1 迁移内容清单

从 `grok-build-main` 迁入 `markd/agent/`：

| 来源（grok-build-main） | 去向（markd） | 备注 |
| --- | --- | --- |
| `Cargo.toml` | `agent/Cargo.toml` | 保持 members、`[patch.crates-io]`、`[workspace.dependencies]`、`[workspace.package]`、`[profile.*]`、`[workspace.lints]` 原样；仅确认 `members` 路径仍相对 `agent/` 正确 |
| `Cargo.lock` | `agent/Cargo.lock` | 迁移后重新 `cargo check` 确认 lock 与改名后的包一致并提交 |
| `crates/` | `agent/crates/` | 包含 `build`、`codegen`、`common` 共 84 个 crate（含 `markd-ai-agent-bin`） |
| `prod/` | `agent/crates/markd-ai-chat-proxy-types` | 已随目录扁平化并入 `agent/crates/` |
| `.cargo/config.toml` | **不整份复制**，按需合并 | 原文件内含大量 xAI 内部构建参数；只保留智能体编译确实需要的项，避免污染 Markd 的 linker 参数；若确认不需要则不迁 |
| `rust-toolchain.toml` | 不复制到根 | Markd 已有自己的工具链配置；`agent/` 内如需要可保留一份，但需确认与 Markd 工具链版本一致（均为 1.94.0 则无冲突） |
| `scripts/acp_smoke.py` | `agent/scripts/acp_smoke.py` | 默认二进制路径改为相对 `agent/` 或参数传入 |
| `docs/MARKD_AGENT_DESIGN.md` | `docs/agent/MARKD_AGENT_DESIGN.md` | 改为 Markd 文档树归档 |
| `docs/crate_rename_map.tsv` | `docs/agent/crate_rename_map.tsv` | 历史映射留档 |
| `LICENSE`、`THIRD-PARTY-NOTICES.md` | `agent/` 下保留 | Apache-2.0 合规材料不删 |
| `README.md` | 精简后写 `agent/README.md` | 去掉 grok TUI 的旧说明，写明“Markd 内置智能体、独立 workspace、如何构建与冒烟” |

不迁入的内容：

- 原仓库 `README`、CI、Bazel/内部发布脚本、`docs/` 中与 Markd 无关的内部文档；
- 原来已删除的 19 个 TUI crate（P1 已清理，不在本次范围）；
- `target/`、本地日志、个人环境配置。

### 4.2 迁移方式与历史

两个仓库目前是不同的 git 仓库，推荐：

- **采用快照迁移 + 来源记录**：在一个独立提交里把上述目录复制到 `markd/agent/`，提交信息写明来源仓库 commit（当前为 `abded61`）与“原样迁移、不改逻辑”；
- 如果希望保留原 git 历史，可改用 `git subtree add --prefix agent <grok-build-main-path> markd-agent --squash`；但当前两者历史风格不同且旧仓库含大量已删 TUI/内部内容，**推荐快照方式**，降低仓库体积和冲突风险；
- 迁移提交后，`grok-build-main` 停止作为开发入口：在它的 `README` 标记“已迁移至 markd/agent，本仓库仅作历史归档”，待验收通过后可由用户决定归档或删除该目录。

### 4.3 迁移时的路径修正

迁移后需要确认的点：

1. `agent/Cargo.toml` 的 `members` 路径（原 `crates/...`、`prod/mc/...` 不变，因为目录结构原样保留）；
2. 各 crate 内 `include_str!` / `include_bytes!` 相对路径基于各自 crate 目录，目录整体搬迁后相对关系不变，理论上零修改；迁移后用 `cargo check --manifest-path agent/Cargo.toml -p markd-ai-agent-bin` 验证；
3. 原 `markd-ai-proto-build` 的 `.proto` include 路径若用 `CARGO_MANIFEST_DIR` 相对定位，搬迁后仍有效；若有仓库根相对路径需逐一修正；
4. `markd_ai.rs` 的路径注释/文档中提到 `grok-build-main` 的地方同步改为 `agent/`。

---

## 5. 原生启动设计

### 5.1 进程模型：保留 ACP stdio 子进程

**推荐继续由 Markd 主进程通过 ACP stdio 拉起 `markd-agent` 子进程**，不把智能体运行时链接进 egui 进程。原因：

1. 现有 Markd ACP 客户端、会话恢复、流式渲染已是成熟链路，`markd-agent` 本身就是 ACP 服务端，进程边界与协议边界清晰；
2. 智能体内部有 `tokio` runtime、85 个 crate、文件监听、沙箱、PTY/终端等复杂状态，放进 GUI 进程会带来退出清理、panic 互相影响、tokio runtime 与 egui 事件循环耦合等风险；
3. 子进程崩溃时 Markd 只需要重连 ACP（现有 `reconnect_from_disk` 已支持），不会拖垮编辑器；
4. 随包内置二进制后，用户体验上仍然是“打开 Markd 即用智能体”，不需要感知进程模型。

这里的“原生启动”定义为：**源码在 Markd 仓库内统一维护、由 Markd 的构建/打包流程自动产出并内置、Markd 启动后自动定位并拉起，无需任何外部安装或手工路径配置**。

### 5.2 二进制查找顺序（改造 `resolve_agent_command`）

建议从“手工安装兼容优先”改为“内置优先、外部覆盖最低”：

| 优先级 | 位置 | 适用场景 |
| --- | --- | --- |
| 1 | 环境变量 `MARKD_AGENT_BIN` | 测试/开发覆盖；必须保留 |
| 2 | 可执行文件同目录 `markd-agent(.exe)` | 开发构建：`target/debug/markd` 与 `target/debug/markd-agent` 同目录 |
| 3 | macOS：`Contents/Resources/agent/markd-agent` | `.app` 安装包内置 |
| 4 | Windows：`<exe_dir>\agent\markd-agent.exe`（同时保留 `<exe_dir>\markd-agent.exe` 兼容） | NSIS 安装包内置 |
| 5 | Linux：`<exe_dir>/../lib/markd/agent/markd-agent`、`/usr/lib/markd/agent/markd-agent`、可执行文件同目录 `agent/markd-agent` | deb/rpm 安装与 tar.gz 解压即用 |
| 6 | `~/.markd/agent/bin/markd-agent` | 兼容历史手工安装；内置二进制存在时不会被走到 |
| 7 | PATH 中的 `markd-agent` | 最后兜底（开发者自行全局安装） |

实现时保持返回 `String` 的现有接口不变，新增 Linux 候选路径和 Windows `agent` 子目录候选，并对每个候选 `is_file()` 校验；错误提示中列出查找过的路径，便于排查。

### 5.3 启动时序

```text
用户启动 Markd
  → 打开 MarkdAI 标签页（现有逻辑）
  → MarkdApp::markd_ai_view 首次 ensure_initialized()（生成 ~/.markd/agent 下 settings/config.toml/acp/config.json）
  → AcpPanel::reconnect_from_disk() → AcpRuntime 以 resolve_agent_command() 启动子进程
  → 注入 envs: MARKD_AI_HOME=<home>/agent, GROK_HOME=<home>/agent, MARKD_AGENT_LOG=warn,
             settings.env_key = 加密文件中的 API Key
  → markd-agent 通过 ACP initialize/session/new/prompt 与 Markd 交互
```

关键点：

- 会话、配置、API Key 目录保持 `~/.markd/agent/` 不变，迁移不会丢用户已有数据和设置；
- 内置二进制优先后，旧 `~/.markd/agent/bin/markd-agent` 不再被默认使用，但保留兼容回退；建议在启动后首次加载新内置二进制时，可显示一次轻量提示或在设置页展示当前二进制路径（可选，不在本次必须项）；
- 安装包升级自带新 `markd-agent`，不再需要用户手工覆盖 `~/.markd/agent/bin/markd-agent`。

### 5.4 离线/首次运行行为

- 第一次打开 MarkdAI 时，现有 `ensure_initialized()` 生成默认 Kimi 配置；用户填入 API Key 即可使用。
- 用户未配置 API Key 时，MarkdAI 页面仍然可以打开、展示配置入口和错误提示，不崩溃；这与当前行为一致。
- `markd-agent` 二进制缺失（例如用户删除了内置资源）时，ACP 连接失败并在面板给出错误；可在错误信息里补一句“请重新安装 Markd”以改善体验（可选）。

---

## 6. 构建、开发与打包设计

### 6.1 工具链与 protoc

- Markd 与智能体均要求 Rust 1.94.0 左右（当前两仓库工具链版本一致，迁移时核对一次）；
- 新增 `scripts/ensure-protoc.sh`（或由 `xtask` 内置）：
  - 优先读 `PROTOC` 环境变量；
  - 不存在时自动下载固定版本 `protoc-29.3` 到 `~/.markd-tools/protoc-29.3/` 并校验（macOS/Linux/Windows 对应平台包）；
  - CI 里可预装/缓存该目录，避免每次下载。
- 智能体构建统一走 `agent/Cargo.toml`，使用独立 target 目录 `target/agent`（避免与 Markd 的 `target/` 混用导致 profile/指纹互相影响）。

### 6.2 开发入口：`xtask`

在 Markd 仓库新增 `xtask/`（独立小 crate，不属于 Markd `crates/*`，也不属于 `agent/`；在 Markd 根 `.cargo/config.toml` 增加别名 `xtask = "run --manifest-path xtask/Cargo.toml --"`，让 `cargo xtask ...` 可用），提供：

| 命令 | 行为 |
| --- | --- |
| `cargo xtask build-agent [--release]` | 先确保 protoc，再 `cargo build --manifest-path agent/Cargo.toml -p markd-ai-agent-bin --bin markd-agent [--release]`，并把产物放到 `target/<profile>/markd-agent`（`target/debug/markd-agent` 或 `target/release/markd-agent`） |
| `cargo xtask run` | 相当于 `build-agent`（debug） + `cargo run -p markd`；开发者一条命令即可启动带智能体的 Markd |
| `cargo xtask agent-smoke` | 调用 `agent/scripts/acp_smoke.py`，默认二进制取 `target/debug/markd-agent` |
| `cargo xtask package` | 按当前平台调用打包脚本（内部先构建 release agent，再调用现有打包流程） |

如果不希望引入 `xtask`，等价替代是 `scripts/build-agent.sh` + `scripts/dev-run.sh`；推荐 `xtask` 是因为跨平台参数处理、环境变量注入、错误提示用 Rust 写更稳，也便于后续扩展。

> 如果评审认为必须保留“只敲 `cargo run -p markd` 就自动编出 agent”，另一个可选增强是：Markd 启动时在 debug 构建下发现 `target/debug/markd-agent` 不存在，则提示用户执行 `cargo xtask build-agent` 或弹出引导；不建议在 Markd 的 `build.rs` 里隐式调用嵌套 cargo（会拖慢每次编译、容易与 Cargo 锁冲突、CI 行为难控）。推荐以 `cargo xtask run` 作为标准开发入口。

### 6.3 三平台打包

统一约定：安装包把 `markd-agent(.exe)` 放到固定资源目录，由 §5.2 解析。

| 平台 | 放置位置 | 打包改动 |
| --- | --- | --- |
| macOS | `Markd.app/Contents/Resources/agent/markd-agent` | `scripts/package-macos.sh`：构建/接收 x86_64 与 aarch64 两份 agent（或由 `MARKD_AGENT_BIN_*` 提供），用 `lipo` 生成 universal agent；无可用 agent 时默认报错（本地调试可用 `MARKD_SKIP_AGENT=1` 跳过） |
| Windows | `<安装目录>\agent\markd-agent.exe` | `packaging/windows/installer.nsi` 增加 File 指令与卸载清理；CI 先 `cargo xtask build-agent --release`（target x86_64-pc-windows-msvc），将 `target/release/markd-agent.exe` 打入安装包；`resolve_agent_command` 增加 `<exe_dir>\agent\markd-agent.exe` 候选 |
| Linux | `.deb`/`.rpm`：`/usr/lib/markd/agent/markd-agent`；`.tar.gz`：`agent/markd-agent` | `.github/workflows/release-linux.yml` 的打包段同时构建 release agent 并安装到上述路径；运行时在 `/usr/bin/markd` 场景查找 `/usr/lib/markd/agent/markd-agent`，tar 包解压场景查找可执行文件同目录 `agent/markd-agent` |

CI（`.github/workflows/release*.yml`）改造要点：

1. 三个平台打包前都需要构建 `markd-agent`，并为其准备 protoc（用 `ensure-protoc` 脚本或 Linux `apt-get install -y protobuf-compiler` + 固定版本校验）；
2. 智能体 build 可单独拆 job 或与 Markd build 在同 job 串行，先缓存 `target/agent`；注意 `cargo build --manifest-path agent/Cargo.toml` 与 Markd 构建使用不同 target 目录，缓存 key 分开；
3. 发布产物（DMG / NSIS exe / deb / rpm / tar.gz）里必须包含 agent 二进制，打包后加一步断言（检查文件存在且可执行、能 `--help` 或 ACP initialize 冒烟）；
4. 可选：在 release 打包后跑一次无环境变量的启动冒烟（临时 HOME，确认 `resolve_agent_command` 命中内置路径）。

### 6.4 二进制体积与 profile

- 当前 debug `markd-agent` 约 349MB（仅开发用，不进安装包）；release 需在迁移后实测。
- 智能体保留自己的 release 配置；打包脚本对 agent 使用 `--release`，必要时单独加 strip/symbol 配置控制安装包体积，但不得改变 Markd 自己的 release profile。
- macOS universal 包：两份架构 agent 用 `lipo` 合并；若合并失败退回 arm64 并告警（与现有脚本策略一致）。

---

## 7. 依赖、许可证与数据目录

### 7.1 依赖与 lock

- `agent/` 独立 `Cargo.lock` 提交入库；Markd 根 `Cargo.lock` 不动。
- `[patch.crates-io] async-openai` 留在 `agent/Cargo.toml`；迁移后确认离线/CI 能拉取该 git rev（必要时 vendor 到 `agent/vendor/`，作为后续可选项）。
- 两套 workspace 会各自编译共享依赖（如 tokio/serde），磁盘和 CI 时间会有所增加；这是隔离依赖冲突的代价，预计可接受。后续如果确有必要合并 workspace，前置条件是先解决 `toml`/`zip`/`zstd` 三个主版本冲突并统一 profile。

### 7.2 许可证

- `agent/` 下保留 Apache-2.0 声明与 `LICENSE`、`THIRD-PARTY-NOTICES.md`；
- Markd 根 README/许可证说明中注明：Markd 主体为 PolyForm-Noncommercial-1.0.0，`agent/` 子目录为 Apache-2.0（来自 grok-build 裁剪改造）；
- 不改写源文件里原有的版权头。

### 7.3 数据与配置目录（不变）

```text
~/.markd/agent/
├── markd_ai_settings.json     # 协议、base_url、模型、web_search 等
├── config.toml               # 生成的 markd-agent 配置（含 [features] 关闭 xAI 遥测）
├── acp/
│   ├── config.json           # 仅 markd-ai 的 ACP 配置
│   └── sessions/             # ACP 会话历史
├── api_key.json              # 本地加密存储的 API Key（不用系统钥匙串 CLI）
└── bin/                      # 历史上手工拷贝的二进制（迁移后仅作兼容回退）
```

- 环境变量 `MARKD_AI_HOME` / `GROK_HOME` 均指向 `~/.markd/agent`；`MARKD_AGENT_LOG=warn` 默认保持安静。
- 迁移不移动、不清空这些目录，已有用户的设置、会话、Key 全部继续可用。

---

## 8. 迁移执行计划（评审通过后按阶段执行）

### Phase 0：准备与冻结

1. 在 `markd` 仓库确认当前分支与干净工作区（注意保留用户未提交的 `docs/CLOUD_DRIVE_P3.md` 不动）；
2. 记录来源 commit：`grok-build-main` `abded61`；
3. 新建 `agent/` 目录骨架。

### Phase 1：源码迁入

1. 复制 `grok-build-main` 的 `Cargo.toml`、`Cargo.lock`、`crates/`、`prod/`、`LICENSE`、`THIRD-PARTY-NOTICES.md`、`scripts/acp_smoke.py` 到 `markd/agent/`；
2. 把 `MARKD_AGENT_DESIGN.md` 与 `crate_rename_map.tsv` 移到 `markd/docs/agent/`；
3. 重写精简版 `agent/README.md`；
4. Markd 根 `Cargo.toml` 增加 `exclude = ["agent", "xtask"]`；
5. `cargo check --manifest-path agent/Cargo.toml -p markd-ai-agent-bin` 并跑三种协议 ACP 冒烟，确认迁移后智能体行为与迁移前一致。

### Phase 2：原生启动与构建入口

1. 修改 `resolve_agent_command()`：补 Windows `agent/` 子目录与 Linux `/usr/lib/markd/agent`、tar 包 `agent/` 候选；保留现有回退顺序；
2. 新增 `xtask`（`build-agent` / `run` / `agent-smoke`）和 `scripts/ensure-protoc.sh`；
3. 更新 `scripts/package-macos.sh` 从仓库内 `agent/` 构建或使用 `target/agent/release/markd-agent` 并放入 `.app/Contents/Resources/agent/`；
4. 更新 `packaging/windows/installer.nsi` 和 `.github/workflows/release-windows.yml` / `release-linux.yml` 的打包流程，打包时构建并内置 agent；
5. 本地验证：删除/改名 `~/.markd/agent/bin/markd-agent` 后，用 `cargo xtask run` 和本地打包 App 各启动一次，确认 MarkdAI 能连上智能体并完成一次对话与联网搜索。

### Phase 3：测试与文档

1. 运行 Markd 现有相关测试（`cargo test -p markd-acp -p markd-ui-acp`、MarkdAI tab 测试）+ 智能体冒烟（Responses / Anthropic / Chat、Anthropic hosted 多轮）；
2. 更新根 `AGENTS.md`（新增 `agent/`、`xtask` 说明，不复制智能体内部细节）、`README` 构建/打包说明；
3. 在 `docs/agent/` 补充“从 grok-build-main 迁移”的来源与映射记录。

### Phase 4：旧仓库收尾

1. 在 `grok-build-main` 的 `README` 标明已迁移至 `markd/agent`（来源 commit `abded61`），不再作为构建入口；
2. 待用户确认后，归档或删除 `grok-build-main` 中的源码副本（建议先保留只读归档至少一个版本周期）；
3. 从本机删除手工放置在 `~/.markd/agent/bin/markd-agent` 的旧二进制（可保留为空目录或删除），确认 Markd 只靠内置路径工作。

### 回滚策略

- Phase 1~3 的每一项改动都在独立提交中，可单独 revert；
- 在 Phase 3 验收通过前，不删除 `grok-build-main`，随时可以回退到“外部二进制 + `MARKD_AGENT_BIN`”模式；
- Markd 根 workspace 的依赖和 lock 不受迁移影响，回滚不会波及编辑器功能。

---

## 9. 验收清单

- [ ] 全新克隆 `markd` 仓库后，不访问 `grok-build-main` 目录即可完成智能体构建；
- [ ] `agent/` 下 `cargo check --manifest-path agent/Cargo.toml --workspace` 通过；
- [ ] `cargo xtask run` 一条命令完成 agent 构建并启动 Markd；MarkdAI 标签页能连接智能体并完成对话；
- [ ] 删除 `~/.markd/agent/bin/markd-agent`、清空 `MARKD_AGENT_BIN` 后，本地打包的 `.app` 里的 MarkdAI 仍能工作（命中内置路径）；
- [ ] macOS DMG / Windows 安装包 / Linux deb·rpm·tar.gz 内均包含 `markd-agent`，且无手工拷贝步骤；
- [ ] 三种协议冒烟通过：OpenAI Responses（含 hosted web_search）、Anthropic Messages（含 hosted web_search 与多轮工具块回放）、OpenAI Chat；
- [ ] Markd 常规开发命令（`cargo check --workspace`、`cargo test --workspace`、`cargo run -p markd`）不因迁入 `agent/` 而要求 protoc 或编译 85 个智能体 crate；
- [ ] 许可证文件与声明齐全：`agent/` 保持 Apache-2.0，Markd 根许可证说明注明子目录例外；
- [ ] 原 `grok-build-main` 不再被文档或脚本引用（除历史归档说明外）。

---

## 10. 备选方案对比与待确认决策

### 10.1 方案对比

| 方案 | 做法 | 优点 | 缺点 | 结论 |
| --- | --- | --- | --- | --- |
| **A. 同仓嵌套 workspace（推荐）** | `agent/` 独立 Cargo workspace，独立 lock，Markd 根 `exclude`；ACP 子进程 + 随包二进制 | 零依赖/许可证冲突；不拖慢 Markd 日常构建；上游结构保留完整；迁移快、回滚容易 | 两个 lock/target；首次需要 `xtask` 或脚本构建 agent；源码同仓但非同一 Cargo workspace | **推荐** |
| B. 单 workspace 完全合并 | 85 个 crate 全部并入 Markd 根 workspace，合并 270 个依赖，解决 3 个主版本冲突与 profile/lints 冲突 | `cargo build --workspace` 一把梭；单一 lock | 冲突改造量和回归风险大（`toml`/`zstd`/`zip`），Markd 日常构建与 CI 必须装 protoc、编译量暴涨，许可证边界需要逐 crate 处理 | 暂不推荐；作为远期可选演进 |
| C. 智能体库直接链接进 Markd 进程 | 把 `markd-ai-shell` 等作为依赖编进 `markd` 二进制，进程内运行 | 单一二进制、绝对“原生” | 85 crate 依赖图进入 egui 进程；tokio/沙箱/终端/文件监听与 GUI 生命周期耦合；panic 互相影响；改动量巨大 | 不推荐 |
| D. 继续双仓库，只改打包脚本下载二进制 | 源码留在 `grok-build-main` | 不动 Markd | 不满足“源码迁入 Markd / 不再依赖原项目”的核心要求 | 不满足需求 |

### 10.2 需要您确认的决策点

1. **是否接受“嵌套 workspace + ACP 子进程 + 随包内置二进制”作为“原生启动”的定义？**
   这是推荐方案 A 的核心；用户体验是“打开 Markd 即用”，但技术上仍是 Markd 拉起内置子进程。
2. **开发入口是否接受 `cargo xtask run`（或 `scripts/dev-run.sh`）作为标准命令？**
   若您要求“不改命令，只敲 `cargo run -p markd` 也自动构建 agent”，需要接受在 Markd 构建期隐式调用嵌套 cargo 带来的复杂度和编译耗时；请确认偏好。
3. **旧仓库处理方式**：迁移验收通过后，`grok-build-main` 是保留只读归档，还是直接从本机删除？
4. **`agent/` 目录命名**是否 OK？（备选：`crates/agent/`、`markd-agent/`；推荐根目录 `agent/`，与 Markd 的 `crates/` 明确区分，且天然满足根 workspace `exclude`。）
5. **Windows / Linux 是否本轮就纳入 CI 内置打包**，还是先完成 macOS 本地验收、三平台 CI 作为紧随其后的第二阶段？（推荐一次设计到位，实施时按平台逐项验证。）
