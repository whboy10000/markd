# Markd 云盘同步功能设计（第一期）：本地 ⇄ 云端双向同步 · 云端文档秒开 · 自定义云盘

> 状态：设计稿（待评审）　范围：第一期（上传、下载、双向同步、云端极速打开、官方云盘 + 用户自定义云盘）
> 关联：`markd-auth`（账号/会员）、`markd-backend`（后端服务）、`markd-core-remote`（现有云文件）、`markd-core-backup`（本地备份）

## 1. 背景与目标

Markd 目前已有两类「云」能力：

- **「云文件」页**：FTP 与光鸭云盘的浏览/上传（外部网盘，仅作文件搬运，没有同步与缓存）；
- **本地备份**：`markd-core-backup` 基于 delta + zstd + SQLite 做本机版本快照，不联网。

本期要做的是 **Markd 的云盘**：把本地文档双向同步到云端，并能在任意一台设备上把云盘文档当本地文档一样直接打开、编辑、自动回写。云盘默认使用 Markd 官方云盘（登录账号即可用），同时**允许用户自定义云盘**——接自己的云服务器或 NAS（S3 兼容存储 / WebDAV / SFTP / 本地挂载目录）。无论用哪种云盘，**每个用户在所选存储里都会自动生成一个独立的云盘目录，所有上传、下载、同步都只在这个目录内进行**（详见第 4 节）。

### 1.1 核心目标

| 编号 | 目标 | 说明 |
| --- | --- | --- |
| G1 | **云端文档打开要非常快** | 第一硬指标，必须作为架构约束而不是事后优化（见第 6 节） |
| G2 | 本地 → 云端 | 手动「上传 / 同步到云盘」；开启自动同步后保存即上传（去抖 + 后台） |
| G3 | 云端 → 本地 | 列表浏览、按需下载、整目录下载到本地；下载过的文档再打开零等待 |
| G4 | 多设备一致 | 同一账号多台设备之间增量同步，删除进回收站，冲突不丢内容 |
| G5 | 离线可用 | 无网时照常读写已缓存的文档，恢复网络后自动补传/补拉 |
| G6 | 不破坏现有体验 | 不改变本地文档的打开/保存/撤销链路；云盘文档在编辑器里就是一份普通本地文件 |
| G7 | **云盘可自定义** | 用户既可用 Markd 官方云盘，也可用自己的云服务器 / NAS（S3 兼容、WebDAV、SFTP、本地挂载目录）；每个用户在所选存储中有一个独立云盘目录，上传下载只在该目录内操作（见第 4 节） |
| G8 | 用户云目录自动初始化 | 首次启用某云盘时自动创建 `<根>/Markd/users/<用户目录名>/`（`notes/` + `.markd/`），无需用户手工建目录，也不触碰该存储里的其它文件 |

### 1.2 非目标（第一期不做）

- 多人实时协同编辑（CRDT / OT）、在线共享链接的权限体系（表结构预留）；
- 块级三方文本合并（第一期冲突用「冲突副本」，见 8.6）；
- 云盘全文搜索、网页端在线预览（仅在表结构上留扩展位）；
- 端到端加密（E2EE）：会影响服务端去重、CDN 与版本管理，第二期再评估；
- 把 FTP / 光鸭云盘纳入统一同步（它们继续留在「云文件」分组里，互不影响）；
- 各家商业网盘的私有开放平台（百度网盘、阿里云盘、OneDrive、Google Drive 等的 OAuth SDK）：自定义云盘只支持标准协议（S3 兼容 / WebDAV / SFTP / 本地挂载目录），标准协议本身已经能覆盖自有云服务器和 NAS 的绝大多数情况。

## 2. 名词与模型

| 名词 | 含义 |
| --- | --- |
| `file_id` | 云端文件稳定 ID（UUID v4），重命名/移动不变 |
| `rev` | 文件版本号，每次成功写入 +1；上传携带 `base_rev` 做乐观并发 |
| `hash` | 文件原始字节（未压缩）的 SHA-256 十六进制，兼作内容指纹与 ETag |
| 工作副本 | 云盘文档在本机的真实文件：`~/.markd/cloud/files/<provider_id>/<file_id>/<name>.md`（官方云盘的 `provider_id` 为 `official`） |
| 云端索引 | 本机 SQLite：`~/.markd/cloud/index.db`，记所有已知文件元数据、缓存状态、待办队列（对官方云盘与自定义云盘是同一份索引，按 `provider_id` 区分） |
| 云盘提供方（Provider） | 承载云盘数据的存储后端：Markd 官方云盘，或用户自己的 S3 兼容存储 / WebDAV / SFTP / 本地挂载目录（见第 4 节） |
| 用户云目录 | 每个用户在所选存储里自动生成的独立目录 `<根>/Markd/users/<用户目录名>/`；云盘的所有上传、下载、元数据读写都只发生在该目录内 |

**一句话模型**：云端每个文件是「版本（`rev` + `hash` → 存储里的内容）」，本机每个云盘文档是一份**真实的工作副本**，编辑器照常 `open_file(path)`、照常保存，同步引擎负责让工作副本与云端版本对齐；而「云端」既可以是 Markd 官方云盘，也可以是用户自己的服务器 / NAS——对上层来说只是换了一个 `StorageProvider` 实现。

## 3. 总体架构

```
┌──────────────── Markd 客户端（Rust / egui）────────────────────────────┐
│  markd-ui-cloud                                                         │
│    首页「云盘」页 · 设置页「云盘 / 云盘提供方」· 标签页/文件树同步徽标    │
│                              │ 事件/请求（mpsc，仿 GuangyaWorker）       │
│  markd-core-cloud                                                       │
│    worker.rs   后台线程（网络/哈希/队列，单线程事件循环 + 小并发池）     │
│    sync.rs     同步引擎：变更检测、上传队列、变更流、冲突、离线重试       │
│    provider/   StorageProvider 抽象：official / s3 / webdav / sftp /     │
│                local_dir；workspace.rs 负责初始化「用户云目录」           │
│    client.rs   官方云盘 CloudClient（ureq + markd-core-net 双栈 Agent）   │
│    transfer.rs Range 下载 / 分块与续传 / zstd / sha256 / singleflight    │
│    cache.rs    工作副本落盘、LRU 淘汰、pin                              │
│    index.rs    SQLite（rusqlite，参考 markd-core-backup::index）         │
│                              │                                          │
│  markd-auth（AccountClient / AccountStore / EntitlementStore）           │
│  markd-core-media（Config：~/.markd/config.json）                        │
└───────────────┬─────────────────────────────────────────────────────────┘
                │ 按「当前云盘提供方」分流（见第 4 节）
      ┌─────────┴───────────────────────────────┐
      │ 官方云盘（默认）                          │   自定义云盘（用户自己的云服务器 / NAS）
┌─────▼──────────────────────────────┐   ┌──────▼────────────────────────────────────┐
│ markd-backend（Rust）               │   │ 用户指定的存储（只读写 <根>/Markd/users/   │
│  /api/v1/cloud/*  元数据/权限/配额  │   │  <用户目录名>/ 这一个目录）：               │
│  PostgreSQL cloud_* 表              │   │  ① S3 兼容：OSS / TOS / COS / MinIO / R2  │
│    │ 签名 URL                      │   │  ② WebDAV：群晖 / 威联通 / Nextcloud / …  │
│    ▼                                │   │  ③ SFTP：自有 Linux 云服务器 / NAS         │
│ 对象存储 + CDN                      │   │  ④ 本地挂载目录：SMB/NFS 挂载的 NAS 或本机盘│
│ 对象 key = u/{uid}/{fid}/{rev}.zst  │   │                                            │
└────────────────────────────────────┘   └────────────────────────────────────────────┘
```

> 不论走哪条分支，**用户云目录**的形状一致（第 4.2 节）：`<根>/Markd/users/<用户目录名>/`，下面是用户可见的 `notes/`（按逻辑路径存放的普通 `.md`）与引擎私有的 `.markd/`（清单、租约、版本）。官方云盘由后端把逻辑目录映射到不可变对象 key，自定义云盘直接以真实目录树落盘。

### 3.1 关键设计决策

1. **本地优先（local-first）**：读永远先读本地工作副本，网络只用于「补没有的」和「校过期的」。断网、后端慢、CDN 抖动、自建服务器关机都不会让「打开文档」卡住。
2. **内容与 API 分离（官方云盘）**：文件正文不经过业务服务器。上传：后端签发预签名 PUT URL，客户端直接传对象存储；下载：后端签发短时签名 URL，客户端直接从 CDN 拉。自定义云盘没有 Markd 后端，由 `StorageProvider` 直连用户存储（S3 预签名 / WebDAV / SFTP / 本地目录）。
3. **版本对象不可变（官方云盘）**：对象 key 带 `rev`，一个 key 的内容永不改变 → CDN / 客户端都可以放心强缓存（`Cache-Control: immutable`）。自定义云盘为了「用户在自己存储里能直接看到明文 Markdown」，改为真实目录树 + `.markd/manifest.json` 记录版本，缓存与一致性策略相应降级（见 4.4 / 4.5）。
4. **编辑器零侵入**：云盘文档打开后就是本地工作副本的一个绝对路径，`open_file`、撤销历史、本地备份、导出全部照旧；同步是旁路的后台线程。
5. **复用已有基础设施**：登录态（`AccountStore` 的 token 对，401 自动 refresh）、会员权益（`EntitlementStore`，权益 key `cloud_sync` / `cloud_quota_bytes`）、双栈网络（`markd-core-net::dual_stack_agent`，IPv6 不通快速回退 IPv4）、SQLite/zstd/sha2 依赖都已在仓库里。
6. **云盘提供方可插拔**：官方云盘与自定义云盘共用同一套同步引擎、本地缓存与「秒开」路径，差异全部收在 `StorageProvider` 的能力位里（Range、条件写、服务端移动、预签名/直传），按能力自动降级（见第 4 节、6.9 节）。
7. **用户云目录隔离**：每个云盘配置（provider）下，所有读写都被限制在 `<根>/Markd/users/<用户目录名>/` 前缀内，路径规范化拒绝 `..` / 绝对路径 / 符号链接逃逸；用户存储里该目录之外的任何文件都不会被读取、修改或删除。

### 3.2 本地目录约定（`~/.markd/cloud/`）

