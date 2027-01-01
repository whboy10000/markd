# CI / 发布工作流分析：Winc 对标与 Markd 优化建议

> 注：本文是优化前的分析记录（当时工作流尚未拆分）；当前实现已拆分为 `ci.yml` / `test.yml` / `release.yml` / `release-{macos,linux,windows}.yml`。

> 分析对象：`/Users/whboy/Development/myprojects/source-code/Winc/.github`
> 对比对象：`/Users/whboy/Development/myprojects/markd/.github/workflows/build.yml`
> 日期：2027-01-01

## 一、Winc 工作流逻辑拆解

Winc 的 `.github/workflows` 共 16 个文件、约 3000 行，按职责分成三层。

### 1. PR 门禁（3 个独立 workflow）

| Workflow | 职责 | 关键做法 |
| --- | --- | --- |
| `ci.yml` | 代码检查与测试 | `changes` job 用 Python + `tomllib` 解析 `Cargo.toml` 依赖图，git diff 得出「受影响 crate + 反向依赖」，只检查/测试这些包；只改文档跳过全部；无法识别的路径 fail-safe 全量。`format`（Linux 一次）、`lint`（`cargo clippy -D warnings` + `cargo doc -D warnings`，三平台，macOS 用 ubuntu 交叉编译 `aarch64-apple-darwin`）、`test`（三平台矩阵，`--test-threads` 默认并行）互相独立并行，`fail-fast: false`。`concurrency` 对新提交取消旧运行（label 触发的 run 例外，避免覆盖进行中的检查）。最后 `CI` 结果汇总 job 作为分支保护的唯一 required check |
| `pull-request-checks.yml` | PR 元数据检查 | `pull_request_target` 触发，**不 checkout PR 代码**（只通过 API / 裸 git 对象读取，安全）：标题与每个 commit subject 必须 `type: subject`（printable ASCII，type 限定 build/chore/ci/docs/feat/fix/perf/refactor/revert/style/test）、禁止 AI `Co-Authored-By` trailer、只允许本仓库 `dev` 合入 `main`、`VERSION` 必须是 semver 且未打过 tag |
| `pull-requests.yml` | 社区运营 | CLA 签名检查、非维护者 PR 限流（同时最多 2 个、24h 内最多 3 个）、draft 状态自动管理、每 10 分钟定时巡检 |

### 2. 发布流水线（`release.yml` + 平台 reusable workflows）

- **分支模型**：`dev → main`，每次合并进 `main` 即一次发布。版本唯一来源是仓库根的 `VERSION` 文件。
- **Tag 策略**：不预先给 `main` 打公开 tag；`release-tag.yml` 检测 `main` 上版本未被发布过 → dispatch `release.yml` 在 main 上构建 → 所有平台验证通过后由 `publish.mjs` 创建/发布 draft release，**正式 publish 那一刻才由 GitHub 原子创建 `v<version>` tag**，避免未构建/未签名的 tag 提前暴露给下游打包器。
- **`release.yml` 只做编排**：
  - `prepare`（`release-prepare.yml`）：解析 source SHA、版本、渠道（stable/beta/nightly），并跑 `cargo metadata --locked` 提前校验 Cargo.lock 与 Cargo.toml 一致。
  - 6 个平台（macOS / Linux / Windows × x64 / arm64）分别调用 reusable workflow `release-macos.yml`、`release-linux.yml`、`release-windows.yml`。
  - `remote-servers` / `windows-servers` / `server-assets`：先编出远程服务器二进制作为 release assets。
  - `publish`：单一写入者，下载所有已验证的 `release-assets-*`，生成 draft（nightly 自动 publish）与 `SHA256SUMS`。
