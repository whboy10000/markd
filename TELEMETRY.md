# 遥测与许可合规说明（Telemetry & License Compliance）

Markd 基于 [PolyForm Noncommercial License 1.0.0](LICENSE) 发布：**非商业用途可免费使用、修改与分发**，**商业用途须另行获得作者授权**（见 [`COMMERCIAL.md`](COMMERCIAL.md)，联系邮箱：<aurelianus@126.com>）。

作为该许可的一项条件（License Condition），Markd 客户端在运行期间会向官方许可服务发送一份**许可心跳**。本文说明它发送什么、不发送什么、为什么不可关闭，以及如何自查。

## 1. 我们发送什么

许可心跳（`POST {账号服务}/api/v1/license/heartbeat`）只包含以下**非个人信息**：

| 字段 | 示例 | 用途 |
| --- | --- | --- |
| `install_id` | 随机生成的 32 位十六进制串 | 标识一次安装，统计活跃安装量 |
| `build_id` | `2026.12.30+a1b2c3d4` | 发布包追溯（来源、平台、构建号） |
| `version` | `2026.12.30` | 版本分布 |
| `os` / `arch` | `macos` / `aarch64` | 平台分布 |
| `org`（可选） | 仅在用户主动填写企业授权信息时携带 | 商业授权核验 |
| `license_key`（可选） | 仅在用户主动填写商业授权码时携带，服务端只存 SHA-256 哈希 | 商业授权核验 |

服务端记录：`install_id`、`build_id`、`version`、`os`、`arch`、`org`、`license_key` 的哈希、最近一次心跳时间与来源 IP（仅用于风控，按 90 天滚动清理）。

## 2. 我们不发送什么

- **不收集**任何文档内容、文件名、路径、输入内容、剪贴板内容；
- **不收集**账号密码、个人身份信息；
- 心跳请求**不携带**账号登录态（Token），与会员账号体系相互独立。

## 3. 为什么不可关闭

心跳用于核验「当前安装仍满足许可条件」，不是可选的产品分析开关。手动关闭、屏蔽、删除或伪造心跳属于**违反许可条款**的行为，将导致：

1. 本地进入**降级模式**：团队协作、企业 SSO、审计日志等企业级能力不可用；
2. 失去商业授权资格与官方支持；
3. 作者保留依据许可协议追责的权利。

## 4. 离线宽限期

- 心跳成功一次后，服务端签发一份 **Ed25519 签名的短期许可凭证**（默认有效期 7 天），客户端使用内置公钥**离线验签**；
- 断网或服务不可用期间凭证继续有效，不会有任何功能受限；
- 凭证过期后进入 **14 天宽限期**，宽限期内功能照常、仅提示续期；
- 超过宽限期仍未成功心跳，则降级为社区版（企业级能力停用）。

## 5. 数据保留与删除

- 本地数据：`~/.markd/install_id`、`~/.markd/license.json`，删除后下次启动会重新生成新的安装标识；
- 服务端数据：可按 `install_id` 申请删除（联系作者：<aurelianus@126.com>），默认保留最近 90 天心跳活跃记录。

## 6. 自查

- 本地许可状态文件：`~/.markd/license.json`（含最近一次签发的许可凭证与到期时间），安装标识在 `~/.markd/install_id`；
- 许可服务端地址由环境变量 `MARKD_BACKEND_URL` 指定（默认 `http://127.0.0.1:8080`，正式发行版指向官方服务）；
- 导出 HTML 的 `<head>` 带 `<meta name="generator" content="Markd <版本>">` 项目元信息水印。

## 7. 服务端部署与密钥配置

许可心跳依赖一对 Ed25519 密钥：私钥只在服务端，公钥内置到客户端。

1. 生成密钥对：`cargo run -p markd-license --bin markd-license-tool -- keygen k1`（或后端 `markd-admin keygen`），记下打印的 `kid`、私钥 seed、公钥；
2. 服务端（`markd-backend`）配置环境变量：
   - `LICENSE_PRIVATE_KEY=<私钥 seed>`（或 `LICENSE_PRIVATE_KEY_FILE` 指向带 0600 权限的文件）
   - `LICENSE_KID=k1`、`LICENSE_TTL_HOURS=168`
3. 客户端构建时注入公钥：`MARKD_LICENSE_PUBLIC_KEYS=k1:<公钥 base64>`（支持逗号分隔多把公钥用于轮换）；未设置时使用与后端测试种子配对的开发公钥 `test-k1`（仅本地开发用，正式构建必须覆盖）；
4. 执行迁移 `markd-backend/sql/0004_license.sql`（新增 `license_installs` 表与 4 个企业能力目录）；
5. 发布包签名（可选）：在 GitHub Secrets 配置 `MARKD_RELEASE_SIGNING_KEY=<私钥 seed>`，CI 会为每个安装包生成 `<file>.sig` 与 `SHA256SUMS.txt`；本地可用 `./scripts/sign-release.sh Markd-*` 复现。

管理端调整商业授权层级：`UPDATE license_installs SET tier = 'commercial' WHERE install_id = '...'`（或 `'enterprise'`），下一次心跳起签发的凭证会带上全部企业能力开关；`status = 'blocked'` 则心跳返回 403。

### 已知边界

- 源码已开源的前提下，任何本地校验都能被改造移除；本方案的目标是**违约可发现、删除有代价、核心价值在服务端**，而不是物理上不可删；
- 客户端不是安全边界，真正的算力 / 存储 / 团队数据校验必须在服务端完成。