```
~/.markd/cloud/
├── index.db                    # SQLite：cloud_files / pending_ops / transfers / kv(cursor, device_id)
│                               #   每条记录带 provider_id（'official' 或自定义云盘配置 id）
├── providers.json              # 自定义云盘配置（名称/类型/端点/根前缀/目录名/凭证），凭证字段本机加密，0600
├── files/
│   └── <provider_id>/<file_id>/
│       └── <name>.md           # 工作副本（真实明文文件；编辑器直接读写）
├── trash/                      # 云端删除或被替换下来的旧副本（保留 7 天）
└── tmp/
    └── <file_id>.<ts>.part     # 下载中的临时文件（写完校验通过才原子 rename 到 files/）
```

- 工作副本**存明文**而不是压缩 blob：Markdown 文本本来就小，解压反而增加打开耗时；用 `file_id` 做目录、`hash` 记在索引里做校验，天然兼容「改名/移动不重下」。
- 权限：目录 0700、文件 0600（与现有 `~/.markd/guangyapan.json` 的收紧策略一致）。
- 缓存上限（默认 500 MB，可在设置里调 100 MB–5 GB）：超限按 `last_opened_ms` LRU 淘汰**已干净**（无未上传修改）且未在标签页打开的工作副本；pin（离线可用/收藏）与正在打开的文档不淘汰。淘汰只删本地副本，云端索引保留（再次打开重新下载，官方云盘靠 CDN、局域网 NAS 走内网，都依然是毫秒级）。

## 4. 云盘提供方与用户云目录（自定义云盘）

### 4.1 两种来源、一套约定

| 模式 | 说明 | 是否依赖 Markd 后端 |
| --- | --- | --- |
| **官方云盘（默认）** | 登录 Markd 账号即可用；数据存在 Markd 的对象存储 + CDN，受账号配额约束 | 是 |
| **自定义云盘（BYO）** | 用户填自己服务器 / NAS 的地址与凭证；数据只在用户自己的存储里，不占 Markd 配额 | 否（只有功能开关走账号权益） |

自定义云盘第一期支持四种接入方式（覆盖自有云服务器与 NAS 的绝大多数情况）：

| 类型 | 典型对象 | 协议/实现 |
| --- | --- | --- |
| **S3 兼容对象存储** | 阿里 OSS、火山 TOS、腾讯 COS、MinIO、Cloudflare R2、Backblaze B2、自建 Ceph RGW | S3 协议 + SigV4（仓库 `image_host` 已有 TOS/OSS/COS 签名代码可复用） |
| **WebDAV** | 群晖、威联通、TrueNAS、Nextcloud、Alist、坚果云 | HTTP：`PROPFIND / GET / PUT / MOVE / DELETE`，Basic/Digest 认证，复用 `ureq` 长连接 |
| **SFTP** | 自有 Linux 云服务器、开启 SSH 的 NAS | `russh-sftp`（纯 Rust + rustls，仅此模式引入依赖） |
| **本地挂载目录** | NAS 通过 SMB/NFS 挂载到本机后的路径；或本机/移动硬盘目录 | `std::fs` 直接读写（局域网挂载，速度等同本地磁盘，最推荐给 NAS 用户） |

无论哪一种，**同一个 Markd 账号可以绑定多个云盘配置**（如「家里 NAS」「公司服务器」「官方云盘」），每个云盘各有独立的用户云目录；同一时刻只有一个「当前云盘」参与自动同步，其余只做浏览/手动操作（第一期：激活 1 个，切换在设置页完成）。

### 4.2 用户云目录约定（自动生成）

首次启用某个云盘时，客户端（官方云盘由后端在首次开启云盘时执行）在用户指定的根位置下**自动创建该用户的独立目录**。用户只需填「根」（桶名 / WebDAV 根路径 / SFTP 家目录 / 挂载点），其余层级由 Markd 生成，目录名可自定义（默认 `Markd`），用户目录名默认取账号标识（如 `u_1042` 或昵称 slug + 4 位短哈希，冲突时自动加后缀）：

```
<用户指定的根>/
└── Markd/                              ← 目录名可改（root_prefix），缺失时自动创建
    └── users/
        └── <用户目录名>/                ← 每个用户独立；创建后写进 workspace.json 校验
            ├── notes/                  ← 用户可见的真实文档树：普通 .md 明文，按逻辑路径存放
            │   ├── 工作/周报.md
            │   └── 读书笔记.md
            ├── assets/                 ← 文档引用的图片等附件（可选同步，见 13.2）
            └── .markd/                 ← 引擎私有目录（隐藏；自定义存储里也只占这一处）
                ├── workspace.json      ← workspace_id、账号绑定、布局版本、创建时间
                ├── manifest.json       ← file_id ↔ 逻辑路径、rev、hash、size、mtime、deleted 墓碑
                ├── manifest.bak        ← 上一版 manifest（写坏时回滚）
                ├── locks/<file_id>     ← 跨设备写租约（无条件写存储用，见 4.5）
                └── versions/<file_id>/<rev>.md   ← 版本历史（最近 N 版，可关闭；见 4.9）
```

- **为什么自定义云盘用 `notes/` 明文目录树，而不是官方云盘那样的 `u/{fid}/{rev}.zst` 对象键**：这是用户自己的存储，用户要能直接看到、直接用别的工具（文件管理器、Obsidian、脚本）读写自己的 Markdown，才不会觉得「同步进去的东西被锁进黑盒」。代价是「对象不可变 + CDN 强缓存」只对官方云盘生效，自定义云盘按下文 4.4 的能力位自动降级。
- **上传（保存）在自定义云盘上的落盘顺序**（保证任何时刻用户看到的要么是旧版、要么是新版，不会读到半截文件）：
  1. 先写临时对象 `notes/.tmp-<file_id>-<device>`（WebDAV/S3 写临时 key，SFTP/本地写 `.tmp` 名文件）；
  2. 回读校验大小（能取到 hash 则比对 hash）；
  3. 原子替换为目标 `notes/<逻辑路径>`（SFTP/本地/WebDAV 用 `rename`/`MOVE`；S3 没有 rename，直接 `PUT` 目标 key，或 `CopyObject + Delete`）；
  4. 更新 `.markd/manifest.json`（条件写 / 租约，见 4.5）；
  5. 若开启版本历史，写 `.markd/versions/<file_id>/<rev>.md`（滚动保留最近 N 版，超出删除最旧）。
- **越权与串号防护**：所有路径先规范化并校验必须落在 `<根>/<prefix>/users/<用户目录名>/` 前缀内；拒绝 `..`、绝对路径、控制字符、符号链接逃逸；启动/切换云盘时读 `workspace.json.workspace_id` 与本地索引核对，若该目录已被另一个账号/工作空间占用则拒绝激活并提示（避免两个账号互相覆盖）。
- **目录被删/被清空**：`notes/` 或 `.markd/` 缺失时视为「目录损坏」，不自动覆盖，提示用户选择「重建目录（云端当空盘，本地索引保留待重新上传）」。

### 4.3 `StorageProvider` 抽象与能力矩阵

```rust
pub struct Caps {
    pub range_read: bool,          // 支持 Range/offset 分段读（首段优先的前提）
    pub conditional_write: bool,   // 支持 If-Match / If-None-Match 条件写
    pub server_move: bool,         // 服务端重命名/移动（否则 copy + delete）
    pub presign: bool,             // 支持预签名 URL 直传/直下
    pub cdn: bool,                 // 有 CDN 加速（打开时可用 302 跳转）
    pub listing_etag: bool,        // 列表能带 ETag/LastModified 用于快速比对
    pub zstd: bool,                // 可协商 zstd 内容编码
}

pub trait StorageProvider: Send {
    fn caps(&self) -> Caps;
    fn stat(&self, rel: &str) -> Result<Option<RemoteStat>>;
    fn list(&self, rel_prefix: &str) -> Result<Vec<RemoteEntry>>;
    fn get(&self, rel: &str, range: Option<(u64, u64)>) -> Result<Box<dyn Read>>;
    fn put(&self, rel: &str, body: &mut dyn Read, len: u64, cond: Option<&str>) -> Result<PutOutcome>;
    fn delete(&self, rel: &str) -> Result<()>;
    fn r#move(&self, from: &str, to: &str) -> Result<()>;
    fn mkdir(&self, rel: &str) -> Result<()>;
    fn test_connection(&self) -> Result<ProbeReport>;   // 连通 + 写/读/删探针文件并清理
}
```

实现：`OfficialProvider`（后端 API + 预签名 + CDN）、`S3Provider`、`WebDavProvider`、`SftpProvider`（feature `sftp`）、`LocalDirProvider`（已挂载目录）。

| 能力 | 官方云盘 | S3 兼容 | WebDAV | SFTP | 本地挂载目录 |
| --- | --- | --- | --- | --- | --- |
| 分段读（Range） | ✅ | ✅ | ✅ 多数（群晖/坚果云支持；不支持则自动降级整文件读） | ✅（offset 读，但经 SSH 通道） | ✅（本地 seek） |
| 条件写（防覆盖） | ✅ `If-Match` | ✅ 较新实现支持 `If-Match`/`If-None-Match`，旧版降级为租约 | ⚠️ 尽力用 `ETag` + `If` 头，不稳时退化租约 | ❌ → 租约文件 | ✅ 本地文件锁 |
| 服务端移动/重命名 | ✅ | ⚠️ copy + delete | ✅ `MOVE` | ✅ `rename` | ✅ `rename` |
| 预签名 / CDN | ✅ 直传 + 302 到 CDN | ✅ 预签名直连（无 CDN） | ❌ 客户端经 API 直传 | ❌ 客户端经 SSH 直传 | — |
| 单次请求开销 / TTFB | 最低（CDN 就近） | 取决于桶所在区域 | 中（每请求可复用 TLS 连接） | 中高（SSH 通道复用） | 最低（内网/磁盘） |
| 秒开支撑 | 6 节全部策略 | 本地优先 + 预热 + 预取 + 首段 Range | 本地优先 + 预热 + 预取（按 Range 能力） | 本地优先 + 预热 + 预取（整文件） | 直接读，等同本地文件 |

> 能力探测：连接测试时用探针文件实测（能否 Range 读指定字节、能否带 `If-Match` 写、列表是否带 ETag），结果作为 `Caps` 事实而非只看类型，覆盖「同是 WebDAV 但实现差异很大」的情况。

### 4.4 「秒开」在自定义云盘上的降级规则（配合 6.9）

