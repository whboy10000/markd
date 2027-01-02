# markd-agent 登录 / 认证 / 令牌清理方案

> 目标：把随 `markd-agent` 一起编译的 xAI 账号体系（登录流程、令牌刷新、`auth.json`、托管配置、账号类扩展等）彻底移除，只保留「Markd 注入环境变量 API Key → 模型请求带 Bearer」这一条最小凭据链路。
>
> 结论先说：**`markd-ai-login` 和 `markd-ai-cloud-config` 可以整体删除，但需要先把它在 `markd-ai-shell` 里的 73 个非测试文件引用（主要是 xAI 账号功能）清掉或替换成静态 API Key 模型**；建议按 5 个阶段推进，总工作量约 1.5–2 周（单人）。

---

## 1. 结论与推荐路线

| 方案 | 做法 | 工作量 | 结果 |
| --- | --- | --- | --- |
| **A（推荐）彻底清理** | 删 `markd-ai-login` + `markd-ai-cloud-config`，砍掉依赖登录态的 xAI 功能，凭据统一为模型级 `api_key` / `env_key` | 约 1.5–2 周 | 零登录、零令牌、零 `auth.json`；crate 数、二进制体积、依赖树都明显缩小 |
| B（保守兜底）只封口 + 瘦身 | 只做阶段 1、2：封死登录入口，删掉以登录态为前提的扩展/上传/远端功能，暂不删 `markd-ai-login` | 约 3–5 天 | 运行期不会走任何登录路径，但 login crate 仍随包编译 |

---

## 2. 现状

### 2.1 Markd 实际使用的唯一凭据链路

Markd 从来不走 xAI 登录，凭据链路如下（可对照 `crates/markd-acp/src/markd_ai.rs`、`crates/markd-acp/src/runtime.rs`）：

```
MarkdAI 设置页
  → API Key 存入 Markd 本机加密文件（~/.markd/agent/api_key.json，markd-auth，不用系统钥匙串）
  → 生成 ~/.markd/agent/config.toml：
        [models] default = "markd-main"
        [model_providers.markd] protocol / base_url / env_key = "KIMI_API_KEY"（或其它变量名）
        [model.markd-main] model_provider = "markd" / model / context_window / ...
        [features] telemetry = false / managed_config = false / image_gen = false / video_gen = false
  → 拉起 markd-agent 子进程时，把 API Key 以 env_key 同名环境变量注入（runtime.rs::build_agent_envs）
  → agent 侧 resolve_credentials() 命中 model.own_credential()（api_key 或 env_key 环境变量）
  → 请求直接带 Authorization: Bearer <key>
```

**这条链路完全不经过 `markd-ai-login`**，清理时只需要保住它。

### 2.2 `markd-ai-login` 不只是「登录」

`agent/crates/markd-ai-login`：49 个 `.rs` 文件，约 2.82 万行（其中约 1.88 万行非测试文件 + 约 0.93 万行测试）。

| 模块 | 行数（约） | 职责 | 清理后是否还需要 |
| --- | --- | --- | --- |
| `flow.rs` | 2133 | 浏览器回环 / 设备码 / 非交互登录主流程、`ensure_authenticated`、`perform_logout` | 不需要 |
| `manager.rs` + `manager/` | 2032+ | `AuthManager`：凭据缓存、主动刷新、锁、刷新链、恢复 | 不需要 |
| `credential_provider.rs` | 1257 | 给上传/OTel/工具等 xAI 请求提供动态 Bearer | 不需要 |
| `recovery.rs` | 973 | 401/403 恢复策略（`AuthRemedy`、重试链） | 不需要 |
| `attribution.rs` | 890 | xAI 请求归因（deployment / client 标识） | 不需要 |
| `device_code.rs` / `oidc/` | 840+ | 设备码、OIDC 授权码 + PKCE | 不需要 |
| `config.rs` | 730 | `GrokComConfig`（xAI 登录端点、OIDC/OAuth2、`preferred_method`、`force_login_team`、`disable_api_key_auth` …） | 不需要 |
| `storage.rs` | 646 | `auth.json` 读写、`store_api_key` / `read_api_key` | 不需要 |
| `auth_provider.rs` / `credential_provider.rs` 中的 provider | 592 | 外部凭据命令 `[model.*] auth_provider` + 令牌缓存 | 不需要（Markd 只用 `env_key`） |
| `model.rs` | 535 | `GrokAuth` / `AuthMode`（WebLogin / Oidc / External / ApiKey） | 不需要 |
| `api_key_probe.rs` | 427 | `xai.api_key` 可用性探测 | 不需要 |
| `single_flight.rs` | 345 | 交互登录单飞互斥 | 不需要 |
| `external_auth.rs` / `pre_tui.rs` / `side_call_bearer.rs` / `grok_auth_credentials.rs` / `jwt.rs` / `token_type.rs` / `meta.rs` / `token_output.rs` / `error.rs` | 合计约 1100 | 外部 auth 命令、CLI 预登录、xAI 直连 Bearer、JWT 解析、`AuthMeta` / `GateInfo` | 不需要 |
| `lib.rs` | 82 | 大量 `pub use` | 整 crate 删除 |

### 2.3 谁在引用它

**Cargo 依赖（唯一的两个）**

```text
markd-ai-agent-bin (bin: markd-agent)
  └── markd-ai-shell
        ├── markd-ai-login        （直接依赖 + test-support feature）
        └── markd-ai-cloud-config （间接依赖 markd-ai-login）
              └── markd-ai-login
```

