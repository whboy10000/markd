# Markd 云盘多服务器备份设计（单主多云）

> 状态：方案设计稿　范围：在现有「官方云盘 + 多个自定义云盘」基础上，支持同时激活多个云服务器参与备份
> 关联文档：`docs/CLOUD_SYNC.md`（第一期同步协议）、`docs/CLOUD_PROVIDERS.md`（自定义云盘接入）

## 1. 结论：难不难？

**难度中等（★★★☆☆），不需要推翻重写。**

现有代码已经完成了大部分底层准备：

- `ProviderConfig` 已经能保存多个云盘配置（`providers.json`），后台 `CloudWorker.engines` 本身就是
  `HashMap<provider_id, SyncEngine>`，可以同时注册多个云盘；
- 本地索引 SQLite 的 `files` 表主键是 `(provider_id, file_id)`，工作副本缓存目录也按
  `provider_id` 隔离，天然支持多个服务器存各自的 `file_id` / `rev` / `hash`；
- 后台 `auto_sync()` 已经会遍历全部已注册的 engine；
- `ProviderBackend` / `OfficialBackend` 已统一抽象，官方云盘和 SFTP / WebDAV / S3 / 本地目录
  对上层来说只是不同的 `provider_id`。

真正要改的是**上层的「单当前云盘」心智模型**：

1. 现在 `active` 同时承担「正在浏览哪个云盘」和「自动同步上传到哪个云盘」两件事，需要拆成
   **查看目标（view）** 与 **主云盘（primary）**；
2. `local_docs.json` 一篇本地文档只记一个 `provider_id / file_id / last_hash`，需要改成
   **一篇文档 × 多个目标云盘** 的映射；
3. 标签页小云、云盘页写操作只有单目标结果，需要改成 **主云盘成功 + 后台镜像到备份云盘**，
   并维护每个备份目标独立的成功/失败/重试状态；
4. 云盘页的写操作（上传 / 新建 / 重命名 / 移动 / 删除 / 保存云文档）需要一个可靠的
   **复制任务队列（outbox）** 来保证备份服务器离线后恢复能补传。

预计第一版完整落地约 **5～8 个开发日**，改动集中在
`markd-core-cloud`（复制模型 / 索引 / worker）与 `markd-ui-cloud`（状态模型 / 设置页 / 页面），
不需要改 `markd-backend` 的官方云盘接口，也不需要改 `StorageProvider` 协议。

---

## 2. 核心模型：单主多云，不做多主互相同步

采用 **「1 个主云盘 + N 个备份云盘」单向镜像**，而不是让多台服务器两两双向同步：

```text
                    ┌──────────────┐
本地文档 / 编辑保存 ──▶│   主云盘      │  可编辑、双向同步、云盘页默认操作对象
                    │ (primary)    │
                    └──────┬───────┘
                           │ 复制任务（单向镜像）
              ┌────────────┼────────────┐
              ▼            ▼            ▼
        ┌──────────┐ ┌──────────┐ ┌──────────┐
        │ 备份云盘 A │ │ 备份云盘 B │ │ 备份云盘 C │  只读镜像，可浏览/下载/打开副本
        │  (NAS)    │ │ (自建服务器)│ │ (对象存储) │
        └──────────┘ └──────────┘ └──────────┘
```

为什么不做多主互相同步：

- 三台服务器各自可能有离线修改，双向同步会迅速进入 N 路冲突，冲突副本数量和解释成本都不可控；
- 现有 `SyncEngine` 的双向同步语义、`file_id` 命名空间、冲突策略都是为「一端本地工作副本 ⇄ 一端云端」设计的，
  直接横向扩展成多主需要重写合并逻辑；
- 用户要的是「多服务器备份」，主云盘作为唯一可信来源、其他服务器保存镜像副本，已经满足容灾需求。

角色定义：

| 概念 | 数量 | 说明 |
| --- | --- | --- |
| 主云盘 `primary` | 恰好 1 个（默认 `official`） | 云盘页默认展示与操作对象；本地文档双向同步目标；上传/新建/重命名/删除都发生在这里 |
| 备份云盘 `backup` | 0～N 个 | 通过设置页「参与多服务器备份」开关激活；自动接收主云盘的文档与文件镜像 |
| 查看目标 `view` | 运行时 1 个 | 云盘页顶部下拉框切换，只影响「当前看到哪个服务器」，**不影响自动同步目标**；可临时切到备份云盘只读查看 |