- **方案 A（本地缓存命中）对所有提供方完全一致**，并且对自定义云盘更重要：自建服务器 / NAS 走公网时带宽与 TTFB 不可控，命中本地缓存仍是 0 网络、< 20 ms；因此自定义云盘默认预取更积极、缓存上限提示更靠前。
- **未缓存时按 `Caps` 降级**：`range_read` → 首段优先（6.3）；不支持 Range（SFTP、部分 WebDAV）→ 整文件单请求（仍走长连接 + 若 `zstd` 则压缩协商；不做渐进加载）。无 CDN → 跳过 6.7 的 302 跳转，直接对用户存储地址发请求。
- **连接预热**：每个云盘配置各自维护长驻连接（HTTP keep-alive Agent / SSH 长连接 + 复用通道）；进入云盘页或切换到该云盘时预热；`LocalDirProvider` 预读目录元数据即可。
- **局域网优先**：对 WebDAV/SFTP 允许同时填「公网地址」与「局域网地址」，连接时并行探测（200 ms 超时）选较快的；`LocalDirProvider`（SMB/NFS 挂载）在家/公司直接走内网，速度等同本地文件。
- **吞吐自检**：首次连接下载 64 KB 探针样本估算 RTT 与带宽并写入该云盘配置；弱网（RTT > 150 ms 或 < 1 MB/s）自动把预取上限从 2 MB 降到 512 KB 且只预取最近 1 个。

### 4.5 自定义云盘上的并发、提交与变更检测（没有后端时）

官方云盘用后端 `rev` 做乐观并发；自定义云盘没有后端，改用「存储原语 + manifest」模拟同一套语义：

1. **提交前检查**：上传前先读 `.markd/manifest.json`，取该 `file_id` 的 `rev/hash` 与本地 `base_rev` 比对；不一致即等价于官方云盘的 409 → 走冲突策略（8.6，冲突副本放在 `notes/` 同目录）。
2. **manifest 的原子更新**：
   - 有 `conditional_write`：用 `If-Match: <manifest 的 ETag>` 做 CAS；失败则重读、按 `file_id` 粒度合并本设备的变更、重试（最多 3 次）；
   - 无条件写（SFTP、部分 WebDAV）：先抢租约 `.markd/locks/<file_id>`（独占创建，内容 = device_id + 时间戳 + 30 s 过期），拿到才写 `notes/` 与 manifest，写完更新 manifest 再释放租约；抢不到稍后重试，过期租约可抢占；
   - 写 manifest 一律「写 `.tmp` → 回读校验 JSON 可解析 → 替换目标 + 留 `.bak`」；发现损坏用 `.bak` 回滚。
3. **变更检测（云端 → 本机）**：没有长轮询，改为「30 s 定时 + 云盘页激活 + 手动立即同步」时 `list` 与本地索引比对（优先用 ETag/LastModified 判断，只有 hash 变了才下载）；拿到远端 manifest 后的合并/下载/冲突逻辑与 8.3 相同。
4. **删除与回收站**：自定义云盘没有服务端回收站，删除即移动到 `.markd/trash/<时间>-<file_id>-<name>`（保留 7 天由客户端清理），用户在自己的存储里仍可找回。
5. **配额**：自定义云盘不占 Markd 配额；能取到存储用量（S3/WebDAV 配额头、本地磁盘容量）则展示「自有存储已用 / 总量」，取不到就不显示配额条。

### 4.6 凭证与安全

- 自定义云盘配置存 `~/.markd/cloud/providers.json`（0600）；敏感字段（S3 SecretKey、WebDAV 密码、SFTP 密码/私钥口令）用本机密钥加密后存储（沿用 `markd-auth` 的本机密钥加密文件做法，**不用系统钥匙串 CLI**，避免 macOS 每次读取弹授权窗）。
- 凭证只在后台线程发起请求时读取，不写日志、不进崩溃报告、不落仓库。
- 最小权限建议写进引导文案：S3 用仅限该 bucket/prefix 的 AccessKey；WebDAV 用专用应用密码；SFTP 用专用账号并尽量 chroot 到家目录；**所有协议只读写 `<根>/Markd/users/<用户目录名>/`**。
- 「测试连接」按钮：依次检测建连/鉴权 → 列根目录 → 写探针文件 → 读回 → 删除，展示每步结果，不泄露凭证内容。

### 4.7 设置页「云盘提供方」与配置字段

`~/.markd/cloud/providers.json` 示意：

```json
{
  "active": "nas-home",
  "providers": [
    { "id": "official", "kind": "official", "name": "Markd 官方云盘", "quota": "entitlement" },
    { "id": "nas-home", "kind": "local_dir", "name": "家里 NAS（SMB 挂载）",
      "root": "/Volumes/Public", "root_prefix": "Markd", "user_dir": "u_1042" },
    { "id": "vps", "kind": "sftp", "name": "公司服务器",
      "endpoint": "sftp://example.com:22", "root": "/home/me", "root_prefix": "Markd",
      "user_dir": "u_1042", "username": "markd", "auth": "key", "secret": "<encrypted>" },
    { "id": "oss", "kind": "s3", "name": "阿里云 OSS",
      "endpoint": "https://oss-cn-hangzhou.aliyuncs.com", "bucket": "my-notes",
      "root_prefix": "Markd", "user_dir": "u_1042", "region": "cn-hangzhou",
      "access_key_id": "…", "secret_access_key": "<encrypted>" },
    { "id": "nas-dav", "kind": "webdav", "name": "威联通 WebDAV",
      "endpoint": "https://nas.example.com:5006", "lan_endpoint": "http://192.168.1.10:5006",
      "root": "/share/Notes", "root_prefix": "Markd", "user_dir": "u_1042",
      "username": "markd", "secret": "<encrypted>" }
  ]
}
```

首次添加某个云盘的流程：选类型 → 填地址/根/凭证 →「测试连接」→「初始化用户目录」（自动创建 `Markd/users/<用户目录名>/{notes,assets,.markd}` 并写 `workspace.json`）→ 设为当前云盘。

### 4.8 官方云盘与自定义云盘的数据互通？

**不互通**：两份独立的数据与目录。切换「当前云盘」只是把同步引擎的指针从 A 指向 B，本地按 `provider_id` 分别缓存；不会自动把 A 的文件搬到 B（需要时用户可在云盘页「下载到本地」再上传到另一云盘，或后续做「云盘之间复制」）。

### 4.9 版本历史差异

- 官方云盘：版本对象在对象存储里（`cloud_file_versions` 表），由后端清理；
- 自定义云盘：`.markd/versions/<file_id>/<rev>.md` 仅存**最近 N 版**（默认 10，可关闭），超过就删最旧；这是为了不把用户自己的存储撑爆；需要更长的历史仍靠 `markd-core-backup` 的本地版本备份。


## 5. 技术选型

| 层 | 选型 | 理由 |
| --- | --- | --- |
| 客户端 HTTP | 现有 `ureq 3.5` + `rustls`，经 `markd-core-net::dual_stack_agent` 构建长驻 `Agent`（keep-alive 连接池） | 不引新重型依赖；Markdown 单文件通常一个 GET 就够，HTTP/1.1 复用连接即可。后续若需要多路复用再单点换成 `h2`/`reqwest` |
| 自定义云盘协议 | S3 兼容：SigV4 签名（复用 `image_host` 的 TOS/OSS/COS V4 签名实现思路）；WebDAV：`ureq` + `PROPFIND/GET/PUT/MOVE`；本地挂载目录：`std::fs`；SFTP：`russh-sftp`（纯 Rust + rustls，仅在启用 SFTP 时编译） | 标准协议覆盖自有云服务器与 NAS 的绝大多数情况；NAS 优先本地挂载目录或同局域网 WebDAV，速度最接近本地盘 |
| 客户端本地索引 | `rusqlite`（bundled，已有） | 与 `markd-core-backup` 同一套做法，WAL 模式，开箱即用 |
| 压缩 | `zstd`（已有），文本压缩级别 3 | 1 MB Markdown 约压到 150–250 KB，弱网下首包更小 |
| 校验 | `sha2`（已有）SHA-256，流式哈希 | 与对象 ETag、`rev` 配合做完整性校验 |
| 后端 | `markd-backend`（Rust，现有账号服务扩展 `/api/v1/cloud/*`） | 与登录/会员同一套鉴权、限流、审计；**只服务官方云盘**，自定义云盘不经后端（仅功能开关走账号权益） |
| 数据库 | PostgreSQL（已有） | 现有后端即 PostgreSQL；`cloud_files` 等表见第 9 节 |
| 对象存储（官方云盘） | 任意 S3 兼容（阿里 OSS / 火山 TOS / 腾讯 COS）+ CDN；必要时本地磁盘模拟器 | 图床模块已经对接过多家；内容分发交给 CDN |
| 凭证存储（自定义云盘） | `~/.markd/cloud/providers.json`，敏感字段本机密钥加密（沿用 `markd-auth` 做法，不用系统钥匙串 CLI） | 避免 macOS 反复弹钥匙串授权窗；权限 0600 |
| 设备/增量游标 | `cloud_changes` 自增 `seq` + 长轮询（25 s 挂起）（官方云盘） | 无需 WebSocket/SSE 基础设施；变更量小。自定义云盘用定时 + 激活时 list 比对（4.5） |

> 新增依赖：**官方云盘与 S3 / WebDAV / 本地挂载目录零新增**（`notify` 文件监听也先不引，用「保存钩子 + 前台定时轻扫描」替代，见 8.1）；仅「自定义 SFTP」引入 `russh-sftp`（+ `russh`，纯 Rust + rustls，不依赖系统 OpenSSL），用可选 feature `sftp` 隔离。

## 6. 「云端文档打开要非常快」专项设计（核心）

### 6.1 打开路径拆解与目标预算

传统「先下载再打开」链路的耗时大头是：DNS → TCP → TLS（冷启动 2–3 个 RTT，跨境/弱网可达 300–500 ms）→ 列目录/查元数据（1 RTT）→ 下正文（1+ RTT）→ 写临时文件 → 读文件 → 解析/排版。任何一环走网络，打开就慢。

本方案把打开分成三条路径，各自有明确预算（1 MB 文档，RTT 30 ms，100 Mbps 宽带）：

| 场景 | 网络动作 | 首屏可见（P50 / P95） | 完整可用 |
| --- | --- | --- | --- |
| **A. 已缓存文档**（下载过 / 打开过） | **0 次网络请求**（同步校验异步做） | **< 20 ms / < 60 ms** | 即首屏 |
| **B. 未缓存文档**（列表页点击，连接已预热） | 1 个 RTT 拿首段 256 KB（zstd 后约 40–60 KB） | **< 120 ms / < 300 ms** | 剩余字节后台 100–400 ms 内补齐 |
| **C. 未缓存 + 冷连接**（启动后第一次联网） | 额外 1–2 个 RTT（TCP+TLS） | < 300 ms / < 600 ms | 同上 |