`markd-ai-telemetry` 不依赖 login crate，只在 `src/logs/debug_log.rs` 的日志过滤常量里写了 `markd_ai_login=debug`。

**源码引用规模（`markd-ai-login` 仓库外）**

- `markd-ai-shell` + `markd-ai-cloud-config`：**73 个非测试文件 + 20 个测试文件**直接写 `markd_ai_login::`。
- `markd-ai-shell` 非测试代码里 `auth_manager` 出现 **550 次**。
- 高频符号（全仓库）：

| 符号 | 次数 | 符号 | 次数 |
| --- | --- | --- | --- |
| `GrokAuth` | 171 | `AuthProviderRef` | 15 |
| `AuthManager` | 90 | `XAI_OAUTH2_ISSUER` | 13 |
| `refresh`（`refresh_chain` 等） | 87 | `attribution` | 12 |
| `GrokComConfig` | 43 | `PreferredAuthMethod` | 9 |
| `AuthMode` | 35 | `AuthProviderConfig` | 7 |
| `credential_provider` | 19 | `LoginTransportOverride` | 5 |
| `backend`（AuthBackend / ActiveAuthBackend） | 15 | `recovery` / `single_flight` / `token_type` | 各 3–5 |

**引用最重的文件（非测试）**

| 文件 | `auth_manager` 次数 | 主要用途 |
| --- | --- | --- |
| `agent/mvp_agent/agent_ops.rs` | 76 | 会话创建/采样配置/远端 settings、登录后同步、api_key_provider |
| `agent/app.rs` | 56 | `run_stdio_agent`（启动建 AuthManager + 主动刷新）、`run_headless` 登录流程 |
| `upload/trace.rs` | 53 | trace 上传到 xAI 存储 |
| `agent/mvp_agent/acp_agent.rs` | 36 | `authenticate` 处理器（`run_auth_flow` / `run_auth_flow_with_stderr_bridge`） |
| `agent/remote_config/manager/mod.rs` | 29 | 远端 models catalog / settings 拉取 |
| `extensions/bundle.rs` | 22 | 子智能体 bundle 云端同步 |
| `agent/mvp_agent/mod.rs` | 20 | `MvpAgent` 持有 `auth_manager`、`interactive_auth`、tier 门禁、`AuthMeta` |
| `agent/init.rs` | 19 | 启动预取 settings / models、登录/登出、托管策略 |
| `session/persistence.rs` / `sampler_turn.rs` / `remote/client.rs` / `feedback_client.rs` / `upload/gcs.rs` | 各 12–18 | 持久化/重试、401 恢复、远端接口、反馈、GCS 上传 |
| `extensions/share.rs` / `session_admin.rs` / `leader/server.rs` | 各 7–10 | 会话分享、会话管理、leader 服务 |

### 2.4 已经做了一半 / 已经关掉的开关（可直接利用）

- **对外已经不暴露登录方式**：`markd-ai-shell/src/agent/auth_method.rs::build_auth_methods` 已经被改成直接返回空列表（参数全被 `let _ = (...)` 吞掉），说明「不向 ACP 客户端暴露 authMethods」的方向已定，只是残留代码还在编译。
- **xAI 功能已全部关闭**：`agent/crates/markd-ai-agent-bin/src/main.rs` 强制 `telemetry = Disabled`、`managed_config = false`、`image_gen = false`、`video_gen = false`，且 `config.toml` 由 Markd 生成时也写了同样 4 个 `false`。
- **Markd 客户端不调任何 `x.ai/*` 扩展**：`crates/markd-acp` 与 `crates/markd-ui-acp` 中无 `x.ai/` 调用、不消费 `authMeta`；`markd-ui-acp/src/panel.rs` 只在 `auth_methods` 非空时显示一行「登录方式：…」提示，清理后空列表下自然不显示。
- **启动不强制登录**：`run_stdio_agent` 只创建 `AuthManager` → `start_proactive_refresh()`（无 `auth.json` 时实质空转）→ `ensure_managed_policy_present()`（`managed_config=false` 时直接返回）→ `resolve_boot_startup_settings()`（会尝试拉远端 settings/models，失败则放行）。
- **401 恢复、外部 auth provider、`x.ai/auth/*` 扩展**：Markd 场景下永远走不到，属于纯死代码，但仍在编译。

---

## 3. 目标形态：最小静态凭据模型

### 3.1 五条规则

1. **凭据只来自模型配置**：`[model.<id>] api_key` 或 `env_key = "VAR"` 指向的环境变量（Markd 在拉起子进程时注入）。不存在 `auth.json`、全局登录态、会话令牌、`XAI_API_KEY` 兜底。
2. **一个模型一个凭据**：请求时直接拼 `Authorization: Bearer <key>`。没有主动刷新、没有单飞锁、没有跨进程凭据锁、没有 401 自动恢复。
3. **失败语义简单化**：401/403 直接作为本轮错误返回给 Markd（提示检查 API Key），不重试、不清凭据、不切后端。
4. **ACP 协议层无认证**：`initialize` 返回空 `authMethods`；不实现 `authenticate`（`method_not_found`）；删除全部 `x.ai/auth/*`、`x.ai/getApiKey`、`x.ai/setApiKey` 扩展。
5. **配置 schema 收敛**：只保留模型 / provider / features / MCP / session 等配置；删除 `[grok_com_config]`（含 `[auth]` 别名）与 `[model.*] auth_provider` 字段；对未知字段保持容忍（现状是 `serde_ignored` 打警告、不报错，继续保留这个策略，旧 `config.toml` 才不会被升级后打挂）。