> 关键调整：现在云盘页顶部切换提供方会调用 `set_active` 改写 `cloud_active_provider`，以后这个动作只改 `view`。
> 「设为主云盘」只在设置页/备份设置里显式操作。

---

## 3. 数据模型设计

### 3.1 `providers.json` 升级到 v2

保留 `active` 字段兼容旧版本读取，语义就是主云盘；新增备份开关与版本号：

```json
{
  "version": 2,
  "active": "prov-1",
  "official_backup": false,
  "providers": [
    {
      "config": { "id": "prov-1", "name": "我的云服务器", "kind": "sftp", "...": "..." },
      "secret": "…密文…",
      "backup": true
    },
    {
      "config": { "id": "prov-2", "name": "家里 NAS", "kind": "webdav", "...": "..." },
      "secret": "…密文…",
      "backup": true
    },
    {
      "config": { "id": "prov-3", "name": "备用对象存储", "kind": "s3", "...": "..." },
      "secret": "…密文…",
      "backup": false
    }
  ]
}
```

对应 Rust 结构：

```rust
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StoredProvider {
    pub config: ProviderConfig,
    #[serde(default)]
    pub secret: String,
    /// 是否作为备份云盘参与多服务器备份（旧文件缺省为 false，避免升级后突然向所有云盘上传）。
    #[serde(default)]
    pub backup: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProvidersFile {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub active: String,
    /// 官方云盘是否作为备份目标（官方只支持 Markdown）。
    #[serde(default)]
    pub official_backup: bool,
    #[serde(default)]
    pub providers: Vec<StoredProvider>,
}
```

兼容规则：

- 旧 `version` 缺省为 1：`active` 仍作主云盘，`providers[*].backup = false`、`official_backup = false`；
- 旧版 `Config.cloud_active_provider` 继续表示主云盘 id（空前缀归一为 `official`），不改名不迁移；
- 新增 `Config.cloud_view_provider`（可选、缺省等于主云盘 id）只记上次浏览的云盘。

### 3.2 本地文档映射 `local_docs.json` 升级

现在 `LocalDocEntry` 只有一组 `provider_id / cloud_parent / cloud_name / file_id / last_hash`。
改为每个目标独立一份状态：

```rust
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TargetDocState {
    pub provider_id: String,
    pub cloud_parent: String,
    pub cloud_name: String,
    pub file_id: Option<String>,
    pub last_hash: String,
    pub last_sync_ms: i64,
    pub last_attempt_ms: i64,
    pub last_error: Option<String>,
    pub ignored_disk_hash: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LocalDocEntry {
    /// 目标云盘 id → 该云盘的映射与同步状态。
    #[serde(default)]
    pub targets: BTreeMap<String, TargetDocState>,
    // 以下是 v1 旧字段，只用于反序列化迁移；保存时不再写或仅保留一份作为调试冗余。
    #[serde(default)]
    pub provider_id: String,
    #[serde(default)]
    pub cloud_parent: String,
    #[serde(default)]
    pub cloud_name: String,
    #[serde(default)]
    pub file_id: Option<String>,
    #[serde(default)]
    pub last_hash: String,
    // ...
}
```

加载迁移：若 `targets` 为空且旧 `provider_id` 非空，则把旧字段转成该 provider 的一个 `TargetDocState`。
保存时写 `targets`（可保留 `provider_id` 等旧字段供旧版本读取，但不再作为逻辑依据）。

同步周期 `collect_due` 不再只接收 `active_provider`，而是：

```rust
pub fn collect_due(
    &self,
    targets: &[String],          // 主云盘 + 所有 enabled 的备份云盘
    pending: &HashMap<(String, String, u64), PendingLocalUpload>, // (local_path, provider_id, tag)
) -> Vec<AutoUploadJob>;
```

规则：