> 对照：现有「下载到本地再双击打开」的流程在同样网络下通常 1–3 s。方案 A 对「第二次打开」是真正的本地文件速度；方案 B 对「第一次打开」压到一次往返。

### 6.2 方案 A：本地优先打开（命中缓存零网络）

**判定**（`open_cloud_file(file_id)`）：

1. 从内存里的 `cloud_files` 视图（进程启动时由 `index.db` 一次性载入）取该文件元数据（已有 `path / rev / hash`）；
2. `files/<provider_id>/<file_id>/<name>` 存在且文件大小等于 `size` → **直接用本地路径走现有 `open_file` 链路**（小文件同步读完，10 MB 以上走现有 `start_document_load` 后台加载）；
3. 校验放在**打开之后**：后台线程重算 sha256（大文件分块流式）比对索引；不一致说明本地被外部改坏 → 静默重下覆盖；
4. 再异步问一次云端「这个 file 的 head 还是不是这个 rev」（合并进目录的增量刷新里，不单独发请求；自定义云盘则在定时比对 manifest 时确认）：是则什么都不做；不是则按 6.4 的「云端有更新」处理。

关键点：**打开动作不等待任何网络结果**。哪怕此刻完全断网，命中的文档照常打开，只是顶部状态提示「离线，云端更新将在联网后同步」。

### 6.3 方案 B：未缓存文档的「首段优先 + 后台补全」

云盘列表页返回的每条元数据里已经包含 `size / hash / rev / 签名下载 URL`，所以点击时**不需要再查一次元数据**，直接发起下载：

```
点击
 ├─ 0 ms      建标签页占位：标题、位置、大小立刻显示（不阻塞 UI）
 ├─ 0.5 ms    后台线程发起 GET（Range: bytes=0-262143，Accept-Encoding: zstd，签名 URL，连接复用）
 ├─ ~1 RTT    收到首段 → 流式 zstd 解码 → 写入 tmp/*.part
 ├─ +3~10 ms  命中首个「安全块边界」→ 解析首段 → 首屏渲染完成（标签页从占位切换为正文）
 └─ 后台      继续收剩余字节 → 写完 → sha256 全程流式校验 == meta.hash → 原子 rename 到 files/ → 更新索引 cached
```

- **首段大小 256 KB**（可调）：对 99% 的个人 Markdown 文档（< 256 KB 原始字节）意味着**一次请求就把全文拿完**，渐进路径退化为「全量下载」，不存在半截语法问题。
- **安全块边界**：首段只解析到「最后一个完整行且不在未闭合围栏块（` ``` ` / `$` 等）内部」的位置；之后的尾部先不显示（标签页底部显示一条细的「正在从云盘加载剩余内容…」提示条，不遮挡、不抢焦点、不出现进度弹窗）。
- **大文件（> 2 MB）才启用真正的渐进加载**（见 6.3.1），普通文档不做花哨的分片，避免「半截表格/半截围栏」的渲染抖动。
- **下载与复用合一（singleflight）**：正在预取或正在下载的文件被点击时，直接复用同一个进行中的任务，不重复发请求。
- **失败可恢复**：网络错误时标签页保留占位并显示「下载失败 · 重试」；已写入的 `.part` 保留，重试走 `Range: bytes=<已收字节>-` 断点续传；校验失败丢弃重下（最多 1 次）。

#### 6.3.1 大文档（> 2 MB）渐进加载（M3，可选档）

- 分块 256 KB，顺序请求（弱网下 2 并发 Range 预取下一块，乱序到达用块缓冲拼装）；
- 需要新增 `Document::append_source(&mut self, tail: &str)`：对追加的尾部做独立解析并追加到 `blocks`，同步增量更新大纲与统计（既有 `edit_block` 单块增量路径的先例）；**绝不重新解析全篇、不重建视口**，滚动位置与选区不受影响；
- 追加过程中若上一个块是未闭合围栏，把围栏状态带入下一段解析；
- 验收：10 MB 文档，首屏 < 300 ms，追加过程滚动不跳、光标不丢、大纲逐步补齐。

### 6.4 命中缓存但云端有更新（不打断用户）

| 本地状态 | 云端状态 | 行为 |
| --- | --- | --- |
| 干净（`dirty = 0`） | 同 `rev` | 直接用本地打开，无提示 |
| 干净 | 新 `rev` | **立刻用本地旧副本打开（秒开）** + 后台下载新版本到 `tmp/` → 校验通过后：若该文档未在当前标签页打开 → 直接替换工作副本并更新索引；若正打开 → 标签页右上角出现「云端有新版本 · 刷新」小徽标，点击或无修改空闲 30 s 后热替换（保留滚动位置，替换前快照进本地备份） |
| 有未上传修改（`dirty = 1`） | 同 `rev` | 本地打开，进入上传队列（立即尝试） |
| 有未上传修改 | 新 `rev` | 本地打开，**不覆盖**；上传时 `base_rev` 不匹配 → 走冲突策略（8.6），生成冲突副本 |

### 6.5 连接预热与连接复用（省掉冷启动 RTT）

- `CloudClient` 持有两个长驻 `ureq::Agent`（API 域、CDN 域），keep-alive，连接池默认 4 条；
- **预热时机**：① 登录成功 / 启动时有登录态 → 后台对 API 域发一次极轻的 `GET /api/v1/cloud/ping`（或复用启动时的设备上报）；② 进入首页「云盘」页 → 立即对 CDN 域发一个 0 字节 `HEAD` 探测（拿到签名 URL 前先对 CDN 域建连）；③ 列表页停留 > 400 ms 且空闲 → 对当前页第一条文件发起预取（6.6）。
- 预热请求全部在后台低优先级线程，失败静默（不影响任何功能）。
- TLS 会话复用交给 rustls 的会话票据（`Agent` 长驻即可）；HTTP/1.1 keep-alive 默认 90 s 内复用，CDN 返回 4xx/5xx 或连接关闭时自动重连。

### 6.6 预取（让「点开」变成方案 A）

- **触发**：首页「云盘」页或云盘列表加载完成后，空闲 500 ms，挑「最近打开 / pin / 当前可见的前 3 个」文件；
- **预算**：单文件 ≤ 2 MB、单次会话预取不超过 3 个、不抢占用户点击的下载（点击优先，预取让路）；
- **流量策略**：设置项「仅 Wi-Fi 预取 / 始终 / 从不」，默认「始终」但仅对 ≤ 2 MB 生效；用户可在设置页关闭；
- **效果**：列表页看一眼，点开就是本地命中的 20 ms。

### 6.7 服务端配合（同样关键）

1. 列表接口**只返回元数据**，不内嵌正文；支持 `If-None-Match` 整体 304（目录没变时一个空响应）。
2. 下载走 CDN + 签名 URL；签名参数不参与 CDN 缓存键（或把 `rev` 放进路径），边缘命中率高。
3. 对象响应头：`Content-Encoding: zstd`（以 `x-markd-encoding: zstd` 显式声明，客户端按此解码，避免中间层二次编码）、`Cache-Control: public, max-age=31536000, immutable`、`Accept-Ranges: bytes`、`ETag: "<sha256-prefix>"`。
4. 接入点就近：后端按用户出口 IP 返回最近区域 CDN 域名（国内多线 + 海外节点），避免「全国用户都回源华东」。
5. 服务端把「`GET /files/{id}/content`」做成 302 到 CDN，**不经过业务进程转发**；302 响应带 `Cache-Control: no-store`（签名 URL 有时效）。

### 6.8 埋点与验收口径

在 `markd-core-cloud` 里埋一条结构化耗时记录（写入 `~/.markd/cloud/metrics.log`，最近 200 条滚动）：

```
{trace_id, file_id, cached(hit/miss), warm(true/false), size,
 t_click, t_meta, t_first_byte, t_first_frame, t_done, bytes, via_cdn}
