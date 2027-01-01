# MarkdAI 智能体（`markd-agent`）

本目录是 Markd 原生内置的 AI 智能体源码，来自 `grok-build-main`（`markd-agent` 分支，迁移基线 `abded61`）的裁剪改造，已并入 Markd 根 Cargo workspace，随 Markd 一起构建和打包。

- 入口 crate：`crates/codegen/markd-ai-agent-bin`，产出二进制 `markd-agent`（ACP stdio 服务端）
- 协议：OpenAI Chat Completions / OpenAI Responses / Anthropic Messages（均支持 API Key 与 provider hosted 联网搜索）
- 版本：与 Markd 根 workspace 版本保持一致（`2026.12.31` 起）
- 许可证：本目录下各 crate 为 Apache-2.0（见 `agent/LICENSE`、`agent/THIRD-PARTY-NOTICES`）；Markd 主体为 PolyForm-Noncommercial-1.0.0

## 构建

```bash
# 在 Markd 仓库根目录执行；需要 protoc（可设置 PROTOC 环境变量）
export PROTOC="$HOME/.markd-tools/protoc-29.3/bin/protoc"
cargo build -p markd-ai-agent-bin --bin markd-agent
# 产物：target/debug/markd-agent
```

构建智能体后，直接运行 `cargo run -p markd`，MarkdAI 标签页会自动使用同目录的 `target/debug/markd-agent`。

## 冒烟测试

```bash
python3 agent/scripts/acp_smoke.py \
  --binary target/debug/markd-agent \
  --home /tmp/mhome-anthropic --cwd /tmp \
  --prompt "用一句话说今天的一条科技新闻，并给出来源链接"
```

配置目录默认 `~/.markd/agent/`（`MARKD_AI_HOME` / `GROK_HOME` 可覆盖）。