- 本地文件内容哈希与某个目标的 `last_hash` 相同且无报错 → 该目标跳过；
- 某个目标缺失/哈希不同 → 为该目标生成一条 `AutoUploadJob`；
- 目标 `provider_id` 改变或新增目标 → 该目标从目标云盘根目录（或沿用主云盘映射的父目录）新建/更新；
- 每个目标独立失败重试，互不阻塞。

### 3.3 主云盘文件 → 备份云盘映射与复制任务队列

本地文档可以靠 `local_docs.json` 记录多目标状态；云盘里的文件和文件夹操作（上传、新建、编辑保存、
重命名、移动、删除）由主云盘的 `file_id` 发起，需要记录「主云盘文件对应备份云盘哪个文件」以及待重试任务：

```sql
-- 主云盘 file_id 与各备份云盘的镜像对应关系（放在 index.db）
CREATE TABLE IF NOT EXISTS mirror_map (
    primary_provider TEXT NOT NULL,
    primary_file_id  TEXT NOT NULL,
    target_provider  TEXT NOT NULL,
    target_file_id   TEXT,
    rel_path         TEXT NOT NULL,
    hash             TEXT NOT NULL DEFAULT '',
    rev              INTEGER NOT NULL DEFAULT 0,
    updated_at_ms    INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (primary_provider, primary_file_id, target_provider)
);

-- 复制任务 outbox：主云盘写成功后按启用的备份目标逐条入队
CREATE TABLE IF NOT EXISTS replication_jobs (
    job_id           TEXT PRIMARY KEY,
    primary_provider TEXT NOT NULL,
    primary_file_id  TEXT NOT NULL,
    target_provider  TEXT NOT NULL,
    op               TEXT NOT NULL, -- upsert / mkdir / rename / delete
    rel_path         TEXT NOT NULL DEFAULT '',
    name             TEXT NOT NULL DEFAULT '',
    payload_hash     TEXT NOT NULL DEFAULT '',
    state            TEXT NOT NULL DEFAULT 'pending', -- pending / running / done / failed / skipped
    attempts         INTEGER NOT NULL DEFAULT 0,
    next_retry_ms    INTEGER NOT NULL DEFAULT 0,
    last_error       TEXT NOT NULL DEFAULT '',
    created_at_ms    INTEGER NOT NULL DEFAULT 0,
    updated_at_ms    INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_rep_jobs_pending
    ON replication_jobs(state, next_retry_ms);
```

设计要点：

- **同一文件同一目标只保留最新待执行任务**：新保存入队时取消/替换该 `(primary_file_id, target_provider)` 的旧 `pending`，避免积压；
- 任务内容以「主云盘当前文件内容 + 哈希」为准，不从备份端反读；内容可复用主云盘工作副本缓存
  （`~/.markd/cloud/files/<primary>/<file_id>/`）或本次上传的内存数据；
- 备份云盘 `target_file_id` 是目标服务器自己的 file_id，第一次备份成功后写入 `mirror_map`，之后更新/重命名/删除都按它操作；
- 备份端只做幂等 upsert：目标已存在且哈希相同直接标记成功；不存在同名文件时创建；存在同名但哈希不同且不是已知映射时**不盲目覆盖**，标记错误等待用户处理。

---

## 4. 运行时架构与流程

### 4.1 模块分层

```text
markd-ui-cloud
  state.rs          primary_id / view_id / 每目标同步状态 / 备份概览
  settings_panel   主云盘选择、各提供方「参与备份」开关、备份状态
  page.rs          查看目标切换（view），备份只读提示
  local_sync.rs    local_docs 多目标映射、多目标待上传队列
        │ CloudRequest / CloudEvent（已经带 provider_id）
        ▼
markd-core-cloud
  worker.rs        engines: HashMap<provider_id, SyncEngine>（已有）
  replication.rs   ★ 新增：ReplicationCoordinator / 复制队列调度 / 重试
  index.rs         ★ 新增 mirror_map、replication_jobs 表与读写方法
  sync.rs          保持现有单后端双向同步语义不变
```

`markd-core-cloud` 不依赖 UI。复制调度的触发方式可以有两种，推荐先用第一种：