### 3.2 最小凭据解析（示意）

建议先落在 `agent/crates/markd-ai-shell/src/agent/credentials.rs`（或同目录 `config.rs` 内），不新建 crate：

```rust
/// 模型级静态凭据：只来自 config.toml 里显式写的 api_key，或 env_key 指向的环境变量。
pub(crate) fn resolve_credentials(model: &ModelEntry) -> ResolvedCredentials {
    let key = model
        .api_key
        .as_deref()
        .filter(|k| !k.trim().is_empty())
        .map(str::to_owned)
        .or_else(|| model.env_key.as_ref().and_then(EnvKeys::resolve_value));

    if key.is_none() {
        if let Some(keys) = model.env_key.as_ref().filter(|k| !k.is_empty()) {
            tracing::warn!(
                model = %model.info.model,
                env_key = %keys,
                "env_key 已配置但环境变量为空，本次请求将不带 API Key"
            );
        }
    }

    ResolvedCredentials {
        api_key: key,
        base_url: model.info.base_url.clone(),
        auth_type: markd_ai_chat_state::AuthType::ApiKey,
        auth_scheme: model.info.auth_scheme,
    }
}
```

保留不动的部分：`EnvKeys`（支持一个模型配多个候选变量名）、`ModelEntry` 的 `api_key` / `env_key` / `base_url` / `api_base_url` / `mtls_cert_dir` / `extra_headers` / `query_params`、provider hosted 搜索（`supports_backend_search`，走模型 provider 自身能力，不需要 xAI key）。

---

## 4. 清理清单

按「删除 / 替换 / 保留 / 收尾」四类组织。文件路径均相对仓库根。

### 4.1 A 类：整套删除（xAI 账号专属，Markd 永远走不到）

| # | 范围 | 位置 | 说明 |
| --- | --- | --- | --- |
| A1 | 登录 crate 本体 | `agent/crates/markd-ai-login/`（49 文件） | 整目录删除，连带根 `Cargo.toml` 的 `markd-ai-login` workspace 条目 |
| A2 | 托管配置 / 远端 settings / 远端 models catalog | `agent/crates/markd-ai-cloud-config/` 整 crate；shell 内 `agent/remote_config/`、`agent/remote_config.rs`、`agent/init.rs` 中 `settings_get` / `start_refresh_supervisor` / `managed_policy` / `LaunchProfile`；`agent/mvp_agent/agent_ops.rs` 的 `refresh_remote_settings`、`spawn_post_auth_settings`、`fetch_settings_live`；`config/reloader.rs` 的远端刷新；`util/config.rs` 的 `resolve_remote_fetch_enabled` / `set_remote_campaigns_from_settings` | `main.rs` 早已强制 `managed_config=false`，运行时本来就跳过；`remote_settings` 固定为 `None`，模型列表 = 本地 `[model.*]` + 内置 catalog |
| A3 | ACP 登录 / 认证入口 | `extensions/auth.rs`（`x.ai/auth/*` 等 10 个方法）、`extensions/auth_gate.rs`、`MvpAgent.interactive_auth`（`single_flight::AuthSingleFlight`）、`acp_agent.rs` 的 `authenticate` 处理器、`agent/auth_method.rs` 整文件（或仅保留返回空的 `build_auth_methods`） | 阶段 1 先封口（返回 `method_not_found` / 空 authMethods），阶段 4 再删文件 |
| A4 | 订阅 / tier / 账号类扩展 | `extensions/billing.rs`（billing、auto-topup）、`extensions/share.rs`（`x.ai/share_session`）、`extensions/bundle.rs`（`x.ai/bundle/*`）、`extensions/privacy.rs`、`extensions/consent.rs`、`extensions/review.rs`（GCS 上传）、`agent/subscription_check.rs`、`mvp_agent/mod.rs` 的 `enforce_grok_code_access` / `resolve_subscription_tier_for_telemetry` / `GateInfo` / `AuthMeta` 构造与上报 | 全部依赖 `require_xai_auth` 或 xAI 后端；删除时同步去掉 `extensions/mod.rs` 里的分发分支 |
| A5 | 反馈 / trace 上传 | `agent/feedback_client.rs`、`session/feedback_manager.rs`、`extensions/feedback.rs` 中 `x.ai/feedback/upload-trace` / `feedback_trace.rs`、`upload/trace.rs`、`upload/gcs.rs`、`upload/mod.rs` | 上传到 xAI GCS / proxy，带 `GrokAuth` / `AuthManager`；若保留反馈 UI，只保留本地草稿逻辑 |
| A6 | 远端接口与共享 | `remote/`（`skills_client.rs`、`client.rs`、`conversations_client.rs`、`model_source*`、`agent.rs`）、`agent/relay.rs`、`agent/session_registry_client.rs`、`heap_profile/monitor.rs` | 依赖 `GrokAuth` / `AuthManager` 调 xAI 接口；本地 skills / 本地模型目录不受影响 |
| A7 | 其他零散登录入口 | `cli_models.rs` 的 `LoggedIn` 分支、`session/slash_commands.rs` 的登录/登出/账号命令、`agent/init.rs` 的 `perform_logout` / `post_login_sync`、`inspect/` 中 `ForceLoginTeam`、`app.rs` 的 `run_headless`（CLI 专用，bin 入口只调 `run_stdio_agent`） | 删除后 agent 不再有任何触发登录流程的代码路径 |
| A8 | 凭据工厂 / OTel 凭据桥 | `credential_factory.rs`（`build_storage_client_for_proxy`、`build_bootstrap_otel_credentials`）、`lib.rs` 的 `pub mod auth { ... }` 重导出、`agent/app.rs:291 apply_otel_config` | telemetry 已禁用，删除上传/远端后这两个函数无消费者 |
| A9 | 日志过滤常量 | `markd-ai-telemetry/src/logs/debug_log.rs` 的 `FIREHOSE_BASE_DIRECTIVES` 中 `markd_ai_login=debug` | 文字清理 |