- **编译与签名/打包分离**：macOS 的 Rust 二进制在便宜的 Ubuntu 上用 `macos-cross-action` 交叉编译，真正的 macOS runner 只负责打包 `.app`/`.dmg`、签名、公证、验证；签名环境 `environment: release` 受保护，compile job 拿不到 Apple 证书等 secrets；签名失败可以 "Re-run failed jobs" 只重跑 package，不重新编译。
- **签名失败兜底**：macOS 打包/签名失败时，把已签名的 `.dmg` 或未签名的 `.app.zip` 作为 `macos-unsigned-*` artifact 上传（不进 release），维护者可用 `manual-sign.sh` 或 Re-run 完成。
- **共享构建准备**：`.github/actions/build-setup/action.yml` 复合 action 统一做 source commit 校验、从 `rust-toolchain.toml` 读工具链、安装目标。**release 不使用 rust 缓存**（tag 间 cache 不可共享）；CI 用 `Swatinem/rust-cache` 且 `save-if` 只允许 `dev` 分支写缓存。
- **Nightly**：独立 `nightly.yml`，每天定时检查 `dev` 是否有新提交（无新提交跳过），在 `nightly` 分支只提交一次 `VERSION` 修改为 `<next>-nightly.<N>`，打不可变 tag 后 dispatch `release.yml`，不污染 `dev`/`main`。
- **脚本化**：打包、校验、发布、版本解析全在 `release/common/*.mjs`（version/source/publish/collect-assets 等）与 `release/{macos,linux,windows}/` 脚本里，CI 与本地发布共用同一份逻辑，另外还有 `xtask` 做本地开发/打包入口。
- **工程细节**：各 job 有 `timeout-minutes`；全量使用 `--locked`；Windows 关闭 `core.autocrlf`；Linux apt 包与 CJK 字体做按 runner 镜像版本缓存的技巧（避免镜像源慢导致卡十分钟）；Windows 构建产物做 `attest-build-provenance`；三平台测试包含平台特有的 ConPTY / SSH 端到端测试。

### 3. 其他辅助 workflow

`codeql.yml`（安全扫描）、`issue-triage.yml`、`labels.yml`（标签同步）、`sync-site.yml`（发布通知官网）。

## 二、Markd 当前 `build.yml` 现状与差距

Markd 只有一个 `.github/workflows/build.yml`（421 行），包含 3 个 job：

- `test`：Ubuntu 跑 `cargo test --workspace -- --test-threads=1`（注释说明全局字体/测试 trace 共享状态需要串行）。
- `build`：三平台矩阵（macos-15-intel / ubuntu-26.04 / windows-latest），release 编译 `markd` + `markd-ai-agent-bin`，macOS 用 `scripts/package-macos.sh` 产三种 DMG + zip，Windows 用 NSIS，Linux 内嵌 shell 产 deb/rpm/tar.gz，最后可选签名。
- `release`：`needs: [test, build]`，push 到 main/master 或 tag 时发布 rolling `latest` 或带 tag 的 release。

| 项目 | Markd 现状 | 存在的问题 | Winc 的做法 |
| --- | --- | --- | --- |
| 权限 | 顶层 `permissions: contents: write` | PR 触发的 test/build job 也拥有写权限 | 顶层 `contents: read`，按 job 最小授权 |
| 并发控制 | 无 `concurrency` | 同一分支连续 push 会并发跑多套完整构建 | 按 ref 分组并 `cancel-in-progress`（发布组不取消） |
| 超时 | 无 `timeout-minutes` | 卡死最坏占用 runner 6 小时 | 所有 job 设 45–90 分钟超时 |
| 测试门禁 | 仅 Ubuntu 跑测试；无 fmt / clippy / doc | 格式、lints、文档警告和 Windows/macOS 行为问题会漏进主干 | fmt + clippy `-D warnings` + doc `-D warnings` + 三平台测试 |
| 改动范围 | 每次 PR/push 全量检查 + 全量三平台打包 | 改一行文档也要编三平台和打安装包，最耗时的浪费 | `changes` job 按受影响 crate 过滤；未识别路径兜底全量 |
| PR 与发布 | PR 也跑完整的 release 构建与打包 | PR 只希望验证能编过/测试过，不需要产出安装包 | PR 只跑检查/测试，打包只在发布流程 |
| 依赖锁定 | `cargo build --release` 无 `--locked` | Cargo.lock 漂移（例如本地更新了依赖忘提交）CI 发现不了 | 全流程 `--locked`，`prepare` 阶段先校验 `cargo metadata --locked` |
| 签名 secret | `MARKD_RELEASE_SIGNING_KEY` 设在 build job 顶层 env | 该 job 的所有 step 与第三方 action 都能读到私钥 | secret 只在签名 step 或受保护 environment 中出现 |
| 版本一致性 | 打包用 tag 版本，release job 也读 tag 或 Cargo.toml | tag 与根 `Cargo.toml` 版本不一致不会被校验 | 单一 `VERSION` 文件，`prepare` 强制校验 tag == version |
| Linux 打包脚本 | ~100 行 shell 内嵌在 YAML 中 | 本地无法直接复现，改一处要改 YAML | 抽到 `scripts/package-linux.sh`，与 macOS 对齐 |
| 校验和 | 只有配置了签名 key 才生成 `SHA256SUMS.txt` | 没配签名时发布产物没有任何哈希 | 发布流程始终生成 `SHA256SUMS` |
| 发布流程 | 直接 `gh release create`；rolling `latest` 先删再建 | 无人工确认；中途失败可能造成 latest 短暂缺失或产物不全 | draft release 先汇总验证，维护者点击 publish 才正式发布 |
| 缓存 | `Swatinem/rust-cache` 默认行为 | PR 也会写缓存，缓存 key 互相覆盖 | `save-if` 只让主分支保存缓存 |
| 发布可重试性 | macOS 打包脚本内部重新交叉编译双架构 + lipo | 签名步骤失败要重新编译，重跑成本高 | 编译与打包/签名拆成两个 job |