1. **Worker 内调度**：主云盘写入类请求（`UploadDoc` / `SaveNew` / `Mkdir` / `Rename` / `Delete` /
   云文档保存后的 `push_and_report`）成功事件里带上 `file_id / rel / hash`，worker 在 `handle()`
   内把任务写入 `replication_jobs`，随后在同一个后台线程或一个小的复制工作线程里顺序/限并发执行。
2. UI 状态机 fan-out：实现更直观，但应用退出后任务丢失、重试逻辑分散在界面层，不推荐作为最终形态。

复制并发控制：每个备份目标同时最多 1 个上传任务，全局最多 2～3 个并发；慢速/离线目标不阻塞
主云盘操作和其他备份。

### 4.2 本地文档自动同步 / 标签页小云上传

```text
本地文档内容变化
      │
      ▼
collect_due(targets = 主云盘 + 启用备份)
      │
      ├─ 主云盘 UploadDoc ──▶ 成功：更新主目标映射 + 云朵主状态
      │                        失败：提示错误，本轮不向备份上传（主云盘为准）
      │
      └─ 主云盘成功后，对每个启用备份目标：
             enqueue replication job（upsert，来源哈希 = 本次哈希）
                 │
                 ├─ 成功：更新该目标映射 last_hash / last_sync_ms
                 └─ 失败：记录 last_error / next_retry，下轮自动重试，不影响主云盘
```

标签页云朵状态从「单一 `TabUploadState`」改为**聚合状态**：

```rust
pub enum TabBackupState {
    NotTracked,                                  // 无云盘映射
    Uploading { done: usize, total: usize },     // 主云盘或任一目标上传中
    Aligned,                                      // 主云盘 + 所有启用备份都 last_hash == 当前文档
    Partial { failed: Vec<(String, String)> },   // 主云盘成功，部分备份失败（待重试）
    Failed { message: String },                  // 主云盘失败
}
```

颜色语义（延续上一轮「云朵颜色机制」）：

| 状态 | 图标表现 | 悬停提示 |
| --- | --- | --- |
| `NotTracked` / 本地已改未上传 | 默认灰色云朵 | 未上传到云端 |
| `Uploading` | 主题色呼吸 | 正在上传到主云盘 / 正在备份到「家里 NAS」… |
| `Aligned` | 绿色常亮 + 对勾（无动画直接静态绿） | 主云盘与 2 台备份服务器均已对齐 |
| `Partial` | 琥珀色云朵（不显示全绿） | 主云盘已同步；备份「家里 NAS」失败，将自动重试：… |
| `Failed` | 红色/失败态 | 主云盘上传失败：… |

文档内容被编辑后（`doc_rev` 变化），聚合状态回到未对齐灰色，直到所有目标重新同步。

### 4.3 云盘页写操作（主云盘视图）

只有查看主云盘时才允许写操作；查看备份云盘时工具栏「上传文件 / 上传文件夹 / 新建文件夹 /
新建文件 / 重命名 / 移动 / 删除」禁用，保留「刷新 / 下载 / 打开（只读提示）/ 测试」。

| 主云盘操作 | 主云盘成功后入队的备份任务 |
| --- | --- |
| 上传文件 / 上传文件夹 / 上传文档 / 新建文件 | `upsert` 每个文件 |
| 新建文件夹 | `mkdir` |
| 重命名 / 移动 | `rename`（同步更新 `mirror_map.rel_path`） |
| 删除 | `delete`（目标删除进目标云盘回收站/历史版本，保留可恢复；可配置为不删除仅保留） |
| 编辑已打开的云文档并保存 | 主云盘 `NotifySaved` 推送成功后 `upsert` 最新内容 |

对官方云盘作为备份目标的特殊规则：

- 官方云盘只接受 Markdown（`.md` / `.markdown`），自定义云盘可存任意格式（兼容数据备份）；
- 上传到自定义主云盘的非 Markdown 文件：官方备份目标自动 `skipped`，提示「官方云盘不支持该格式，已跳过」，
  其他自定义备份照常执行；
- 新建/重命名成非 `.md` 名称时同理跳过官方备份目标。

### 4.4 备份云盘权限与打开