> 注意：**不要误删与账号无关的 `x.ai/*` 扩展**（`fs` / `git` / `code_nav` / `mcp` / `session_search` 等）和权限确认 `session/request_permission`——名字里带 auth 的只有 A3/A4 这些。

### 4.2 B 类：替换为静态 API Key（保留功能，需要改代码）

| # | 位置 | 改动 |
| --- | --- | --- |
| B1 | `agent/config.rs`：`GrokComConfig`、`expand_auth_alias`、`pin_login_team`、`api_key_auth_disabled`、`force_login_team_from_requirements`、`[auth]` 别名 | 删除 `AgentConfig.grok_com_config` 字段；`Config::new_from_toml_cfg` 不再做别名展开；`load_effective_config` 对未知段（旧 `~/.markd/agent/config.toml` 里可能残留的 `[grok_com_config]`）保持「忽略 + 警告」 |
| B2 | `agent/config.rs`：`ModelEntry.auth_provider: Option<AuthProviderRef>`、`effective_auth_provider()`、`resolve_credentials()`、`resolve_model_auth_facts_and_provider()`、`resolve_aux_model_sampling_config()` | 删 `auth_provider` 字段与相关分支；`resolve_credentials` 只保留 §3.2 的 `own_credential` 分支；`session_key` 参数从 `resolve_credentials` / `resolve_credentials_enforced` / `sampling_config_for_model` 等签名中移除；保留 `ModelByok` / `ModelAuthFacts`（仅用于提示，来源改为 `has_own_credentials()`） |
| B3 | `agent/mvp_agent/mod.rs` / `agent_ops.rs` | `MvpAgent` 去掉 `auth_manager`、`interactive_auth`；`prepare_sampling_config` 不再传 `session_key`；`seed_client_config` 去掉 `SessionToken` 分支；`resolve_subscription_tier_for_telemetry` 删除；`api_key_provider` 不再用 `SharedAuthKeyProvider`（Markd 只用 provider hosted 搜索，不直接调 `api.x.ai`），改为 `None` 或删字段 |
| B4 | `agent/app.rs`（`run_stdio_agent`） | 删除 `Arc::new(agent_config.create_auth_manager())`、`start_proactive_refresh`、`start_system_power_listener`、`ensure_managed_policy_present`、`apply_otel_config`；`resolve_boot_startup_settings` 简化为直接返回空 `BootstrapPrefetch` |
| B5 | `agent/init.rs` | 删除 `resolve_boot_startup_settings` 内的 settings/models 预取（`start_models_prefetch=false` 已是传入参数，直接去掉分支）；删除登出处理 |
| B6 | `session/acp_session_impl/sampler_turn.rs` + `turn.rs` + `acp_session.rs` + `tool_calls.rs`、`session/compaction.rs`、`agent/mvp_agent/agent_ops.rs` 中与 401 相关部分 | 删除 `call_with_auth_retry`（直接调用，不再捕获 401 后刷新重试）、`refresh_provider_token_pre_turn`、`try_provider_401_recovery`、`apply_auth_remedy`、`uncharged_401_park_eligible`；401 走普通错误提示（「请求被拒绝，请检查 MarkdAI 设置中的 API Key」）；`session_key` / `bearer_resolver` 参数一并删 |
| B7 | `config/reloader.rs` | 不再监听/读取 `auth.json`；配置热重载只重读 `config.toml` |
| B8 | `agent/mvp_agent/subagent_spawn.rs`、`mvp_agent/agent_ops.rs` | 删除 `SharedAuthKeyProvider(am.clone())` 两处构造 |
| B9 | `agent/auth_method.rs` 被引用的地方（`acp_agent.rs` `initialize()`、`build_auth_methods` 调用点、env key 读取） | `initialize` 固定返回空 authMethods；`read_xai_api_key_env()` 调用删除，模型 key 只走 `env_key` |
| B10 | `markd-ai-chat-state` / `markd-ai-sampling-types` 的 `AuthType` | 暂时保留枚举（只再用 `ApiKey`），后续可只留一个变体；`AuthScheme` 原样保留 |
| B11 | 测试 | 删除 20 个引用 `markd_ai_login` 的测试文件/块、`agent/crates/markd-ai-shell/tests/` 中 `test_auth_provider_command_e2e.rs`、`external_auth_conforming_provider.rs`、`test_startup_*` 等；`mvp_agent/tests.rs`、`auth_error_no_retry_tests.rs` 等改成「401 直接报错、不重试」的断言 |

### 4.3 C 类：保留不动（别误删）