## 三、优化建议（按优先级）

Winc 的 CLA、PR 限流、issue triage、更新源签名、公证等是面向大规模外部贡献者的重投入，Markd 不需要照搬。以下按性价比排序。

### P0：低成本高收益，建议立刻做

1. **最小权限**：顶层 `permissions: contents: read`，只在 `release` job 上写 `permissions: { contents: write }`。

   ```yaml
   permissions:
     contents: read
   jobs:
     release:
       permissions:
         contents: write
   ```

2. **并发取消**：同一分支/PR 新提交取消旧运行；tag 与发布运行不取消。

   ```yaml
   concurrency:
     group: ${{ github.workflow }}-${{ github.ref }}
     cancel-in-progress: ${{ !startsWith(github.ref, 'refs/tags/') }}
   ```

3. **超时**：每个 job 加 `timeout-minutes: 60`（test）/`90`（build）。

4. **`--locked` 与版本一致性**：
   - `cargo test --workspace --locked`、`cargo build --release --locked -p markd -p markd-ai-agent-bin`；
   - release 前校验：若触发 ref 是 tag，tag（去掉 `v`）必须等于根 `Cargo.toml` 的 `version`；或者引入 `VERSION` 作为唯一版本源，Cargo.toml 与打包脚本都从它读取。

5. **收窄签名 secret 作用域**：去掉 build job 顶层 `MARKD_RELEASE_SIGNING_KEY`，只在 `Sign release artifacts` 这一步加 `env:`；更好的做法是把它挂在受保护的 GitHub Environment。

6. **始终生成与发布 `SHA256SUMS.txt`**：在 release job 汇总产物后统一生成（`sha256sum` / `shasum -a 256`），不再依赖签名步骤。

7. **PR 不打包**：
   - `build` job 加条件：仅 push 到 main/master、tag、或 `workflow_dispatch`（以及可选 label）时运行；
   - PR 只跑 `test`（以及新增的 fmt/clippy）。如希望 PR 至少验证能编译，可加一个轻量 `check` job（Linux 上 `cargo check --workspace --all-targets`）。
   - 或者增加类似 Winc 的 `changes` job（检测是否只改文档/素材），无代码改动直接跳过全部构建。

8. **抽脚本**：把 Linux 的 deb/rpm/tar.gz 打包逻辑移到 `scripts/package-linux.sh`，Windows 的 NSIS 校验/打包移到 `scripts/package-windows.ps1`，YAML 里只调用脚本，与 `scripts/package-macos.sh` 对齐，本地可复现。

### P1：中期收益明显

1. **新增 `format` 与 `lint` job**：
   - `cargo fmt --all --check`（Linux，一次即可）；
   - `cargo clippy --workspace --all-targets -- -D warnings`（Linux 即可；如需覆盖平台差异再加 Windows）；
   - `cargo doc --workspace --no-deps` 且 `RUSTDOCFLAGS=-D warnings`（可选，先做 clippy/fmt）。
   - 注意：之前已给 44 个 crate 与 3 个 agent crate 补齐 `[lints] workspace = true` 并清理了 unused workspace dependency，此时开启 clippy 门禁成本最低。