- 备份云盘是单向镜像：在云盘页把查看目标切到备份云盘后，只读浏览、下载、复制链接；
- 点击打开备份云盘里的 Markdown：可以作为本地缓存打开，但标签页标记为「来自备份云盘（只读副本）」，
  修改不会回写主云盘/备份云盘，避免把某台备份服务器的修改反向污染主云盘；
- 若用户确实要把某台备份服务器升为主云盘：在设置页点「设为主云盘」，走确认弹窗，
  切换后原主云盘改为备份目标（若仍启用），新的主云盘承担之后的编辑同步。

---

## 5. 界面设计

### 5.1 设置页「云盘 / 云盘提供方」

```text
┌─ 云盘与多服务器备份 ───────────────────────────────────────────┐
│ 主云盘： [ Markd 官方云盘 ▾ ]    （云盘页默认操作对象）          │
│                                                                 │
│ 参与多服务器备份（主云盘会单向镜像到以下已启用服务器）           │
│ ☑ 官方云盘作为备份（仅 Markdown）                               │
│ ☑ 我的云服务器 · SFTP        [已同步] [测试] [编辑] [删除]      │
│ ☑ 家里 NAS · WebDAV          [2 个待重试] [测试] [编辑] [删除]  │
│ ☐ 备用对象存储 · S3          [未启用] [测试] [编辑] [删除]      │
│                                                                 │
│ 主云盘不再列入备份目标；同一配置不能同时是主云盘和备份云盘。      │
└─────────────────────────────────────────────────────────────────┘
```

- 每行提供方左侧新增「参与备份」自绘开关（复用现有设置页开关风格）；
- 主云盘那一行显示「主云盘」徽标，不显示备份开关；把它取消主云盘前必须先在顶部选择另一个主云盘；
- 每行显示该目标最近一次备份状态：已对齐 / 待上传 N / 失败原因，可点开查看；
- 删除仍被启用为备份的提供方时二次确认，提示会停止该服务器的备份并清理其映射；
- 现有「测试连接 / 初始化用户目录 / 设为当前」按钮保留，「设为当前」文案改为「设为主云盘」。

### 5.2 云盘页顶部提供方切换

- 下拉列表每项带角色徽标：`主` / `备份` / `未启用`；显示名称不变；
- 切换只改变 `view`，不改主云盘，不改自动同步目标；
- 当前查看备份时，页面顶部出现一条紧凑提示条：
  `正在查看备份「家里 NAS」· 只读 · 数据来自主云盘「我的云服务器」的镜像 [切回主云盘]`
- 顶部操作区「上传文件 / 上传文件夹 / 新建文件夹 / 云功能设置」在备份视图中灰置，悬停说明原因。

### 5.3 云功能设置弹窗

在现有「文档云同步 / 同步文件夹」基础上加一行只读概览：

```text
多服务器备份：主云盘「我的云服务器」 → 备份 2 台（家里 NAS、备用对象存储）
[管理备份服务器]   ← 点击打开设置页云盘分组
```

若存在失败备份，显示 `1 台备份待重试（家里 NAS）` 并可点「立即重试」发送 `RetryReplication`。

### 5.4 提示与反馈

- 手动上传成功：主云盘完成后 toast `已上传到主云盘，正在备份到 2 台服务器…`；
  全部备份成功后 toast `已上传并备份到 3 台服务器`；
- 主云盘成功、备份失败：toast `已上传到主云盘；备份「家里 NAS」失败，将自动重试`（不阻塞）；
- 主云盘失败：现有失败 toast，且不产生备份任务；
- 所有操作仍沿用现有轻弹窗 toast，不在页面下方塞文字。

---

## 6. 失败重试与一致性

### 6.1 重试策略

- 复制任务失败后：`attempts += 1`，指数退避 `30s → 2m → 10m → 30m`，最长每 30 分钟重试一次；
- 触发点：应用定时 tick（复用 worker 500ms 循环里的时间判断）、用户点「立即重试」、切回该备份视图、设置页点「测试连接」成功；
- 网络恢复/应用重启后从 `replication_jobs` 的 `pending/failed` 中恢复，不重复创建已存在映射；
- 备份目标离线不影响主云盘上传、不阻塞 UI 线程；总待重试数量在云功能设置与备份行可见。