| 范围 | 原因 |
| --- | --- |
| `agent/crates/markd-ai-auth`（`HttpAuth` / `AuthCredentialProvider` / `StaticAuthCredentialProvider` / bearer 中间件） | 这是 HTTP 层 trait 与 reqwest 中间件，被 `markd-ai-http` / `tools` / `memory` / `sampler` / `otel` 等 10 个 crate 依赖，与登录无关；`markd_ai_login` 只是它的一个消费者 |
| `crates/markd-auth`、`crates/markd-acp/src/markd_ai.rs`、`runtime.rs` | Markd 自己的账号体系（与 agent 无关）和 API Key 加密存储 / 环境变量注入，正是目标链路 |
| MCP 的 `mcp-credentials`（`~/.markd/agent/...` 里的 MCP 凭据存储） | 属于 MCP 连接器配置，与账号登录无关 |
| `EnvKeys`、`[model.*] api_key/env_key`、`[model_providers.*]`、`supports_backend_search`、`features.*`、`[mcp_servers.*]` | Markd 生成的 `config.toml` 依赖这些字段 |
| `session/request_permission`、工具权限确认 | 与认证无关 |
| `markd-ai-chat-state::AuthType`、`AuthScheme` | 先保留兼容，属于数据模型 |

### 4.4 D 类：依赖与文档收尾

- 根 `Cargo.toml`：删除 `[workspace.dependencies]` 中 `markd-ai-login`、`markd-ai-cloud-config` 两条。
- `agent/crates/markd-ai-shell/Cargo.toml`：删除 `markd-ai-login`、`markd-ai-cloud-config` 依赖；`test-support` feature 去掉 `markd-ai-login/test-support`、`markd-ai-cloud-config/test-support`。
- `agent/crates/markd-ai-shell/src/lib.rs`：删除 `pub mod auth { ... }`；`pub use markd_ai_cloud_config::managed_config;` 删除。
- 可能变成无人使用的 workspace 依赖（用 `cargo machete` 或逐个 `rg` 确认后删）：`jsonwebtoken`、`tonic` / `tonic-prost` / `prost`（login 的 gated gRPC 登录栈）、`axum` / `tower-http`（login 的本地回环回调服务独用）、`backon`、`wiremock`、`rsa`（login 测试用）。`webbrowser` 还被 `markd-ai-mcp` 使用、`fs2` / `obfstr` / `arc-swap` 仍被 shell 使用，**不能删**。
- 文档：更新 `docs/MARKD_AGENT_NATIVE_INTEGRATION.md`（§0.4 冒烟记录、§5.3 启动时序中与 `auth.json` / settings 相关描述）、`agent/README.md`（协议说明里若提到登录），新建本方案文件。
- `config-docs` feature 的配置参考文档/快照测试：B1/B2 删掉的配置项要同步更新。

---

## 5. 分阶段实施路线

> 原则：**先封口（运行期绝无登录路径）→ 再砍外围（删依赖登录态的 xAI 功能）→ 最后动核心凭据模型 → 删 crate**。每阶段结束都能独立编译并通过冒烟测试。

### Phase 0：基线与安全网（约 0.5 天）

1. 从干净的 master 拉分支（当前工作区有未提交的 `codegen/*` 扁平化重命名，先处理/提交，别和本次清理混在一起）。
2. 记录基线：
   ```bash
   cargo build -p markd-ai-agent-bin --bin markd-agent
   ls -lh target/debug/markd-agent
   cargo tree -p markd-ai-agent-bin --prefix none | sort -u | wc -l
   rg -c "markd_ai_login" agent/crates --glob '!markd-ai-login/**' | awk -F: '{s+=$2} END {print s}'
   ```
3. 跑一遍 `agent/scripts/acp_smoke.py`（OpenAI Chat / Responses / Anthropic Messages 三种协议 + `--follow-up` 多轮 + hosted 联网搜索），保存结果作为对照。

### Phase 1：封口——让协议层彻底没有登录入口（约 0.5–1 天）

| 动作 | 文件 |
| --- | --- |
| `authenticate` 处理器直接返回 `method_not_found`（或删除注册，确认 ACP `gateway.rs` 支持未知方法） | `agent/mvp_agent/acp_agent.rs`（~L820-1000 的 authenticate 分支） |
| `x.ai/auth/*`、`x.ai/getApiKey`、`x.ai/setApiKey` 返回 `method_not_found`（先注释/短路，Phase 4 删文件） | `extensions/auth.rs`、`extensions/mod.rs` 分发 |
| 确认 `build_auth_methods` 仍返回空（已实现），去掉未使用的参数传值链 | `agent/auth_method.rs`、`acp_agent.rs::initialize` |
| 临时保留 `credential_factory` 等结构不动，编译零报错为原则 | — |

**风险**：低。验收：`cargo check -p markd-ai-agent-bin` + 冒烟 + Markd 内聊天。

### Phase 2：砍掉以登录态为前提的 xAI 外围功能（约 2–4 天）

按依赖从外到内逐个删除（每个 commit 单独编译）：

1. **A9** 日志过滤常量（顺手）。
2. **A5 反馈/trace/GCS 上传**：先删 `upload/trace.rs`、`upload/gcs.rs`、`feedback_client.rs`、`feedback_manager.rs`、`extensions/feedback_trace.rs`、`review.rs` 的 GCS 分支；保留本地反馈草稿（`feedback_drafts.rs`）。
3. **A6 远端接口**：`remote/`（skills_client、client、conversations_client、model_source、agent）、`relay.rs`、`session_registry_client.rs`、`heap_profile/monitor.rs`。删前 `rg` 确认没有非测试调用者（`model_source` 只服务远端 catalog）。
4. **A4 账号类扩展**：`billing.rs`、`share.rs`、`bundle.rs`、`privacy.rs`、`consent.rs`、`subscription_check.rs`、tier 门禁与 `AuthMeta` 上报（`mvp_agent/mod.rs`、`agent_ops.rs`）；同步删 `extensions/mod.rs` 分发分支。
5. **A2 托管配置**：删 `markd-ai-cloud-config` 依赖与 `agent/remote_config/`，把 `cfg.remote_settings` 固定为 `None`，删掉 `init.rs` 中预取 settings / models 的代码、`agent_ops.rs` 的 settings 刷新函数、`config/reloader.rs` 的远端刷新。
6. 每删完一项跑 `cargo check -p markd-ai-shell`，全部完成后跑冒烟。