```

验收（任何一项不达标不算完成）：

- 方案 A（已缓存）：连续打开 50 次，`t_first_frame - t_click` **P50 < 20 ms、P95 < 60 ms**；
- 方案 B（未缓存，mock 服务端注入 30 ms RTT、1 MB 文档）：**P50 < 120 ms、P95 < 300 ms**，且没有任何一帧 UI 卡顿 > 50 ms；
- 冷启动到首页云盘列表可交互：**P95 < 500 ms**（列表来自本地索引 + 后台刷新）；
- 断网状态下打开已缓存文档：功能完全正常，仅提示离线；
- 回归：现有本地文档打开路径的耗时不变（云盘逻辑不得进入 `open_file` 热路径的条件分支之外）。

### 6.9 自定义云盘上的打开路径（降级规则）

自定义云盘的打开路径与上面共用同一套机制，只有几处按 `StorageProvider::caps()` 变化（能力矩阵见 4.3）：

| 环节 | 官方云盘 | 自定义云盘（S3 / WebDAV / SFTP / 本地挂载） |
| --- | --- | --- |
| 已缓存打开（方案 A） | 读本地工作副本，0 网络，< 20 ms | **完全相同**（自定义云盘首开更依赖缓存） |
| 未缓存首段（方案 B） | Range 256 KB + zstd + CDN | 支持 Range 则同样首段优先（`s3`/`webdav`/`local_dir`）；SFTP 与不支持 Range 的 WebDAV → 整文件单请求，不做渐进 |
| 连接预热（6.5） | 预热 API 域 + CDN 域 | 预热**该云盘自己的端点**：HTTP 长连接（S3/WebDAV）或 SSH 长连接（SFTP）；`LocalDirProvider` 无需预热 |
| 预取（6.6） | 默认开，≤ 2 MB | 默认开；连接测试测得的带宽 < 1 MB/s 或 RTT > 150 ms 时降为 ≤ 512 KB、只预取最近 1 个（4.4） |
| 列表元数据 | 后端返回（含签名 URL） | 首次进入该目录需 `list` 一次（WebDAV PROPFIND / S3 ListObjectsV2 / SFTP readdir / 本地 readdir）；之后用本地索引秒开展示，后台刷新 |
| 局域网 NAS | — | WebDAV/SFTP 填了 `lan_endpoint` 时优先内网地址；SMB/NFS 挂载的 `local_dir` 等同本地文件，无网络往返 |

验收补充：`local_dir` 云盘（本机目录模拟 NAS 挂载）：未缓存打开 1 MB 文档首屏 **P95 < 80 ms**；`webdav`/`s3` 接本地 mock（30 ms RTT）与官方云盘同一口径（P50 < 120 ms、P95 < 300 ms）；SFTP 仅要求首屏 P95 < 600 ms（受 SSH 通道与整文件读限制，仍明显快于「下载到本地再打开」）。

## 7. 云盘功能与交互设计（UI）

### 7.1 首页「云文件」分组下的「Markd 云盘」

首页侧栏「云文件」分组（现有 `home_cloud_sub`：0 云服务器 FTP / 1 光鸭云盘）新增第 2 项 **「Markd 云盘」**（放在最前；未登录显示登录引导卡片，自定义云盘模式未登录也可用）：

- **顶部**：左侧「当前云盘」下拉（`Markd 官方云盘` / `家里 NAS` / `公司服务器` …，末尾「管理云盘提供方…」跳设置页）+ 账号头像 + 容量条（官方云盘：已用 / 配额与会员标识；自定义云盘：显示为该云盘根目录，不占 Markd 配额，能取到容量则显示自有存储用量）+ 同步状态胶囊（`已同步` / `同步中 n` / `离线`）+ 「上传文件 / 上传文件夹」按钮；
- **路径栏**：根节点显示为 `Markd 云盘 / 笔记`，其上的 root_prefix 与用户目录名不暴露给用户看（用户视角就是自己的云盘根目录 `notes/`）；面包屑 + 新建文件夹 + 搜索框（客户端按文件名过滤当前已加载目录，服务端搜索后续）；
- **列表**：名称（Markdown 图标/文件夹）、大小、修改时间、同步状态列（`☁ 仅云端` / `⬇ 已缓存` / `⟳ 同步中` / `⚠ 冲突`）、操作菜单（打开、下载到本地、固定到离线、版本历史、重命名、移动、删除）；
- **单击 = 直接打开**（走第 6 节秒开链路，不要先弹下载对话框）；右键/更多里有「下载到…」选择本地目录（保留原目录结构批量下载）；拖拽文件进页面 = 上传；
- **空状态 / 离线状态 / 未登录 / 自定义云盘未初始化**：各自独立文案与插画位，不与 FTP 页混用状态。

### 7.2 编辑器内的云盘痕迹（克制）

- 标签页标题前加一个小云朵图标（仅云盘文档）；同步状态不常驻编辑器，只在标签页右侧或状态栏左侧用一个 12px 图标表达：`✓`（已同步，悬停才显示文字）、`↑`（保存中/上传中，带旋转动画）、`⚠`（冲突/失败，点击弹说明）、`☁`（尚未落盘，极少数）。
- 状态栏：当前标签是云盘文档时，在文件类型前显示「云盘 · 已同步 2 秒前」的紧凑文字，点击打开云盘页定位到该文件。
- 冲突提示条：文档顶部一条贴主题的提示条（非模态）：「云端有另一个版本（来自 MacBook · 14:05）已保存为冲突副本：[打开副本]」，可关闭。

### 7.3 菜单与命令

新增 `Command` 变体（按 AGENTS.md 的完整链路：`command.rs` → `actions.rs` → `menu.rs` → `native_menu.rs`）：

- `CloudOpenPage`（打开云盘页）、`CloudSyncNow`（立即同步）、`CloudSaveVersion`（上传当前并保留版本）、`CloudShowVersions`（当前文档版本历史，P2 可延后）。

### 7.4 设置页新增「云盘」分组（`markd-ui-settings`）

| 项 | 说明 | 默认 |
| --- | --- | --- |
| 当前云盘 | 下拉选择激活的云盘提供方（官方云盘 / 已添加的自定义云盘） | 官方云盘 |
| 云盘提供方 | 管理自定义云盘：添加（选类型 S3 兼容 / WebDAV / SFTP / 本地挂载目录）、编辑、测试连接、初始化用户目录、删除配置（只删本机配置，不动用户存储里的文件） | 仅官方云盘 |
| 云盘同步总开关 | 关闭时不做任何自动上传/拉取，仍可手动下载 | 开（登录后；自定义云盘添加后即开） |
| 自动同步 | 保存后自动上传；关闭后仅手动「同步到云盘」 | 开 |
| 缓存上限 | 100 MB / 500 MB / 2 GB / 5 GB | 500 MB |
| 预取 | 列表空闲时预取最近文件（≤ 2 MB） | 开 |
| 流量策略 | 始终 / 仅 Wi-Fi / 从不 | 始终 |
| 冲突处理 | 保留冲突副本（推荐） / 云端优先 / 本地优先 | 冲突副本 |
| 清空缓存 | 删除所有工作副本（保留索引与 `providers.json`），弹确认并显示释放空间 | — |
| 账号与设备 | 当前账号、已登录设备列表、退出登录（自定义云盘配置属于本机设置，退出登录不清除） | — |

> 自定义云盘不显示配额/会员限制（只受用户自己的存储容量限制）；云盘功能本身是否会员专属由 `cloud_sync` 权益决定（见 13.2）。

## 8. 同步引擎设计

### 8.1 变更检测（本地 → 待上传）

- **主路径：保存钩子**。编辑器保存（含 `Cmd+S` 自动保存、关闭标签页前 flush）后调用 `cloud::notify_local_saved(path)`：按路径查 `file_id` → 去抖 800 ms（连续输入只会触发一次）→ 入上传队列；
- **兜底：前台轻扫描**。每 5 s（仅窗口聚焦时）扫描 `files/*/*/` 的 `(mtime, size)` 与索引比对，兜住外部编辑器（Typora 等）改动或崩溃恢复；
- **打开前比对**：文档打开时若本地 `mtime/size` 与索引记录不一致 → 标记 `dirty` 入队再做冲突判断；
- 不引 `notify`：Markdown 工作副本数量有限（本地缓存上限内的文件），轮询成本可忽略，且跨平台行为一致。

### 8.2 上传

> 以下以**官方云盘**为例（后端签发预签名 + `complete` 落库）。自定义云盘没有后端，同一流程映射到用户云目录的落盘顺序（临时对象 → 校验 → 原子替换 `notes/<逻辑路径>` → 更新 `.markd/manifest.json`（条件写/租约）→ 可选写 `versions/`），见 4.2 / 4.5；`base_rev` 冲突的判定与冲突副本策略（8.6）完全一致。

1. 后台线程读工作副本 → 流式 `sha256`；若 `hash == cloud_files.hash` → **no-op**（改回原样/仅触摸时间不产生版本）；
2. `POST /api/v1/cloud/files/{id}/uploads`，带 `base_rev`、`hash`、`size`；后端校验：`base_rev == 当前 rev` 且配额足够 → 返回 `{upload_url, rev: base_rev+1, expires_at}`；
3. 若 API 判定「服务端已有相同 hash 的版本（比如说另一台设备刚传了一样内容）」→ 直接返回成功的 `rev`，客户端跳过上传（秒传）；
4. 客户端 zstd 压缩（边压边传，或先压到 `tmp/` 再传，小文件直接整块），`PUT upload_url`（`Content-Type: application/x-markdown`、`x-markd-encoding: zstd`），失败重试 3 次指数退避（2 s / 8 s / 30 s），成功后 `POST .../uploads/{upload_id}/complete` 让后端落元数据并 bump `rev`；
5. 大文件（> 16 MB，如带大量内嵌 base64 的长文）走分片上传：4 MB 一片，`PUT` 带 `part` 参数，失败只重传该片；对象存储侧按分片合并；
6. 上传成功后更新索引 `rev / hash / dirty = 0 / synced_at`，发事件让 UI 更新徽标。

### 8.3 变更流（云端 → 本机）

> 官方云盘用长轮询；自定义云盘没有后端推送，改为定时（30 s）+ 云盘页激活 + 手动同步时 `list` 比对 manifest（见 4.5），拿到远端变更后的处理逻辑与下面相同。

- `GET /api/v1/cloud/changes?since=<cursor>&wait=25`：有变更或 25 s 超时返回 `{cursor, changes: [...]}`，客户端收到立刻再挂下一次（长轮询）；
- 前台激活 / 窗口获得焦点 / 上传完成后 → 额外触发一次 `sync_now`；
- 变更条目：`{seq, file_id, rev, hash, size, path, kind: upsert|delete|move, updated_at, device_id}`；
- 客户端处理：
  - `device_id == 自己`：忽略（自己的上传已经确认）；
  - `upsert`：更新索引；若本地有已缓存且**干净**的副本 → 后台拉取新版本并按 6.4 替换/打徽标；未缓存 → 只更新索引；
  - `delete`：索引标 `deleted`，本地副本移到回收站目录 `~/.markd/cloud/trash/`（保留 7 天，可恢复），若在标签页打开则提示「云端已删除」但不强行关标签；
  - `move/rename`：按 `file_id` 更新索引里的 `path/name`，若本地已缓存且干净 → 同步改工作副本文件名（打开中的标签页不受影响）。

### 8.4 离线队列与重试

- 所有待上传/待下载/待删除操作落 `pending_ops` 表（含 `retries`、`next_retry_at`）；进程重启后继续；
- 网络不可用（`markd-core-net::network_available` 为 false 或请求超时）→ 队列暂停，状态胶囊显示「离线 · n 项待同步」，网络恢复后按 `next_retry_at` 顺序执行；
- 退避：2 s → 8 s → 30 s → 2 min → 10 min（上限），手动「立即同步」清零退避；
- 同一文件的多次保存合并为队列里的一条（只保留最新快照）。

### 8.5 删除、回收站与配额

- 删除默认「移到云盘回收站」（服务端 `deleted_at` 软删，对象保留 30 天清理任务）；自定义云盘则移到 `.markd/trash/`（4.5）；
- 本地删除工作副本（清缓存）不等于云端删除：`清空缓存`/LRU 只删本地文件，不产生云端操作；只有云盘页/菜单里的「删除」才入队列发 `DELETE`；
- 配额（**仅官方云盘**）：`cloud_usage` 由后端在上传 complete 时原子累加（`bytes_used`），删除时在回收站过期清理时扣减；超配额时上传接口返回 413 + 明确文案，客户端在上传前显示容量条预警；**自定义云盘不占 Markd 配额**，用量由用户自己的存储决定（4.5）；
- 免费/会员额度走既有 `EntitlementStore`：权益 key `cloud_sync`（是否可用）、`cloud_quota_bytes`（配额），**具体数值待产品确认**（建议：免费 1 GB / 会员 100 GB，仅作占位）。

### 8.6 冲突处理（第一期：永不丢内容）

判定冲突的唯一条件：上传时后端发现 `base_rev != 当前 rev` → 409，返回云端当前 head（`rev / hash / updated_by_device_name / updated_at`）。自定义云盘没有后端 409，判定等价为「读到的 `.markd/manifest.json` 中该 `file_id` 的 `rev/hash` 与本地 `base_rev` 不一致」（4.5），策略表相同。

| 策略（设置项） | 行为 |
| --- | --- |
| **保留冲突副本（默认）** | 把本地内容作为**新文件**上传：`<原目录>/<原名> (冲突副本 来自 <设备名> <日期 时间>).md`，原文件保持云端版本；若本地副本内容与云端 head 恰好相同（hash 相等）→ 直接算同步成功，不产生副本 |
| 云端优先 | 本地修改另存进本地备份（`markd-core-backup` 快照）后丢弃，拉取云端版本覆盖工作副本 |
| 本地优先 | 用本地内容强制覆盖云端（`force=true`，`rev` 仍 +1，旧版保留在版本表里可回滚） |

冲突副本命名固定规则，UI 提示条给出「打开副本 / 查看云端版本」两个按钮。第二期再评估块级三方合并（复用 `markd-core-backup` 的逐行 diff 能力：以 `base_rev` 内容为 base，做行级 merge，无重叠改动自动合并）。

### 8.7 线程与事件模型

沿用 `markd-core-remote::remote::guangyapan` 的 Worker 模式：

- `CloudWorker` 持有一个控制线程（事件循环，收 `CloudRequest`）+ 一个 2 线程的小型传输池（下载/上传/哈希，互不阻塞）；所有状态只在控制线程里改动（索引写入也只由它做），UI 收到 `CloudEvent` 后在主线程刷新；
- `CloudEvent`：`FileListUpdated`、`TransferProgress{file_id, done, total}`、`FileDownloaded{file_id, path}`、`SyncStateChanged`、`Conflict{file_id, copy_path}`、`Error{...}`、`QuotaUpdated`。
- UI 轮询事件通道（每帧 `try_recv`，与现有 `poll_document_load` 相同套路），不阻塞、不跨线程碰 `egui::Context`。

## 9. 后端设计（`markd-backend` 扩展）

> 本节只描述**官方云盘**的后端。用户自定义云盘（自有服务器 / NAS）不经过 Markd 后端，元数据保存在用户云目录的 `.markd/` 里（见第 4 节），后端只保留账号、会员权益（`cloud_sync` / `cloud_quota_bytes`）这类公共能力。

### 9.1 数据表（PostgreSQL）

```sql
-- 云盘文件（当前 head）；路径为逻辑路径，唯一约束仅对未删除行生效
CREATE TABLE cloud_files (
    file_id        UUID PRIMARY KEY,
    user_id        BIGINT NOT NULL REFERENCES users(id),
    path           TEXT   NOT NULL,              -- 规范化后的目录路径，不含文件名，'' 表示根
    name           TEXT   NOT NULL,              -- 文件名（含扩展名）
    size_bytes     BIGINT NOT NULL DEFAULT 0,    -- 原始字节数
    content_hash   TEXT   NOT NULL DEFAULT '',   -- SHA-256 hex
    rev            BIGINT NOT NULL DEFAULT 0,    -- 每次成功写入 +1
    encoding       TEXT   NOT NULL DEFAULT 'zstd',
    storage_key    TEXT   NOT NULL DEFAULT '',   -- 对象存储 key：u/{uid}/{fid}/{rev}.zst
    updated_by     UUID,                         -- 最近写入的设备
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at     TIMESTAMPTZ                   -- 软删（回收站），过期后清理对象
);
CREATE UNIQUE INDEX cloud_files_active_path
    ON cloud_files (user_id, path, name) WHERE deleted_at IS NULL;