### 6.2 幂等与安全

- 每个目标的上传前检查目标哈希：相同直接 done；不同则更新（已确认是镜像文件）或报错（未知同名文件不覆盖）；
- 重命名/移动幂等：若目标已在新路径则直接成功；删除幂等：目标不存在也视为成功；
- 主云盘删除同步到备份时进入目标端 `.markd/trash/` 或历史版本（若提供方支持），默认保留 30 天，
  避免误删在所有服务器同时不可恢复；设置项「主云盘删除时同步删除备份」可关闭（关闭后备份保留文件）；
- 冲突副本只发生在主云盘双向同步这一层（现有逻辑不变），备份端从不生成冲突副本。

### 6.3 性能与限流

- 多目标文件上传在后台执行，一次只在 UI 上传/标签页上传时把内容送入 worker；备份任务可直接读主云盘工作副本，避免大文件在 UI 线程重复读取；
- 全局并发最多 2～3 个上传，每个目标 1 个；文件较小（Markdown）可直接 `upload_doc`，大文件按目标限速；
- 已对齐文件通过 `hash` 比对跳过，不重复上传；一次批量保存/上传多个文件时合并到同一次调度 tick。

---

## 7. 需要改动的代码位置清单

| 文件 | 改动 |
| --- | --- |
| `crates/markd-core-cloud/src/model.rs` | `ProviderConfig` 角色/备份开关不放入配置本体（放 `store` 的 `StoredProvider`）；新增复制任务模型 `ReplicationJob`、`MirrorEntry` |
| `crates/markd-ui-cloud/src/store.rs` | `ProvidersFile` v2、`StoredProvider.backup`、`official_backup`、兼容迁移 |
| `crates/markd-ui-cloud/src/local_sync.rs` | `LocalDocEntry.targets: BTreeMap<_, TargetDocState>`、多目标 `collect_due`、迁移旧 JSON、每目标 `record_success/failure` |
| `crates/markd-ui-cloud/src/state.rs` | `active` 拆为 `primary_id()` / `view_id()`；注册所有备份提供方；`pending_local_uploads` key 加 `provider_id`；聚合云朵状态；`DocUploaded` 按 `(path, provider_id, tag)` 回填；备份状态存储；`set_primary` 与 `set_view` 分离 |
| `crates/markd-ui-cloud/src/settings_panel.rs` | 主云盘选择、参与备份开关、备份状态/重试、设为主云盘确认 |
| `crates/markd-ui-cloud/src/page.rs` | 切换只改 `view`；主/备份徽标；备份只读提示与写操作禁用；操作队列状态展示 |
| `crates/markd-ui/src/app/cloud.rs` | `set_active` 调用点改为 `set_view`；设置页回调 `set_primary`；备份目标配置同步；标签页上传错误/成功聚合提示 |
| `crates/markd-ui/src/app/tabs.rs` | 云朵聚合状态与 `TabBackupState` 计算、自动同步/上传后的多目标对齐标记 |
| `crates/markd-core-cloud/src/index.rs` | 新表 `mirror_map` / `replication_jobs` 与 CRUD、查询待执行任务 |
| `crates/markd-core-cloud/src/worker.rs` | 写入成功后 enqueue 复制任务；调度复制任务；新增 `RetryReplication`、`ReplicationStatus` 请求/事件；`UploadDoc` 结果带 file_id/rel/hash |
| `crates/markd-core-cloud/src/replication.rs`（新增） | 复制编排：按启用目标生成任务、并发限流、退避重试、幂等执行、事件回传 |
| 测试 | 新增 `cloud_multi_server.rs` 等集成测试 + 迁移测试 |

不需要改：`provider/` 各协议实现、`OfficialBackend` 接口、`markd-backend`、`SyncEngine` 主同步逻辑、
文件夹同步 `folder_sync.rs`（同步文件夹第一期仍绑定单个提供方，不参与多服务器复制；若后续需要可复用复制队列）。

---

## 8. 分阶段落地建议

### Phase 1：数据模型与设置页（约 1～2 天）