**这一阶段结束时**：`GrokAuth` / `AuthManager` 的引用应只剩核心链路（`app.rs`、`init.rs`、`mvp_agent/mod.rs`、`agent_ops.rs`、`config.rs`、`sampler_turn.rs`、`acp_session*`、`slash_commands.rs`、`cli_models.rs`），可从 `rg -l "markd_ai_login" agent/crates/markd-ai-shell/src -g '!*test*'` 观察收敛情况。

### Phase 3：核心凭据模型替换（约 3–5 天）

1. 新增 `agent/credentials.rs`（§3.2），把 `resolve_credentials` 收敛为静态凭据；同步改 `resolve_model_auth_facts_and_provider`、`resolve_aux_model_sampling_config`。
2. `ModelEntry` 删 `auth_provider` 字段与 `AuthProviderRef` 相关；`config.rs` 删 `GrokComConfig` 字段、`[auth]` 别名、`disable_api_key_auth`、`force_login_team*`、`preferred_method` 等，`Config::new_from_toml_cfg` 兼容忽略旧字段。
3. `MvpAgent`：删 `auth_manager`、`interactive_auth`，删 `Arc<AuthManager>` 字段后按编译错误一路清理 `mvp_agent/`、`session/`、`extensions/` 中的引用。
4. `app.rs` / `init.rs`：`run_stdio_agent` 只保留 `resolve_boot_startup_settings` 的空实现、`spawn_agent_local`；`run_headless` 整函数删除（bin 不调用它）。
5. 401 链路清理（B6）：`call_with_auth_retry` 改为直接调用；删 `AuthRemedy` / `apply_auth_remedy` / `refresh_provider_token_pre_turn` / `try_provider_401_recovery` / `uncharged_401_park_eligible`；会话层去掉 `session_key` 参数。
6. `slash_commands.rs` 删登录/登出/账号类命令；`cli_models.rs` 删 `LoggedIn` 分支；`inspect/` 清理 `ForceLoginTeam`；`config/reloader.rs` 删 auth 监听；`subagent_spawn.rs` / `agent_ops.rs` 删 `SharedAuthKeyProvider`。
7. 每步 `cargo check -p markd-ai-shell` 驱动；全部完成后 `cargo check --workspace`。

**技巧**：先改类型/函数签名让编译器列出所有调用点（`cargo check --message-format short`），按文件分批消错；对暂时无法一步到位的函数可以保留同名空壳过渡，最后再删。

### Phase 4：删除 crate 与收尾（约 1 天）

1. 删除 `agent/crates/markd-ai-login/`、`agent/crates/markd-ai-cloud-config/` 目录。
2. 清根 `Cargo.toml` workspace 依赖、`markd-ai-shell/Cargo.toml` 依赖与 `test-support` feature；`cargo metadata` / `cargo check --workspace` 让 `Cargo.lock` 自动收敛。
3. 删 `credential_factory.rs`、`lib.rs` 的 `pub mod auth` / `managed_config` 重导出、`markd-ai-telemetry` 过滤常量中的 `markd_ai_login`。
4. 删除 20 个测试文件中与登录/令牌相关的用例与 `markd-ai-shell/tests/` 中的 auth e2e 测试（`test_auth_provider_command_e2e.rs`、`external_auth_conforming_provider.rs`、`test_startup_prefetch_repair_skip.rs` 等）。
5. `cargo machete`（或手工 `rg`）核对 §4.4 的可删依赖。
6. 更新文档与 `config-docs` 快照。

### Phase 5：验收（约 1 天）

见 §7 验收清单。

---

## 6. 风险点与注意事项