CREATE INDEX cloud_files_user_updated ON cloud_files (user_id, updated_at DESC) WHERE deleted_at IS NULL;

-- 版本历史（对象不可变：每个 rev 对应一个对象存储 key）
CREATE TABLE cloud_file_versions (
    file_id      UUID   NOT NULL REFERENCES cloud_files(file_id) ON DELETE CASCADE,
    rev          BIGINT NOT NULL,
    content_hash TEXT   NOT NULL,
    size_bytes   BIGINT NOT NULL,
    storage_key  TEXT   NOT NULL,
    encoding     TEXT   NOT NULL DEFAULT 'zstd',
    device_id    UUID,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (file_id, rev)
);

-- 变更流水：客户端增量游标（也是多设备通知的唯一来源）
CREATE TABLE cloud_changes (
    seq         BIGSERIAL PRIMARY KEY,
    user_id     BIGINT NOT NULL,
    file_id     UUID   NOT NULL,
    rev         BIGINT NOT NULL DEFAULT 0,
    kind        TEXT   NOT NULL,      -- upsert | delete | move | restore
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX cloud_changes_user_seq ON cloud_changes (user_id, seq);

-- 设备
CREATE TABLE cloud_devices (
    device_id     UUID PRIMARY KEY,
    user_id       BIGINT NOT NULL,
    name          TEXT   NOT NULL,      -- 用户可改的设备名
    platform      TEXT   NOT NULL,      -- macos | windows | linux
    last_seen_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX cloud_devices_user ON cloud_devices (user_id);

-- 用量/配额
CREATE TABLE cloud_usage (
    user_id      BIGINT PRIMARY KEY,
    bytes_used   BIGINT NOT NULL DEFAULT 0,
    file_count   INT    NOT NULL DEFAULT 0,
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 预留（第二期）：分享链接
CREATE TABLE cloud_share_links (
    token       TEXT PRIMARY KEY,
    file_id     UUID NOT NULL,
    user_id     BIGINT NOT NULL,
    permission  TEXT NOT NULL DEFAULT 'read',   -- read | edit
    expires_at  TIMESTAMPTZ,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
```

> 约束说明：不随意新增表——以上 6 张表即第一期全部；上传会话（预签名 URL 的临时记录）不落库，用无状态签名（HMAC 绑 `file_id + rev + hash + exp`）实现，避免多一张表。

### 9.2 接口一览（前缀 `/api/v1/cloud`，鉴权：`Authorization: Bearer <access_token>`）

| 方法 & 路径 | 作用 | 关键点 |
| --- | --- | --- |
| `GET /ping` | 连通性/预热 | 204，无正文 |
| `POST /devices` | 上报/注册设备（启动时一次） | 返回 `device_id`（首次由客户端生成 UUID 存 `index.db`） |
| `GET /files?path=&cursor=&limit=200` | 列目录（元数据） | 支持 `If-None-Match` → 304；`cursor` 用于大目录分页；**不返回正文** |
| `GET /files/{id}` | 单文件元数据 | `{file_id, path, name, size, hash, rev, updated_at, updated_by, download_url}` |
| `GET /files/{id}/content?rev=` | 下载 | 302 → CDN（签名 URL，5 分钟有效）；不传 `rev` 取 head |
| `POST /files` | 新建空文件 / 新建文件夹 / 移动 / 重命名 | body `{op, file_id?, path, name}`；重命名/移动不改 `file_id`，`rev` 不变但 `seq` 发生变更 |
| `DELETE /files/{id}` | 软删到回收站 | 写 `delete` 变更 |
| `POST /files/{id}/uploads` | 申请上传 | body `{base_rev, hash, size, encoding}`；校验配额与 `base_rev`；`hash` 已存在同内容 → 返回 `{status:"already_exists", rev}`（秒传）；否则返回 `{upload_id, rev: base_rev+1, upload_url, expires_at}`（预签名 PUT 到对象存储） |
| `POST /files/{id}/uploads/{upload_id}/complete` | 确认上传完成 | 服务端 HEAD 对象校验大小/sha 元数据 → 更新 `cloud_files`、插 `cloud_file_versions`、写 `upsert` 变更、累加 `cloud_usage`；409 时返回云端 head |
| `PUT /files/{id}/uploads/{upload_id}/parts/{n}` | 大文件分片（>16 MB） | 返回分片 ETag；完成时提交 part 列表 |
| `GET /changes?since=<seq>&wait=25` | 增量变更（长轮询） | 有变更立即返回，否则挂起至多 25 s 返回空；返回新 `cursor` |
| `GET /files/{id}/versions` | 版本列表（P2） | 元数据列表，可对任一 `rev` 取下载 URL |
| `GET /usage` | 配额与用量 | `{bytes_used, file_count, quota_bytes}` |
| `GET /files/{id}/url?rev=` | 重新签发下载 URL | 缓存过期 / 需要特定版本时用 |

响应统一错误体沿用 `markd-auth` 的 `{"error":{"code","message"}}`；409 冲突额外带 `head: {rev, hash, updated_at, device_name}`。

### 9.3 预签名与安全

- 上传：`PUT` 预签名绑 `key + content-length-range + Content-Type + exp`（HMAC-SHA256），10 分钟有效；对象 key 由后端生成，客户端不能指定任意 key；`complete` 时服务端核对对象实际大小与声明一致；
- 下载：`GET` 签名 URL 绑 `key + exp`（5 分钟），CDN 用 URL 鉴权或回源校验，签名参数不影响边缘缓存键；
- 路径校验：服务端对 `path/name` 做规范化（拒绝 `..`、控制字符、绝对路径、空名；长度上限 255 字节/段），客户端同样校验本地落盘路径（`files/<provider_id>/<uuid>/` 下只允许单层文件名，杜绝目录穿越）；
- 配额与限流：按 `user_id` 限流（列表 10 rps、上传申请 2 rps、变更轮询 1 条并发），与现有登录接口共用中间件；
- 审计：`cloud_file_versions.device_id` 记录写入来源，便于多设备排障。

## 10. 客户端 crate 与代码落点

### 10.1 新增 `crates/markd-core-cloud`（无 egui 依赖）

```
crates/markd-core-cloud/
├── Cargo.toml            # 依赖：markd-core-net、markd-auth（token provider）、ureq、serde、serde_json、sha2、zstd、rusqlite、chrono、uuid；
│                         # 可选 feature "sftp" → russh-sftp / russh
└── src/
    ├── lib.rs            # pub use：CloudClient / CloudWorker / SyncEngine / Index / StorageProvider / model
    ├── model.rs          # CloudFileMeta, CloudChange, Rev, SyncState, ConflictPolicy, Quota, ProviderConfig
    ├── paths.rs          # ~/.markd/cloud 目录与文件名生成（含冲突副本命名）
    ├── index.rs          # SQLite（WAL）：cloud_files / pending_ops / transfers / kv（按 provider_id 区分）
    ├── providers.rs      # CloudProviders：providers.json 加载/保存（凭证本机加密）、当前云盘切换、管理
    ├── workspace.rs      # 用户云目录初始化/校验：<根>/Markd/users/<用户目录>/ 与 notes/、assets/、.markd/
    ├── provider/
    │   ├── mod.rs        # StorageProvider trait、Caps、RemoteStat/RemoteEntry、ProbeReport、一致性测试辅助
    │   ├── official.rs   # 官方云盘：后端 API + 预签名 + CDN（复用 client.rs）
    │   ├── s3.rs         # S3 兼容：SigV4（ListObjectsV2/GetObject/PutObject/CopyObject/DeleteObject）
    │   ├── webdav.rs     # WebDAV：PROPFIND/GET/PUT/MOVE/DELETE，Basic/Digest，ETag 条件请求
    │   ├── sftp.rs       # SFTP（feature "sftp"）：russh-sftp，offset 读
    │   └── local_dir.rs  # 本地挂载目录（SMB/NFS 挂载的 NAS、本机目录）：std::fs + 本地文件锁
    ├── client.rs         # 官方云盘全部 HTTP 端点；持有长驻 Agent（预热、keep-alive）、签名 URL 缓存
    ├── transfer.rs       # Range/offset 下载、续传、zstd 解码、流式 sha256、singleflight、预取队列、带宽自检
    ├── cache.rs          # 工作副本落盘/原子替换/LRU 淘汰/pin
    ├── sync.rs           # 同步引擎：保存钩子上传、变更流（官方）/定时比对（自定义）、manifest 合并、冲突、离线队列
    ├── manifest.rs       # 自定义云盘的 .markd/manifest.json 读写：CAS/租约、.bak 回滚、按 file_id 合并
    ├── worker.rs         # CloudWorker：控制线程 + 传输池 + 事件通道
    └── events.rs         # CloudRequest / CloudEvent
tests/
    ├── mock_cloud.rs     # 本地 TCP mock：模拟官方云盘列表/签名/上传/下载/Range/409/断线（参考 markd-core-remote/tests/ftp_mock.rs）
    ├── mock_providers.rs # 本地 mock：WebDAV / S3 / 本地目录；跑同一套「provider 一致性套件」与 2 设备并发（manifest CAS/租约）
    ├── open_latency.rs   # 性能验收：命中 < 20ms 逻辑耗时；冷开（注入 30ms RTT）到首帧 < 300ms；local_dir 首帧 < 80ms
    └── sync_matrix.rs    # 上传去抖、秒传、断点续传、冲突三策略、离线重放、用户云目录初始化与越界拒绝
```

对外接口原则（与 `markd-acp` 相同风格）：不带 UI 类型；阻塞调用只能在后台线程；所有状态变更通过事件回传。

```rust
pub struct CloudHandle { /* 发送 CloudRequest 的句柄 + 事件接收端 */ }

pub enum CloudRequest {
    Login { base_url: String, token: String, user_id: i64 },
    // 云盘提供方管理（自定义云盘）
    AddProvider { config: ProviderConfig, secret: String },   // 校验并写入 providers.json（凭证加密）
    TestProvider { config: ProviderConfig, secret: String },  // 连通/鉴权/读写删探针/能力探测 → ProviderProbe
    InitWorkspace { provider_id: String },                    // 连接后在根下创建用户云目录
    SetActiveProvider { provider_id: String },                // 切换当前云盘（本地缓存按 provider_id 隔离）
    RemoveProvider { provider_id: String },                   // 只删本机配置，不删除用户存储里的任何文件
    // 日常操作
    RefreshList { path: String },            // 拉目录（元数据）
    OpenFile { file_id: String },            // 秒开：命中即返回本地路径 + 后台校验
    DownloadFile { file_id: String, to: Option<PathBuf> },
    SyncNow,
    NotifyLocalSaved { path: PathBuf },      // 保存钩子
    Cancel { file_id: String },
}

pub enum CloudEvent {
    ListUpdated { path: String, entries: Vec<CloudFileMeta>, from_cache: bool },
    FileReady { file_id: String, local_path: PathBuf, cached: bool },   // 秒开结果
    OpenPlaceholder { file_id: String, meta: CloudFileMeta },            // 未缓存：先占位
    DownloadProgress { file_id: String, done: u64, total: u64 },
    SyncState { pending_uploads: usize, pending_downloads: usize, offline: bool },
    Conflict { file_id: String, copy_path: PathBuf, cloud_rev: i64 },
    QuotaUpdated { bytes_used: u64, quota_bytes: u64 },
    ProviderProbe { provider_id: String, report: ProbeReport },         // 测试连接结果（逐项）
    WorkspaceStatus { provider_id: String, state: WorkspaceState },      // 未初始化 / 就绪 / 目录被占用 / 损坏
    Failed { file_id: Option<String>, message: String },
}
```

### 10.2 新增 `crates/markd-ui-cloud`

- `page.rs`：首页「Markd 云盘」整页（复用 `home_ftp::ftp_button / status_banner / breadcrumb_link / form_field` 的视觉语言与尺寸规范）；顶部「当前云盘」下拉；
- `providers_ui.rs`：云盘提供方管理（列表、添加向导按类型切换表单：S3 兼容 / WebDAV / SFTP / 本地挂载目录、测试连接逐项结果、初始化用户目录、设为当前、删除配置）；
- `badge.rs`：云朵/同步徽标（`markd-ui-icons` 补 3 个 SVG：cloud、cloud-check、cloud-sync）；
- `settings.rs`：设置页「云盘」分组（含「云盘提供方」入口）；
- `menu.rs`：文件/文件树的云盘右键项。

权限边界（自定义云盘特有）：添加「本地挂载目录」类型时弹系统目录选择框（`rfd`）；添加 SFTP 私钥时只存路径引用或加密后内容（不复制私钥到工作区副本之外的位置）。

### 10.3 对现有代码的挂接点（最小改动清单）

| 位置 | 改动 |
| --- | --- |
| `markd-core/src/lib.rs` | 门面 `pub use markd_core_cloud as cloud;` |
| `markd-core-media/src/workspace.rs` `Config` | 新增 `cloud_*` 字段（同步开关、缓存上限、预取、流量策略、冲突策略、`cloud_active_provider`；`#[serde(default)]` 兼容旧配置；自定义云盘配置不放在 Config，单独在 `~/.markd/cloud/providers.json`） |
| `markd-ui/src/app/mod.rs` `MarkdApp` | 持 `CloudHandle` / `cloud_ui: CloudUiState`；首页「云文件」分组 `home_cloud_sub` 增 2 = Markd 云盘（更新图标/文案） |
| `markd-ui/src/app/tabs.rs::open_file` | 只在入口处加一个旁路判断：`if cloud::is_cloud_placeholder(path) ...`；正常本地路径流程零改动 |
| `markd-ui/src/app/document_loading.rs` | 复用 `install_loaded_document` 挂标签；新增「占位标签 → 正文就绪」的状态字段（`TabState::pending_cloud: Option<PendingCloud>`），首帧画骨架/提示条 |
| 保存路径（`files.rs` / `actions.rs` 保存命令） | 保存成功后调用 `cloud.notify_local_saved(path)`（若该路径属于云盘工作副本才入队） |
| `markd-ui/src/app/actions.rs` / `menu.rs` / `markd-platform` | 新增 3 个 `Command` 的完整链路 |
| `markd-ui-settings` | 新增「云盘」分组导航与面板 |
| `markd-auth` | 无需改接口；`CloudClient` 从 `AccountStore` 读 token，401 时调既有 refresh 并回写；自定义云盘模式不依赖登录态（仅功能开关用 `EntitlementStore`） |
| `markd-core-media/src/image_host.rs` | 复用其 OSS / TOS / COS 的 V4 签名实现思路给 `provider/s3.rs` 的 SigV4（不直接依赖 `image_host` 模块，抽公共签名函数或复制最小实现） |

### 10.4 与现有「云文件」（FTP / 光鸭）的关系

- 「云文件」分组变成三项：**Markd 云盘**（一等公民，支持同步/秒开；其内部可在官方云盘与自定义云盘之间切换）、云服务器（FTP）、光鸭云盘（浏览/上传，保持现状）；
- 不复用 FTP/光鸭的 `FtpWorker`/`GuangyaWorker` 代码路径，只复用 UI 组件函数；避免把「外部网盘浏览」与「云盘同步」耦在一起；
- 第一期不把光鸭/FTP 文件纳入同步引擎（它们没有 `file_id/rev/hash` 语义）；
- 自定义云盘与「云服务器（FTP）」「光鸭云盘」不是一回事：前两者是文件搬运/浏览，自定义云盘是**带用户云目录、清单与双向同步语义的完整云盘**。

## 11. 里程碑

| 阶段 | 内容 | 产出与验证 |
| --- | --- | --- |
| **M0 骨架**（3–4 天） | `markd-core-cloud` 目录、model/paths/index、mock 服务端、单测 | `cargo test -p markd-core-cloud` 全绿 |
| **M1 官方云盘上传下载**（1 周） | 后端 `cloud_*` 表与接口、对象存储、预签名；客户端列表/上传/下载/删除/配额；首页云盘页 | 能登录 → 上传 → 另一台设备看到 → 下载打开 |
| **M1.5 自定义云盘**（1 周） | `StorageProvider` 抽象 + `workspace.rs` 用户云目录初始化（`<根>/Markd/users/<目录>/`）+ `manifest.rs`（CAS/租约）；`local_dir` / `webdav` / `s3` 三个适配 + `mock_providers.rs` 一致性套件；设置页「云盘提供方」管理（添加/测试连接/初始化目录/设为当前/删除）；云盘页顶部「当前云盘」切换 | 用本机目录模拟 NAS、本地 mock WebDAV/S3 走通：添加云盘 → 自动生成用户云目录 → 只在该目录内上传/下载 → 第二台设备（同一目录配置）看到同一份文档；越界路径被拒 |
| **M2 秒开**（1 周） | 官方云盘：本地优先打开、首段优先 + 后台补全、连接预热、预取、singleflight、埋点；自定义云盘：按 `Caps` 降级（6.9）、局域网端点优先、带宽自检 | 第 6.8 / 6.9 节全部指标达标（`open_latency.rs` 自动化 + 手工弱网） |
| **M3 自动同步**（1 周） | 保存钩子去抖上传、官方云盘变更长轮询、自定义云盘定时比对 manifest、干净缓存后台刷新、离线队列、冲突副本、重命名/移动、回收站（官方云盘后端 / 自定义 `.markd/trash`） | `sync_matrix.rs` 覆盖：两端交替改（官方与自定义两种模式）、离线重放、断点续传、冲突三策略 |
| **M4 打磨**（3–5 天） | 设置页「云盘」全项、同步徽标与状态栏、设备列表、版本历史（列表+回滚；自定义云盘读 `.markd/versions/`）、大文档渐进加载（6.3.1，视时间取舍）、**SFTP 适配**（feature `sftp`，含私钥/密码认证与连接测试） | UI 回归测试（`markd-ui` 的 `app::tests` 套路）+ 手工走查 |
| **M5 验收**（2 天） | 性能复测、弱网/断网/切网演练、配额与限流、灰度开关（`cloud_sync` 权益）、真实 NAS（SMB 挂载 / WebDAV）与自有云服务器（SFTP/S3）实测 | 验收清单全过，可提交 |

## 12. 测试与验收

### 12.1 自动化

- **单元（`markd-core-cloud`）**：索引迁移与幂等 upsert；`hash` 流式与一次性一致；冲突副本命名（含非法字符清理）；缓存 LRU 不淘汰 dirty/pin/打开中；路径穿越拒绝；**用户云目录路径规范化与越界拒绝（`..`、绝对路径、符号链接、长名/控制字符）**；manifest 的 `.tmp → 校验 → 替换 + .bak` 回滚；冲突副本命名；
- **mock 集成（`tests/mock_cloud.rs`）**：列表 304、302 跳 CDN、Range 206 与续传、zstd 解码、上传 409 冲突、分片上传重传单片、长轮询超时与唤醒、断线重试退避（不 sleep，注入时钟）；
- **provider 一致性套件（`tests/mock_providers.rs`）**：同一组用例跑 `local_dir` / mock `webdav` / mock `s3`（及 feature 下的 `sftp`）：`test_connection` 探针（写/读/删后不留残留）、初始化用户云目录的幂等性、`notes/` 上传原子替换、manifest CAS 失败重试与合并、租约过期抢占、跨账号 workspace_id 不匹配拒绝、目录被删时进入「未初始化/损坏」而不自动覆盖；
- **性能（`tests/open_latency.rs`）**：mock 服务端注入 30 ms 延迟与 1 MB 文件，断言「首帧」事件耗时 < 300 ms；本地命中路径不发起任何 HTTP 请求（mock 端计数为 0）；`local_dir` 首帧 < 80 ms；
- **UI 回归（`markd-ui`）**：云盘页列表/空状态/离线态渲染一帧（参考 `app::tests`）；占位标签在 `FileReady` 后替换为正文；冲突提示条可关闭；设置页开关写回 `Config` 并持久化；「云盘提供方」表单按类型切换字段并显示测试连接逐项结果。

### 12.2 手工验收清单

1. 同一账号两台设备（官方云盘）：A 保存 → B 5 s 内出现；B 离线改 → 联网自动上传不丢版本；
2. 清空缓存后点开 1 MB 文档：体感「秒开」，无全屏加载弹窗，只有标签页内占位与底部细提示条；
3. 拔网线打开已缓存文档：正常打开、可编辑保存，状态栏显示离线与待同步数；
4. 两端同时改同一文件：不丢内容，生成冲突副本且提示条给出打开入口；
5. 重命名/移动云端文件/文件夹：另一设备跟随，不重新下载；
6. 删除：进回收站，本地工作副本进 trash，标签页提示但不强关；
7. 缓存超限：最久未打开的干净副本被淘汰，pin 的保留；
8. 上传过程中退出应用：重启后从 `pending_ops` 继续；
9. 弱网（延迟 200 ms、丢包 5%）：打开 1 MB 文档首屏 < 1 s，断点续传恢复；
10. **自定义云盘（NAS / 自有服务器）**：添加「本地挂载目录」/ WebDAV / S3（SFTP）任一云盘 → 测试连接五项全过 → 自动生成 `Markd/users/<用户目录名>/{notes,assets,.markd}` → 上传一份文档只落在该目录内、`notes/` 下能看到明文 `.md` → 另一台设备用同一云盘配置（同一用户目录）打开即秒开（已缓存）/首段优先（未缓存）→ 删除云盘配置只删本机配置，用户存储里的文件原封不动 → 在用户存储根下放一个与 `Markd/` 平级的文件，确认 Markd 从未读取或改动它；
11. **自定义云盘目录被占用**：把另一账号的 `workspace.json` 拷进当前用户云目录 → 客户端拒绝激活并给出明确提示，不覆盖任何文件；
12. **自定义云盘并发**：两台设备分别用同一云盘（WebDAV mock / S3 mock / 共享目录）同时改同一文档 → 必成一份主版本 + 一份冲突副本，`manifest.json` 始终可解析（校验失败自动从 `.bak` 恢复）。

## 13. 风险与待确认

### 13.1 风险与对策

| 风险 | 对策 |
| --- | --- |
| 首字延迟被后端或 CDN 拖慢（官方云盘） | 内容与 API 分离、直接 302 到 CDN、连接预热、预取兜底；埋点按段拆分定位瓶颈 |
| 自定义存储能力参差（WebDAV 实现差异大、无 Range、无 ETag、限并发） | 连接测试实测 `Caps` 并写入该云盘配置；按 6.9 自动降级（整文件读、跳过首段/预取变小、退化为租约）；一致性套件覆盖三种协议 |
| 自定义云盘无服务端、并发写入窗口（SFTP/部分 WebDAV 无条件写） | 提交前读 manifest 比对 `rev/hash` + 租约文件 + manifest 原子替换留 `.bak` + 合并重试；兜不住的产生冲突副本，绝不静默覆盖 |
| 自定义云盘凭证泄露 | 凭证加密存 `providers.json`（0600）、不写日志/崩溃报告、测试连接不显示凭证；引导用户用最小权限凭证（限定 prefix 的 AK、专用应用密码、专用 SFTP 账号） |
| 用户云目录被误删 / 被其他工具改动 | `workspace.json` 校验 workspace_id；目录缺失时进入「未初始化」而非自动覆盖；`notes/` 下用户手工改动会被 5 s 轻扫描识别为本地修改并按冲突流程处理；`.markd/` 缺失时提示重建而不是清空远端 |
| 直接暴露用户存储内容的隐私顾虑 | 自定义云盘数据只在用户自己的存储里，Markd 后端不接触；官方云盘与自定义云盘数据互不相通（4.8）；文档中写明「Markd 只读写 `Markd/users/<用户目录名>/` 这一个目录」 |
| 工作副本被编辑器原子写/外部工具改写导致与索引不一致 | 保存钩子 + 5 s 轻扫描 + 打开前比对三重检测；打开后后台校验 hash，不一致重下 |
| 冲突副本造成「文件变多」困惑 | 只有真正两端都改了才生成；hash 相同直接视为成功；提示条给出一键对比/清理入口 |
| 配额/用量统计漂移（官方云盘） | 上传 complete 原子累加、回收站过期清理时扣减；提供 `GET /usage` 与本地索引对账（只展示服务端值） |
| 对象存储多家兼容性差异（zstd 编码、预签名头） | 统一抽象 `ObjectStore` 适配层，第一期只实现一家（如火山 TOS，图床已对接），其余后续补 |
| HTTP/1.1 并发下载大文件慢 | ≤ 2 MB 单请求足够；大文件分块顺序 + 2 并发 Range；必要时再评估 `h2` |
| 现有 `open_file` 热路径被云盘分支拖慢 | 入口只做一次哈希表查表（`HashMap<PathBuf, CloudRef>`），不碰磁盘不碰锁；性能回归覆盖本地文档打开耗时 |
| 自定义云盘内容明文落盘（用户自己存储里 `notes/` 是明文） | 这是有意设计（用户能直接用别的工具访问自己的文档）；如需加密由用户在自己存储侧开启（S3 SSE / 磁盘加密），端到端加密列第二期评估 |

### 13.2 待确认（实施前）

1. **官方云盘配额与会员权益**：免费多少 GB、会员多少 GB、单文件上限（建议 50 MB）、回收站保留天数（建议 30 天）；
2. **自定义云盘的范围与优先级**：第一期支持哪几种（建议 S3 兼容 + WebDAV + 本地挂载目录，SFTP 放 M4）；是否所有用户都能用（或仅会员）；单个账号最多绑定几个云盘（建议 ≤ 3，同一时刻激活 1 个）；是否允许自定义用户目录名；
3. **官方云盘对象存储选型**：火山 TOS / 阿里 OSS / 腾讯 COS 哪一家，是否需要多区域 CDN 域名；
4. **是否允许「整目录同步」**：本地选一个文件夹与云端目录双向镜像（第一期建议只做「云盘页下载文件夹到本地」，不做本地目录自动镜像，降低复杂度）；
5. **自动同步默认开关**：登录即默认开启，还是首次进入云盘页时弹一次引导让用户确认；
6. **附件（`assets/`）是否随云盘同步**：文档引用的相对路径图片默认同步还是仅同步 `.md`（建议：`assets/` 可开关，默认开、单文件上限沿用全局）；
7. **版本历史**：第一期是否要露出（后端表已建，自定义云盘的 `.markd/versions/` 默认保留 10 版；客户端 UI 可放 P2）。

## 14. 参考（仓库内）

- `docs/ACP_PHASE1_CLIENT.md`：本仓库设计文档的结构与粒度；
- `crates/markd-auth`：`AccountClient` / `AccountStore` / `EntitlementStore`（token 刷新、会员权益缓存、本机加密凭证存储）；
- `crates/markd-core-net`：`dual_stack_agent`（IPv4/IPv6 双栈与短建连超时）；
- `crates/markd-core-remote/src/remote/{guangyapan,worker,client}.rs`：后台 Worker + 事件通道模式、外部存储协议客户端写法；
- `crates/markd-core-media/src/image_host.rs`：OSS / TOS / COS 的 V4 签名实现（可复用到 `provider/s3.rs`）；
- `crates/markd-core-backup/src/{index,diff}.rs`：SQLite 索引、zstd 与增量 diff 先例；
- `crates/markd-ui/src/app/document_loading.rs`：后台加载与「进度完成再挂标签页」的流程；
- `crates/markd-ui/src/app/{tabs.rs,home_guangyapan.rs,home_ftp.rs}`：`open_file` 链路与云文件页面组件。