- `providers.json` v2、`local_docs.json` 多目标迁移；
- `primary` / `view` 拆分，云盘页切换只改 view；
- 设置页「参与多服务器备份」开关、主/备份徽标、备份只读视图；
- 验收：老用户升级后配置与映射不丢，切换查看不影响当前主云盘，备份视图写操作禁用。

### Phase 2：本地文档多目标上传（约 2 天）

- `collect_due` 按「主云盘 + 启用备份」生成任务；
- 标签页小云与自动同步多目标 fan-out、逐目标映射与失败重试；
- 云朵聚合状态（全绿 / 部分失败琥珀 / 上传中呼吸 / 失败）；
- 验收：本地改一篇文档，主云盘和 2 台备份都上传；断掉其中一台备份，主云盘仍成功且云朵变琥珀；
  恢复后自动补传并回绿。

### Phase 3：云盘页文件操作镜像与 outbox（约 2～3 天）

- `mirror_map` / `replication_jobs` 表与 worker 复制调度；
- 上传 / 新建 / 重命名 / 移动 / 删除 / 编辑保存云文档的镜像；
- 官方云盘 Markdown 限制的跳过规则、目标同名未知文件不覆盖保护；
- 验收：多进程/重启后待复制任务不丢；离线备份恢复后补齐；重命名/删除在备份端正确同步；
  上传任意格式到自定义主云盘时官方备份跳过并提示、其他自定义备份成功。

### Phase 4：体验打磨（约 1 天）

- 云功能设置里的多服务器备份概览、待重试数量与手动重试；
- 上传 toast 多目标进度/结果、备份行状态与错误详情；
- 性能：并发限制、哈希跳过、批量合并上传；
- 回归测试与文档更新（`docs/CLOUD_PROVIDERS.md` 增加多服务器备份说明）。

---

## 9. 测试矩阵

| 场景 | 预期 |
| --- | --- |
| v1 `providers.json` / `local_docs.json` 读取 | 迁移成功，不丢原有映射，所有旧配置默认不参与备份 |
| 两个自定义云盘（tempdir LocalDir）作为主 + 备份，上传 Markdown | 两边都出现文件，映射分别记录各自 file_id/hash |
| 主云盘成功、备份目录不可写/不存在 | 主目标成功；备份目标 `failed` 并进入重试；云朵 `Partial` |
| 备份恢复后重试 | 同一映射补传成功，无重复文件，云朵回 `Aligned` |
| 备份开关关闭 | 不再向该目标上传，状态不计入云朵聚合 |
| 官方云盘作备份 + 非 md 文件 | 官方目标 `skipped`，自定义备份成功，UI 有跳过提示 |
| 主云盘重命名 / 移动 / 删除 | 备份目标对应文件同步变化；删除进备份端回收站/保留 |
| 切换查看备份云盘 | 只读；写按钮禁用；不会改变主云盘和自动同步目标 |
| 备份云盘切为主云盘 | 确认后主/备角色互换，后续按新主云盘同步 |
| 编辑云端打开的文档并保存 | 主云盘推送成功后备份任务入队并执行；失败可重试 |
| 重启应用 / 复制任务未完成 | 从 `replication_jobs` 恢复，不丢失、不重复创建 |

---

## 10. 风险与边界

1. **备份端空间/配额**：多台服务器各自空间独立，设置页需要显示各目标最近状态/错误；不做自动清理备份版本，保留由目标端历史策略决定。
2. **官方云盘接口限制**：官方备份目标只接受 Markdown；其他格式自动跳过，不能因为备份失败把主上传判失败。
3. **重名文件保护**：备份端出现未知同名文件时宁可不覆盖并报错，也不静默覆盖用户的其他数据。
4. **多设备场景**：两台设备各自以同一主云盘为准；备份镜像由每台设备各自向备份服务器推送，备份端如开启同一 workspace 需靠现有条件写/租约；建议备份服务器不直接被其他设备当作主云盘同时写。
5. **不做 N 路双向合并**：任何「在备份云盘上直接编辑并双向同步」的诉求都不在第一版范围，界面明确提示只读副本，避免歧义。