1. **旧配置兼容**：用户机器上的 `~/.markd/agent/config.toml` 可能残留 `[grok_com_config]` / `auth_provider` 字段（由旧版 Markd 或手工写入）。现状 config 解析对未知字段是宽容的（`serde_ignored` 警告而不是报错）；配置相关结构里 `deny_unknown_fields` 目前只出现在 `agent/config.rs:3127` 一处，改到该结构时单独确认即可。验收时用一份含旧字段的 `config.toml` 启动一次，确认能正常加载。
2. **配置参考文档测试**：`markd-ai-shell` 的 `config-docs` feature 会校验提交的配置参考页面；删除配置项后要同步更新文档与快照，否则 CI 该 feature 会挂。
3. **401 语义变化**：去掉自动刷新后，Key 失效/额度用完的报错直接来自模型 provider。Markd 侧保存新 Key 后是否要重建 ACP 子进程才生效，需要在 Phase 5 实测确认（Key 是子进程启动时注入的环境变量，大概率需要重连）；若需要，在 Markd 的「保存设置」逻辑里确认已有行为或补一次 reconnect。
4. **`XAI_API_KEY` 兜底**：`read_xai_api_key_env()` 会在 `env_key` 之外全局回退到 `XAI_API_KEY`（以及旧名 `GROK_CODE_XAI_API_KEY`）。清理后必须移除所有这类全局回退，避免用户环境里恰好有 xAI key 时被误当作模型 Key。
5. **模型目录来源**：删除 `remote_config` / `cloud-config` 后，模型列表只能来自本地 `[model.*]` + 内置 catalog。Phase 2 完成后要确认 Markd 的模型选择器仍能看到 `markd-main`（来自本地配置），以及多模型配置仍可按 `[model.<id>]` 切换。
6. **大量测试删除**：20 个引用 `markd_ai_login` 的测试文件 + `tests/` 里的 auth e2e 测试。建议删除而不是逐条改写；保留与新语义直接相关的断言（如「无 API Key 时返回明确错误」「401 不重试」）。
7. **同名不同物**：`session/request_permission`（工具权限确认）与认证无关，不能删；`markd-ai-auth`（reqwest 中间件 trait 层）与 `markd-ai-login` 是两个 crate，前者保留；MCP 的 `mcp-credentials` 保留。
8. **`AuthMeta` / `AuthRequired` 等通知字段**：Markd 客户端当前不读取它们（`crates/markd-acp`、`crates/markd-ui-acp` 无 `authMeta` / `auth_info` 消费代码），删除后不会导致 Markd 解析失败；`markd-ui-acp/src/panel.rs` 的「登录方式：…」提示在 `authMethods` 为空时本来就不会显示，可顺手删除该分支以简化。
9. **工作区现状**：当前 git 工作区有未提交的 `agent/crates/codegen/*` 扁平化重命名（staged），开始清理前先单独提交或 stash，避免混淆。

---

## 7. 验收清单

### 构建 / 静态检查

- [ ] `cargo check --workspace` 通过
- [ ] `cargo build -p markd-ai-agent-bin --bin markd-agent` 通过
- [ ] `cargo test -p markd-ai-shell --lib` 通过（或不弱于基线）
- [ ] 全局守门检查为 0（允许注释/文档）：

  ```bash
  rg -n "markd_ai_login|markd_ai_cloud_config|GrokAuth|AuthManager|AuthMode|GrokComConfig|grok_com_config|auth\.json|XAI_API_KEY|run_auth_flow|perform_logout|refresh_chain|try_recover_unauthorized" agent/crates crates
  ```

- [ ] `rg -n "markd-ai-login|markd-ai-cloud-config" --glob 'Cargo.toml'` 无输出
- [ ] `cargo machete`（或手工核对）无遗留的 login 专属 workspace 依赖

### 行为回归

- [ ] `python3 agent/scripts/acp_smoke.py --binary target/debug/markd-agent --home <home> --cwd /tmp --prompt ...` 三种协议（OpenAI Chat / Responses / Anthropic Messages）均 `SMOKE_RESULT=OK`
- [ ] 同一 session `--follow-up` 多轮 + hosted 联网搜索正常
- [ ] Markd UI：填写 API Key → 新建会话 → 对话 / 联网搜索 / 工具调用正常
- [ ] 不填 API Key：打开 MarkdAI 页不崩溃，给出明确配置提示；发起提问返回清晰错误（不出现「请登录」「grok login」字样）
- [ ] 修改 API Key 后按预期生效（若需重连，确认 Markd 侧行为一致）
- [ ] MCP 服务器连接、切换模型、文件读写与权限确认不受影响
- [ ] 一份含旧 `[grok_com_config]` 字段的 `config.toml` 能正常启动

### 收益核对

- [ ] 二进制体积对比 Phase 0 基线（`ls -lh target/debug/markd-agent`）
- [ ] 依赖 crate 数对比基线
- [ ] `markd-ai-login`、`markd-ai-cloud-config` 两目录已删除

---

## 8. 附录：快速定位命令

```bash
# 所有 login crate 的源码引用（按文件）
rg -l "markd_ai_login" agent/crates crates --glob '!agent/crates/markd-ai-login/**'

# auth_manager / GrokAuth 在 shell 中的分布（按次数排序）
rg -c "auth_manager" agent/crates/markd-ai-shell/src -g '!*test*' | sort -t: -k2 -rn

# 依赖登录态的 ACP 扩展
rg -ln "markd_ai_login|auth_manager" agent/crates/markd-ai-shell/src/extensions -g '!*test*'

# 所有 x.ai/* 扩展方法（区分账号类与普通工具类）
rg -n '"x\.ai/' agent/crates/markd-ai-shell/src/extensions

# 登录流程入口
rg -n "run_auth_flow|ensure_authenticated|perform_logout|run_cli_login|maybe_run_pre_tui" agent/crates/markd-ai-shell/src

# 401 恢复链路
rg -n "try_recover_unauthorized|AuthRemedy|auth_retry|try_provider_401_recovery|refresh_provider_token_pre_turn" agent/crates/markd-ai-shell/src

# 依赖关系（改完 Cargo.toml 后验证）
cargo tree -p markd-ai-agent-bin -i markd-ai-login
cargo tree -p markd-ai-agent-bin -i markd-ai-cloud-config
```

---

## 9. 执行进度（2027-01-02）

分支：`refactor/remove-agent-auth`，首个提交 `b4da223`。

### Phase 0 基线（已完成）

- `cargo build -p markd-ai-agent-bin --bin markd-agent` 在干净工作树上成功（首次全量约 45 分钟），产物 `target/debug/markd-agent` 约 **221 MB**。
- `cargo tree -p markd-ai-agent-bin --prefix none | sort -u | wc -l` = **1264**。
- `markd_ai_login` 在 login crate 之外的源码出现次数 **697**。