2. **按受影响 crate 过滤（`changes` job）**：Markd 主 workspace 有 37 个 crate + 智能体 crate 共 129 个 member，整体检查/构建耗时偏长。可沿用 Winc 思路：解析 `crates/*/Cargo.toml` 和 `agent/**/Cargo.toml` 依赖图，按 `git diff` 计算受影响包和反向依赖，输出 `cargo test -p ...` 参数；全局文件（根 `Cargo.toml`、`Cargo.lock`、`.cargo/`、`build.rs` 等）触发全量；文档类路径跳过。注意 agent 目录结构不是普通 `crates/*`（`agent/crates/build|codegen|common|prod`），脚本需要覆盖。

3. **发布改为 draft 流程**：
   - `release` job 先创建 draft release（含全部产物 + SHA256SUMS）；
   - 维护者检查后在 GitHub 点 Publish（或手动触发一次 job 发布 latest / 给版本写 tag）；
   - 这样可以避免现在的 rolling `latest` 先删再建导致的空窗，也能防止半套产物直接上线。
   - 若希望保持自动化，也可只在 tag 发布路径使用 draft，master 滚动 latest 保持现状。

4. **拆分「编译」与「打包/签名」**：
   - macOS：编译（含交叉编译 arm64、lipo universal）作为 compile job 上传 artifact；package job 只在 macOS runner 上跑 `package-macos.sh` 的打包/签名部分；
   - Windows：编译 job 上传 `markd.exe` / `markd-agent.exe`，package job 跑 NSIS。
   - 好处：签名/打包失败可只重跑后半段，不必重新编译全量 crate。

5. **缓存策略**：
   - `Swatinem/rust-cache` 设置 `save-if`（仅主分支写缓存）；
   - Linux apt 依赖（`libxkbcommon*`、`fonts-noto-cjk` 等）与测试字体按 runner 镜像版本缓存，参考 Winc 的 `/var/cache/apt/archives` 方案（apt 以非特权用户读缓存，先 `sudo cp` 再 `--no-download` 安装）。

### P2：视需要再上

- **提交信息规范 + 自动 release notes**：现在 Markd 的 release notes 靠中文关键词匹配（新增/添加/修复…），可改为要求 `feat:` / `fix:` 前缀再按类型分组；`pull-request-checks.yml` 风格的门禁需要仓库开启分支保护才有意义。
- **三平台测试补齐**：至少在 Windows 跑一次测试或 smoke，优先覆盖文件关联、NSIS 安装器、终端 PTY 等平台特定代码。
- **发布产物溯源**：Windows 加入 `actions/attest-build-provenance`（公开仓库免费）。
- **签名 / 公证**：macOS Developer ID 签名 + notarization、Windows 代码签名，需要证书和 secrets 后才有意义；当前 ad-hoc 签名 + 用户手动 `xattr -d com.apple.quarantine` 的说明在 README 里。
- **nightly**：如需每日构建，可在独立分支打 `-nightly.N` tag，不污染 `master`。
- **测试并行化**：当前 `--test-threads=1` 是因为测试共享全局状态（字体选择、trace 等），若要提速需要先通过 feature flag 或进程隔离解决，而不是靠 CI 配置。

## 四、结论

- Winc 工作流值得学的是方法论：**PR 按改动范围检查、发布走 draft + 单一写入者、编译与签名/打包分离、CI 只做编排 + 脚本本地可复用、权限与 secrets 最小化**。
- Markd 当前工作流能正常发布，但存在安全（权限过宽、secret 作用域过大）、浪费（PR 也三平台打包、无改动过滤）和可维护性（Linux 打包内嵌 YAML）问题，**值得做一轮轻量优化**。
- 建议顺序：先落 P0 的 8 条（纯 CI 改动，不影响现有发布行为），观察一段时间后再做 P1（fmt/clippy 门禁、affected crates、draft 发布、拆分编译/打包）。

## 附：相关文件

- Winc：`.github/workflows/{ci,pull-request-checks,pull-requests,release,release-prepare,release-tag,release-macos,release-linux,release-windows,nightly}.yml`、`.github/actions/build-setup/action.yml`、`release/common/*.mjs`、`release/{macos,linux,windows}/`、`xtask/`
- Markd：`.github/workflows/build.yml`、`scripts/package-macos.sh`、`packaging/windows/installer.nsi`、`packaging/linux/markd.desktop`、`Cargo.toml`、`THIRD-PARTY-NOTICES`