### Phase 1 封口（已完成并提交）

- `agent/mvp_agent/acp_agent.rs::authenticate`：非测试构建一律返回 `acp::Error::method_not_found()`（旧实现暂留到 Phase 4 随 login crate 删除；`cfg(test)` 下仍保留原流程，待 Phase 4 一并清掉测试）。
- `extensions/auth.rs::handle`：非测试构建对 `x.ai/auth/*`、`x.ai/getApiKey`、`x.ai/setApiKey` 一律返回 `method_not_found`。
- `build_auth_methods` 维持返回空列表（`initialize` 不暴露 authMethods）。

### Phase 2 已完成的删除

- **A9**：`markd-ai-telemetry/src/logs/debug_log.rs` 去掉 `markd_ai_login=debug` 过滤项。
- **A4（部分）**：整文件删除 `extensions/auth.rs`、`auth_gate.rs`、`billing.rs`、`share.rs`、`privacy.rs`、`consent.rs`、`bundle.rs`、`feedback_trace.rs`、`review.rs`；删除 `acp_agent.rs::ext_method` 中对应路由分支（`x.ai/getApiKey|setApiKey`、`x.ai/cloud/*`、`x.ai/billing`、`x.ai/auto-topup-rule`、`x.ai/share_session`、`x.ai/privacy/*`、`x.ai/consent/*`、`x.ai/auth/*`、`x.ai/bundle/*`、`x.ai/review*`）；删除 `MvpAgent::maybe_sync_bundle_in_background` 及 `bundle_sync_in_flight` 字段；删除 `extensions/feedback.rs` 中 `upload-trace` / `review` 分发。

### Phase 2/3 尚未完成（按文档顺序的下一步）

1. **A4 剩余**：`agent/subscription_check.rs` + `mvp_agent/mod.rs` 的 tier 门禁（`enforce_grok_code_access`、`retry_subscription_check`、`auth_response_with_meta` / `AuthMeta` / `GateInfo`、`spawn_post_unblock_jwt_and_catalog_retry`、`tier_allowed` / `tier_recheck_*` 字段）、`MvpAgent.interactive_auth`。
2. **A5**：`upload/`（`trace.rs` 2795 行，深嵌在 turn 生命周期：`mvp_agent/{mod,turn_end,acp_agent,agent_ops,session_setup}`、`session/acp_session_impl/{turn,turn_task,prompt_queue,spawn}`、`tools/{tool_context,notification_bridge}`、`subagent/*`）、`agent/feedback_client.rs`、`session/feedback_manager.rs`、`extensions/feedback.rs`。
3. **A6**：`remote/`（client / conversations / workspaces / skills / model_source / pull / sync）、`agent/relay.rs`、`agent/session_registry_client.rs`、`agent/handlers/workspaces.rs`、`heap_profile/monitor.rs` 与 `heap_profile/` 子系统、`chat_modes` 远端目录。
4. **A2**：`markd-ai-cloud-config` 整 crate、`agent/remote_config/`（`ModelsManager` 1377 行 ~40 方法、被 34 文件约 169 处调用，需改写为仅基于本地 `[model.*]` 的实现）、`init.rs` 的 settings/models 预取与 `managed_config` 调用、`agent_ops.rs` 的 `refresh_remote_settings` / `spawn_post_auth_settings`、`config/reloader.rs` 远端刷新。
5. **Phase 3**：`config.rs`（`ModelEntry.auth_provider`、`GrokComConfig`、`expand_auth_alias`、`pin_login_team`、`resolve_credentials` 收敛为 §3.2 静态凭据）、`MvpAgent` 去掉 `auth_manager` / `auth_method_id`、`app.rs`（`run_stdio_agent` / `run_headless`）、`init.rs`、`sampler_turn.rs` 等 401 恢复链路、`slash_commands.rs`、`cli_models.rs`、`inspect/`、`credential_factory.rs`、`lib.rs` 的 `pub mod auth` / `managed_config` 重导出。
6. **Phase 4**：删 `markd-ai-login`、`markd-ai-cloud-config` 两目录；清根 `Cargo.toml` / `markd-ai-shell/Cargo.toml` 依赖与 `test-support`；删除/改写引用 login 的测试（`agent/mvp_agent/tests.rs` 中 `extensions::auth::handle`、`extensions::feedback_trace` 等 3 处及大量 `GrokAuth` 用例；`agent/crates/markd-ai-shell/tests/` 中 `markd_ai_shell::auth::*` e2e 测试）；`cargo machete` 核对可删依赖；`config-docs` 快照与文档。

### 验证状态

- `cargo check -p markd-ai-agent-bin`（修改后）**通过**（exit 0）。
- 未运行 `acp_smoke.py` 与 Markd 端到端（需要可用的模型 API Key）。
- 单元测试暂未编译验证：`agent/mvp_agent/tests.rs` 仍有 3 处引用已删除的 `extensions::auth` / `extensions::feedback_trace`，需随 Phase 4 测试清理一并处理。

### 注意（环境）

- 执行期间工作区中同时存在**其他会话**的未提交改动（`agent/crates/markd-ai-proto-build/*`、根 `Cargo.toml`/`Cargo.lock`、`.github/workflows/*`、`scripts/package-macos.sh`、`agent/README.md`、`docs/MARKD_AGENT_NATIVE_INTEGRATION.md`，内容为改用 `protoc-bin-vendored` 与移除发布包签名步骤），与本次清理无关，未纳入本分支提交，后续提交时注意用显式路径 `git add`，避免误带。
