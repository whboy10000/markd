# Markd 云盘第一轮与第二轮优化设计文档

> 状态：设计稿（待评审 / 待排期）
> 范围：第一轮（数据可靠性与传输基础）＋第二轮（查找、整理与预览效率）
> 关联文档：`docs/CLOUD_PROVIDERS.md`、`docs/CLOUD_FOLDERS.md`、`docs/CLOUD_MULTI_SERVER.md`、`docs/CLOUD_SYNC.md`

---

## 1. 背景与目标

### 1.1 现有能力

Markd 云盘目前已经具备：

- 官方云盘、自定义云盘（SFTP / WebDAV / S3 / 本地目录等）多类型接入；
- 主云盘与多台备份服务器的只读镜像备份；
- 文件夹创建、面包屑导航、指定目录上传、本地文档自动同步；
- 云盘列表 / 网格视图、当前目录搜索、排序、刷新动画；
- 历史版本、版本读取、云端缓存与本地工作副本；
- 基于 `~/.markd/cloud/index.db`（SQLite）的本地云端 / 工作副本状态索引；
- 上传、下载、同步事件驱动的 `CloudEvent` / `CloudUiState` 架构；
- 同步目录、同步文件夹与本地文档同步的基础框架。

### 1.2 当前主要缺口

与坚果云、OneDrive、Google Drive、阿里云盘等成熟产品相比，当前主要还缺：

1. **误删恢复能力不足**：删除后直接消失，缺少统一回收站与恢复链路；
2. **传输体验不可控**：缺少可持久化的上传 / 下载队列，大文件断点续传、暂停、取消、失败重试和整体进度不足；
3. **冲突处理不够直观**：已有冲突策略，但缺少冲突结果清单与手动解决入口；
4. **空间信息不完整**：只有文件大小统计，缺少容量配额、占用明细和上传前容量检查；
5. **搜索只覆盖当前目录**：缺少全盘搜索、类型 / 时间 / 大小筛选、最近访问与收藏；
6. **整理效率有限**：缺少多选、批量移动 / 复制 / 删除、拖拽到文件夹；
7. **预览与版本能力偏弱**：历史版本只能逐个查看，缺少 Markdown / 图片 / PDF 预览和版本差异对比；
8. **大目录与状态保持不足**：一次渲染全量行，缺少虚拟滚动、分页能力、视图状态记忆和完整键盘操作。

### 1.3 本轮目标

**第一轮：先把“数据安全 + 传输可靠”做扎实。**

- 回收站：删除 → 保留期 → 恢复 / 彻底删除；
- 传输中心：上传 / 下载任务队列，支持进度、暂停、取消、重试、断点续传；
- 同步冲突中心：把冲突变成明确可见、可操作的状态；
- 配额与空间统计：上传前检查、按目录统计、空间不足提示。

**第二轮：把“找得到、整理快、看得清”做顺。**

- 全盘搜索与筛选、最近访问、收藏；
- 多选与批量操作、拖拽移动；
- 文件预览与历史版本对比；
- 大目录虚拟滚动、状态记忆、键盘操作与缓存清理。

### 1.4 非目标（本轮不做）

- 多人实时协同编辑；
- 公开分享链接与权限体系（建议放到第三轮）；
- 完整桌面端文件系统虚拟挂载；
- 团队空间权限模型；
- 与具体云厂商账号体系打通的 OAuth 深度集成；
- 完整在线 Office 编辑器。

---

## 2. 总体架构设计

### 2.1 分层

沿用现有分层，不新增平行体系：

```text
┌──────────────────────────────────────────────────────────────┐
│ markd-ui-cloud                                                │
│  页面 page.rs / 设置 settings_panel.rs / 状态 state.rs        │
│  新增：回收站视图、传输中心浮层、冲突中心、搜索页、批量栏、     │
│        预览抽屉、版本对比视图、命令 / 快捷键分发             │
├──────────────────────────────────────────────────────────────┤
│ markd-core-cloud                                              │
│  transfer（传输队列） / trash（回收站） / sync（冲突）        │
│  quota / search（索引） / batch / preview（差异计算）        │
│  现有：worker / folder_sync / manifest / workspace / cache    │
├──────────────────────────────────────────────────────────────┤
│ CloudBackend（统一后端能力接口）                              │
│  OfficialBackend / Sftp / WebDav / S3 / LocalDir              │
│  新增能力：软删除、恢复、配额、搜索、批量操作、分片上传       │
├──────────────────────────────────────────────────────────────┤
│ 本地持久化                                                    │
│  ~/.markd/cloud/index.db（SQLite）                            │
│  文件工作副本 + 缓存 + 临时分片 + 回收站本地索引              │
└──────────────────────────────────────────────────────────────┘
```

### 2.2 关键原则

1. **所有删除先进入回收站**：云盘列表的“删除”改为软删除，备份云盘仍然只读不执行删除；
2. **所有长任务都有任务 ID**：上传 / 下载 / 移动 / 复制 / 批量删除 / 恢复都产生可追踪任务；
3. **能力可降级**：不是所有自定义云盘都支持原生回收站、配额、分片上传；通过能力声明决定 UI 展现，不支持的用兼容实现或明确提示；
4. **本地 SQLite 是索引与队列的唯一事实源**：重启后能恢复队列、恢复未完成传输、重建搜索索引；
5. **云端仍是内容事实源**：本地索引只做加速和临时记录，最终以云端元数据 `rev / hash / parent / name` 校验为准；
6. **备份云盘只读镜像**：主云盘回收站、恢复、批量整理都只在主云盘执行；备份云盘由同步线程追随主云盘最终状态。

### 2.3 主要数据流

```text
用户操作
  │
  ├─ 删除 ──► UI 确认 ──► TransferQueue 创建 DeleteTask ──► 后端软删
  │                                                          │
  │                                                          ├─ index.db: deleted=1, trash 记录
  │                                                          └─ 备份镜像任务：从主云盘删除 / 移入回收站
  │
  ├─ 上传 ──► 选择文件 / 目标目录 ──► TransferTask
  │                                      ├─ 测速 / 算哈希
  │                                      ├─ 秒传预检（支持时）
  │                                      ├─ 分片上传 / 流式上传
  │                                      └─ 校验 hash → 更新 index.db
  │
  ├─ 恢复 ──► TrashAction(Restore) ──► 校验父目录 ──► 后端恢复 / 移动
  │                                      └─ 同步线程重新镜像到备份盘
  │
  └─ 同步冲突 ──► ConflictRecord ──► 冲突中心弹窗 ──► 保留本地 / 保留云端 / 生成副本
```

---

## 3. 数据模型与本地存储

### 3.1 `index.db` 迁移策略

- 使用现有 `meta` 表中的 `schema_version` 做版本迁移；每次启动事务内顺序执行，失败回滚。
- 迁移前先把 `index.db` 复制为 `index.db.bak.<version>`（最多保留最近 2 份）。
- 现有 `files` 索引表增加兼容字段或通过新表关联，避免破坏已有同步逻辑。

### 3.2 回收站数据表

```sql
CREATE TABLE cloud_trash (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    provider_id     TEXT NOT NULL,
    file_id         TEXT NOT NULL,
    parent          TEXT NOT NULL DEFAULT '',
    name            TEXT NOT NULL,
    kind            TEXT NOT NULL,           -- file / dir
    size            INTEGER NOT NULL DEFAULT 0,
    hash            TEXT NOT NULL DEFAULT '',
    rev             INTEGER NOT NULL DEFAULT 0,
    deleted_at_ms   INTEGER NOT NULL,
    expires_at_ms   INTEGER NOT NULL,
    storage_path    TEXT NOT NULL DEFAULT '', -- 自定义云盘的兼容回收路径（可空）
    restored_at_ms  INTEGER,
    purged_at_ms    INTEGER,
    UNIQUE(provider_id, file_id)
);

CREATE INDEX idx_trash_provider_expires
    ON cloud_trash(provider_id, expires_at_ms);
```

说明：

- `storage_path` 用于没有原生回收站的云盘：统一放入用户云目录下 `.markd/trash/<file_id>/`；
- 官方云盘可以使用服务端软删除字段（`deleted_at`），本地表仍保留一份索引以支持离线展示和快速恢复；
- 目录删除时在回收站记录一个目录条目，子项的 `parent` 链仍保留，恢复时按原路径还原整个目录树。

### 3.3 传输任务表

```sql
CREATE TABLE cloud_transfer_tasks (
    id              TEXT PRIMARY KEY,             -- uuid
    provider_id     TEXT NOT NULL,
    kind            TEXT NOT NULL,                -- upload / download / move / copy / delete / restore
    state           TEXT NOT NULL,                -- queued / running / paused / retrying / done / failed / canceled
    src             TEXT NOT NULL DEFAULT '',     -- 本地路径 / 云端 file_id
    dst             TEXT NOT NULL DEFAULT '',     -- 云端 parent / 本地目录
    file_name       TEXT NOT NULL DEFAULT '',
    bytes_total     INTEGER NOT NULL DEFAULT 0,
    bytes_done      INTEGER NOT NULL DEFAULT 0,
    hash            TEXT NOT NULL DEFAULT '',
    upload_id       TEXT NOT NULL DEFAULT '',     -- 分片上传会话
    chunk_size      INTEGER NOT NULL DEFAULT 0,
    retry_count     INTEGER NOT NULL DEFAULT 0,
    last_error      TEXT NOT NULL DEFAULT '',
    speed_bps       REAL NOT NULL DEFAULT 0,
    created_at_ms   INTEGER NOT NULL,
    updated_at_ms   INTEGER NOT NULL,
    priority        INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_transfer_state
    ON cloud_transfer_tasks(state, priority DESC, created_at_ms);
```

### 3.4 同步冲突表

```sql
CREATE TABLE cloud_conflicts (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    provider_id      TEXT NOT NULL,
    file_id          TEXT NOT NULL,
    rel_path         TEXT NOT NULL,
    base_hash        TEXT NOT NULL DEFAULT '',
    local_hash       TEXT NOT NULL DEFAULT '',
    cloud_hash       TEXT NOT NULL DEFAULT '',
    local_rev        INTEGER NOT NULL DEFAULT 0,
    cloud_rev        INTEGER NOT NULL DEFAULT 0,
    detected_at_ms   INTEGER NOT NULL,
    resolved_at_ms   INTEGER,
    resolution       TEXT NOT NULL DEFAULT '',   -- local / cloud / copy
    backup_copy_path TEXT NOT NULL DEFAULT ''
);

CREATE INDEX idx_conflict_open
    ON cloud_conflicts(provider_id, resolved_at_ms);
```

### 3.5 搜索索引与偏好

```sql
-- SQLite FTS5（若编译环境不支持则回退到普通 LIKE 查询）
CREATE VIRTUAL TABLE cloud_search_fts USING fts5(
    provider_id UNINDEXED,
    file_id UNINDEXED,
    name,
    rel_path,
    tokenize = 'trigram'
);

CREATE TABLE cloud_search_meta (
    provider_id TEXT NOT NULL,
    file_id     TEXT NOT NULL,
    parent      TEXT NOT NULL DEFAULT '',
    name        TEXT NOT NULL,
    rel_path    TEXT NOT NULL,
    kind        TEXT NOT NULL,
    size        INTEGER NOT NULL DEFAULT 0,
    hash        TEXT NOT NULL DEFAULT '',
    updated_at_ms INTEGER NOT NULL DEFAULT 0,
    favorite    INTEGER NOT NULL DEFAULT 0,
    last_opened_at_ms INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (provider_id, file_id)
);

CREATE TABLE cloud_ui_state (
    provider_id TEXT NOT NULL,
    key         TEXT NOT NULL,
    value       TEXT NOT NULL,
    PRIMARY KEY (provider_id, key)
);
```

### 3.6 UI 状态新增字段（`CloudUiState`）

建议在现有 `CloudUiState` 上按页面职责拆分，避免继续膨胀：

- `CloudTrashState`：回收站条目、加载状态、保留期、待确认恢复 / 彻底删除；
- `CloudTransferUiState`：队列快照、弹层开关、筛选（进行中 / 失败 / 已完成）、单任务操作；
- `CloudConflictUiState`：未解决冲突列表、当前冲突详情、用户选择；
- `CloudQuotaState`：已用 / 总量 / 各目录占用 / 未知状态；
- `CloudSearchState`：查询词、筛选条件、结果游标、最近访问、收藏切换；
- `CloudSelectionState`：当前多选集合、锚点、拖拽状态；
- `CloudPreviewState`：预览文件、版本对比选项、diff 行高亮；
- `CloudListViewState`：排序、滚动位置、每云盘记忆、每目录记忆（限制最多 N 条避免无限增长）。

---

## 4. 第一轮设计：数据可靠性与传输基础

### 4.1 回收站

#### 4.1.1 用户体验

入口：

- 云盘主页顶部工具栏或更多菜单增加「回收站」入口；
- 左侧导航或云盘卡片头提供入口图标，带数量角标（仅主云盘显示）；
- 删除文件 / 文件夹后 toast 提示：`已移入回收站，30 天内可恢复`，并带「撤销」和「查看回收站」快捷按钮。

回收站界面：

```text
┌───────────────────────────────────────────────────────────────┐
│ 回收站                                     保留 30 天  [清空] │
│ [全部] [文件] [文件夹]                 搜索已删除文件...      │
├───────────────────────────────────────────────────────────────┤
│ 📄 old-plan.md       根目录 / 文档     12 KB   剩余 29 天      │
│    删除于 2026-12-31 22:31            [恢复] [彻底删除]       │
│ 📁 草稿              根目录            -      剩余 12 天      │
│                                       [恢复] [彻底删除]       │
└───────────────────────────────────────────────────────────────┘
```

规则：

- 默认保留 **30 天**，可在设置页配置 7 / 30 / 90 天（最低 7 天，最高 90 天）；
- 回收站中的条目不可打开编辑，可查看名称、原路径、删除时间、原大小、剩余天数；
- 支持单条恢复、单条彻底删除、批量恢复、批量彻底删除、清空回收站；
- 恢复时如果原父目录仍存在，恢复到原目录；如果父目录已删除，则自动恢复父目录链，或按提示恢复到根目录（默认策略：优先恢复父目录链，若冲突则恢复到根目录）；
- 如果原位置已经存在同名文件，不覆盖，而是生成 `名称 (已恢复 1).md` 并提示；
- 备份云盘（只读视图）不展示删除入口与回收站入口。

#### 4.1.2 删除语义与后端能力

`CloudBackend` 能力拆分：

| 能力 | 官方云盘 | 自定义云盘（SFTP/WebDAV/S3/LocalDir） |
| --- | --- | --- |
| 原生软删除 | 支持（服务端字段） | 不支持 |
| 兼容回收站 | 不需要 | 移动到 `.markd/trash/<file_id>/` |
| 恢复 | 服务端恢复 + 更新索引 | 从 `.markd/trash/` 移回原路径 |
| 彻底删除 | 服务端物理删除 | 删除 `.markd/trash/` 内容 |

统一接口建议（`CloudBackend` 扩展）：

```rust
pub struct TrashCapability {
    pub native_trash: bool,
    pub retention_days_max: Option<u32>,
    pub purge_supported: bool,
}

pub trait CloudTrashBackend {
    fn trash_entry(&self, file_id: &str) -> Result<CloudFileMeta>;
    fn restore_entry(&self, file_id: &str, target_parent: Option<&str>) -> Result<CloudFileMeta>;
    fn purge_entry(&self, file_id: &str) -> Result<()>;
    fn list_trash(&self, cursor: Option<&str>) -> Result<TrashPage>;
}
```

对没有原生能力、也不支持 `.markd/trash` 隐藏目录的极端 provider（例如只读挂载或根目录限制的 WebDAV），能力降级为“立即删除 + 二次确认”，并在删除对话框中明确说明该云盘不支持回收站。

#### 4.1.3 定期清理

- 应用启动后后台执行一次过期清理，之后每 6 小时一次；
- 清理前仅处理 `expires_at_ms < now` 且 `restored_at_ms IS NULL` 的条目；
- 清理单条失败不阻塞其他条目，记录 `last_error` 与通知，可在回收站中手动重试；
- 后台清理任务不阻塞 UI，大目录删除分批执行，避免一次删除几千个文件造成卡顿。

#### 4.1.4 备份云盘与多服务器策略

- 主云盘删除 = 从活动目录移除并进入主云盘回收站；
- 备份云盘只跟随主云盘的“活动文件树”，因此删除操作同步为备份盘移除对应活动副本，不在备份盘单独保留用户可见回收站；
- 恢复主云盘条目后，同步线程重新将该文件镜像到备份云盘；
- 若主云盘不可用，备份盘继续保持只读，不允许在备份盘上恢复或删除。

#### 4.1.5 验收标准

- 删除任意文件或文件夹后 30 天内可恢复，恢复后内容和 hash 一致；
- 同名冲突恢复不覆盖现有文件；
- 彻底删除后无法恢复，且备份云盘活动副本同步移除；
- 应用重启后回收站列表和剩余天数正确；
- provider 不支持回收站时有明确降级提示。

---

### 4.2 传输中心（上传 / 下载队列）

#### 4.2.1 用户体验

- 页面右上角或底部状态栏显示传输状态胶囊：`↑ 2 ↓ 1` / `传输中 68%`；
- 点击展开「传输队列」浮层 / 侧边抽屉，包含：
  - 进行中：每个任务的名称、目标目录、进度条、速度、剩余时间、暂停 / 取消；
  - 等待中：可暂停、置顶、取消；
  - 失败：错误原因、重试按钮、重试全部；
  - 已完成：保留最近 50 条，可清空记录、打开所在目录；
- 页面底部固定一条轻量进度条显示当前主任务进度，不遮挡文件列表。

```text
┌──────────────────────────────────────────────┐
│ 传输队列          2 个进行中  ·  1 个失败     │
│ [全部] [进行中] [失败] [已完成]             │
├──────────────────────────────────────────────┤
│ 📄 设计文档.md → 工作/项目A                   │
│ ████████████████░░░░  68%  1.2 MB/s  剩余 8s │
│ [暂停] [取消]                                │
│                                              │
│ 📄 大文件.zip → 备份/2026-12                   │
│ ████░░░░░░░░░░░░░░░░  21%  [暂停] [取消]      │
│                                              │
│ ⚠ 周报.md  重试 1/3：网络超时  [重试]          │
└──────────────────────────────────────────────┘
```

#### 4.2.2 任务模型与状态机

```text
queued ──开始──► running ──完成──► done
  │                │
  │                ├──用户暂停──► paused ──继续──► queued
  │                ├──用户取消──► canceling ──► canceled
  │                └──失败──► retrying ──等待──► queued
  │                               └──超过重试次数──► failed
  └──用户取消──► canceled
```

规则：

- 同一 `(provider_id, src, dst)` 已存在运行中任务时，拒绝重复入队并提示；
- 默认并发：上传 3 个、下载 3 个（可在设置页调整 1–5）；
- 每个 provider 单独限流；官方云盘、SFTP、WebDAV、S3 各自有独立并发上限，避免打满远端连接；
- 上传按“先小后大”或用户手动置顶控制优先级；批量上传按选择顺序。
- 任务状态每次变更写入 `cloud_transfer_tasks`，UI 通过事件快照刷新，刷新频率最多 4 次/秒，避免进度回调造成频繁重绘。

#### 4.2.3 上传实现

统一上传流程：

1. **准备阶段（Preparing）**：校验文件名、格式限制（官方盘只允许 Markdown）、父目录是否存在；读取文件大小并计算 SHA-256；
2. **秒传预检（可选）**：官方云盘 / S3 支持时调用 `check_upload(hash, size)`，如果云端已有相同内容，复用内容或快速创建新条目；
3. **上传阶段**：
   - 官方云盘 / S3：分片上传（建议 5 MB 分片，可配置），记录 `upload_id` 与已完成分片列表；
   - SFTP / WebDAV / LocalDir：临时文件名 `<name>.part.<task_id>` 流式写入，支持断点信息；
4. **校验阶段**：完成后校验 SHA-256 与上传前一致，不一致则重试或失败；
5. **提交阶段**：原子 rename / complete 分片 / 写入索引，触发备份镜像与文件夹同步。

断点续传：

- 应用退出时正在运行的任务保存为 `paused`（保留 `bytes_done` / `upload_id` / 分片记录）；
- 下次启动自动恢复为 `queued`，默认不自动重试大于 3 次的失败任务；
- 分片已上传部分通过 HEAD/列表查询校验后跳过，不重复上传；
- 断点信息超过 7 天自动视为过期，清理临时分片并重新开始。

重试策略：

- 网络超时、5xx、连接断开：指数退避重试（2s / 5s / 15s，最多 3 次）；
- 认证失败（401/403）、路径不存在、名称非法：不自动重试，直接失败并展示原因；
- 磁盘满、本地文件被删除：立即失败并提示。

#### 4.2.4 下载实现

- 复用现有 `transfer.rs` 的首段优先机制：256 KB 首段快速打开，随后 1 MB 分片续传；
- 下载任务支持暂停后保留 `.part` 文件，继续时检查已有长度并发起 Range 请求；
- 下载完成必须校验 `sha256 == meta.hash`，通过后再原子改名为工作副本；
- 支持“下载全部”“按文件夹下载”，展开为多个子任务，保留目录结构；
- 目标本地目录冲突时按策略：覆盖 / 重命名 / 跳过，默认“重命名”，并在任务开始前可切换。

#### 4.2.5 进度与事件

建议扩展 `CloudEvent`：

```rust
pub enum CloudEvent {
    TransferQueued(TransferTaskSnapshot),
    TransferProgress { task_id: String, bytes_done: u64, total: Option<u64>, speed_bps: f64 },
    TransferStateChanged(TransferTaskSnapshot),
    TransferDone { task_id: String, file_id: String, provider_id: String },
    TransferFailed { task_id: String, error: String, retryable: bool },
    TrashChanged { provider_id: String, count: usize },
    QuotaUpdated(QuotaSnapshot),
    ConflictsDetected(Vec<ConflictRecord>),
    // 现有事件保持不变
}
```

UI 合并节流：后台 worker 每个分片只发轻量进度事件，UI 层按 250ms 合并刷新；完成 / 失败事件立即刷新。

#### 4.2.6 验收标准

- 10 MB 以上文件上传 / 下载可暂停、继续、取消，取消后无残留临时文件；
- 本地断网后上传进入失败 / 重试状态，恢复网络点击重试可继续；
- 应用退出重开，未完成上传任务能恢复并继续；
- 校验失败不会覆盖现有云端文件或本地工作副本；
- 大批量上传（100 个文件）队列 UI 不卡顿，失败项可单独重试。

---

### 4.3 同步冲突中心

#### 4.3.1 冲突判定

同步时对每个文件比较三份信息：

- `base_hash`：上次同步成功时的 hash；
- `local_hash`：当前本地工作副本 hash；
- `cloud_hash`：当前云端元数据 `hash`（或 `rev`）。

判定逻辑：

| 本地变化 | 云端变化 | 结果 |
| --- | --- | --- |
| 否 | 否 | 无需操作 |
| 是 | 否 | 正常上传本地修改 |
| 否 | 是 | 正常拉取云端更新 |
| 是 | 是 | 若 `local_hash == cloud_hash`：已收敛；否则进入冲突 |

#### 4.3.2 UI 与决策

- 检测到冲突时，不直接覆盖任何一侧；
- 在云盘页顶部显示 `发现 N 个同步冲突` 提示条，点击进入冲突中心；
- 冲突行展示：文件名、原路径、本地修改时间 / 云端修改时间、两边大小时长（可用时）；
- 操作：
  1. **保留本地**：将本地版本上传覆盖云端，并同步备份盘；
  2. **保留云端**：用云端版本覆盖本地工作副本；
  3. **保留两者**：本地版本以 `名称 (本地冲突副本 YYYY-MM-DD HHmm).md` 上传为新文件，原文件采用云端版本；
- 所有选择结果写入 `cloud_conflicts`，并重新同步索引；
- 冲突解决后从列表移除，保留历史记录在同步日志中；
- 备份云盘只读，不产生用户侧冲突。

#### 4.3.3 同步日志

- 新增“同步日志”页签，记录最近 200 条：时间、provider、文件、动作、结果、错误；
- 支持按失败筛选、复制错误信息；
- 避免把普通上传 / 下载进度写进日志，只记录状态变化与错误。

#### 4.3.4 验收标准

- 本地和云端同时修改同一文件后不会静默覆盖任一方；
- 三种处理方式结果正确，且都能撤销或从历史版本恢复；
- 冲突提示不会阻塞其他文件的正常同步；
- 重启应用后未解决冲突仍然存在。

---

### 4.4 配额与空间管理

#### 4.4.1 数据来源

- 官方云盘：后端新增 `GET /quota` 返回 `used_bytes / total_bytes / file_count / expires_days`；
- 自定义云盘：
  - 本地目录：`statvfs` 获取磁盘剩余空间；
  - SFTP / WebDAV / S3：若无法获取配额，展示“已用：根据索引统计 / 总量：未知”，不阻塞操作；
- 空间占用统计来自本地索引 `cloud_search_meta` 聚合，按目录递归求和。

#### 4.4.2 UI

- 云盘主页底栏：`已用 15.4 KB / 1 GB`（未知时只显示已用）；
- 悬停 / 点击展开占用明细：文件数、文件夹数、本地缓存占用、回收站占用（回收站是否计费按 provider 能力显示）；
- 设置页“云盘”页增加「存储空间」卡片，含占用进度条和「清理本地缓存」按钮；
- 上传前检查：`used + incoming > total` 时弹出提示，用户可选择取消或仅上传剩余空间允许的部分；支持秒传且命中时不扣新空间。

#### 4.4.3 验收标准

- 顶栏 / 底栏数值与云端返回和本地索引一致；
- provider 不提供配额时显示“未知”，不显示错误数字；
- 上传超限前有提示，不出现上传一半才失败；
- 清理本地缓存不影响云端文件，且清理后列表仍可正常下载打开。

---

## 5. 第二轮设计：搜索、整理与预览效率

### 5.1 全盘搜索、筛选、最近访问与收藏

#### 5.1.1 搜索范围与 UI

- 搜索框从“过滤当前目录”升级为“搜索整个云盘”；
- 搜索框左侧提供范围切换：`当前目录`（默认快速过滤） / `全部云盘`；
- 搜索结果面板包含：文件名、完整路径、类型、大小、修改时间、来源（本地缓存 / 仅云端）；
- 支持筛选：
  - 类型：全部 / 文件夹 / Markdown / 图片 / 其他；
  - 时间：不限 / 今天 / 最近 7 天 / 最近 30 天；
  - 大小：不限 / <100 KB / 100 KB–10 MB / >10 MB；
  - 排序：相关度 / 名称 / 修改时间 / 大小。
- 命中结果支持高亮匹配片段；点击结果直接打开文件或进入文件夹；右键提供“打开所在文件夹”“重命名”“下载”“删除”。

#### 5.1.2 索引更新

- 云端列表 / 变更事件到达时增量更新 `cloud_search_meta` 与 `cloud_search_fts`；
- 首次全盘搜索如果索引不完整，后台异步遍历当前目录树并逐步补齐；
- 索引失败不影响云盘列表；查询优先查 FTS，SQLite 不支持 trigram 时回退：
  - 短词 / 中文词：`LIKE '%query%'` 扫描；
  - 英文词：按 token 匹配；
- 搜索结果做 100ms 防抖；输入法组合期间不触发请求；
- 结果分页：默认每页 50 条，滚动到底加载下一页。

#### 5.1.3 最近访问与收藏

- 打开 / 下载 / 预览文件时记录 `last_opened_at_ms`；
- 云盘首页增加「最近访问」快捷区或筛选标签，最多显示 8 条；
- 列表 / 网格卡片增加星标按钮，收藏状态存 `favorite`；
- 收藏可在侧栏或筛选器中快速查看；删除文件后收藏记录标记失效，恢复后保留。

#### 5.1.4 验收标准

- 10,000 个文件下输入关键字 200ms 内出首批结果；
- 跨目录同名文件都能被搜索到，路径展示正确；
- 中文输入法组合输入不触发抖动请求；
- 收藏 / 最近访问在重启后保留；
- 删除或重命名文件后搜索结果及时更新。

---

### 5.2 多选、批量操作与拖拽整理

#### 5.2.1 多选交互

- 列表 / 网格支持：
  - 单击：普通打开 / 选择；
  - Cmd/Ctrl + 单击：切换单项选中；
  - Shift + 单击：连续范围选中；
  - 列表 / 网格空白区域拖拽：框选（列表可按行范围实现）；
  - `Cmd/Ctrl + A`：选中当前目录全部可见项；
  - `Esc`：清空选择。
- 选中项显示主题色高亮，顶部出现“批量操作栏”：
  - `已选 N 项`、移动、复制、下载、删除、收藏、取消选择；
  - 操作结束后保持或清空选择（默认清空，可在实现中统一）。

#### 5.2.2 批量操作能力

| 操作 | 说明 | 失败处理 |
| --- | --- | --- |
| 批量移动 | 选择目标文件夹，保留文件名；重名自动追加序号 | 逐项结果，失败不影响其余 |
| 批量复制 | 生成副本或按策略重命名；大文件走传输队列 | 同上 |
| 批量下载 | 保留目录结构打包或下载到指定文件夹 | 汇总失败原因 |
| 批量删除 | 统一进入回收站；弹出确认显示数量 | 失败项保留在列表 |
| 批量收藏 | 直接切换状态 | 无失败 |

批量操作统一产生 `CloudBatchTask`，列表展示总进度、成功数、失败数，可展开查看失败项原因并重试。

#### 5.2.3 拖拽整理

- 将列表 / 网格中的文件拖到：
  - 文件夹行 / 卡片 → 移动到该文件夹；
  - 面包屑中的某个目录 → 移动到该目录；
  - 左侧目录树节点 → 移动到该目录；
  - 空白区域 → 不处理，避免误移动。
- 拖拽悬停文件夹 600ms 自动高亮；拖到折叠目录时自动展开；
- 拖动时显示浮层徽标（文件数 / 名称），目标位置显示高亮描边；
- 释放后若目标目录与当前目录相同或包含源目录自身，拒绝并提示「不能移动到自身或其子目录」；
- 拖拽移动失败时回滚视觉状态并提示。

#### 5.2.4 验收标准

- Cmd/Ctrl、Shift 多选与实际文件集合一致；
- 批量移动 100 个文件时逐项进度可见，单项失败不影响其余；
- 文件夹不能移动到自身子目录；
- 拖拽到目录树 / 面包屑 / 列表文件夹都生效；
- 批量删除全部进入回收站并可恢复。

---

### 5.3 文件预览与版本对比

#### 5.3.1 预览抽屉

点击文件后默认沿用现有打开逻辑；对于不支持直接打开的类型，提供右侧预览抽屉：

- **Markdown**：复用现有 AST 渲染器渲染，支持滚动，不修改原文件；
- **图片**：PNG / JPG / WebP / GIF（静态首帧或限制大小），支持缩放适配、加载失败占位；
- **PDF**：接入现有 PDF 能力（如已有 PDF 渲染 / 系统打开），预览失败时提供“用系统程序打开”；
- **纯文本 / 代码**：只读预览，限制最大 2 MB，超出提示下载；
- **未知 / 二进制**：显示文件信息 + “下载 / 用系统程序打开”。

预览抽屉支持：

- 上 / 下切换同目录文件；
- `Esc` 关闭；
- 底部显示大小、修改时间、hash 前 8 位、本地缓存状态；
- 仅预览的文件不自动写入本地工作副本，避免占用缓存；用户点击“下载”或“缓存”才写入。

#### 5.3.2 历史版本对比

- 历史版本列表增加选择基准版本（左侧）和当前 / 另一版本（右侧）；
- Markdown / 文本支持并排 / 行内差异：
  - 行级 diff：新增绿色、删除红色、修改同时显示两行；
  - 行内字符级高亮：仅对变化行做二次 diff；
  - 空行、换行统一按 LF 比较；
  - 大文件限制：超过 1 MB 或超过 5,000 行时只显示行级摘要，提示文件过大；
- 历史版本操作：恢复到此版本、下载此版本、复制内容；
- 恢复前弹出确认，说明会生成新版本 `rev`，不物理覆盖历史记录；
- diff 算法使用简单、确定性的行 diff（Myers 或等价实现），不依赖远端服务，保证离线可用。

#### 5.3.3 验收标准

- Markdown、图片、纯文本预览不破坏原文件；
- 版本对比能正确标出新增、删除、修改行；
- 恢复历史版本后生成新 rev，旧版本仍可查看；
- 大文件预览 / diff 有明确限制提示，不冻结 UI。

---

### 5.4 大目录体验、状态记忆与快捷键

#### 5.4.1 虚拟滚动与分页

- 列表视图使用 `egui::ScrollArea::show_rows` 或自研虚拟行渲染，只渲染视口内 ±5 行；
- 网格视图按行虚拟化，一次只布局可见行；
- 后端 / 本地索引支持分页令牌，单页 200–500 条，快速滚动到底部时自动加载下一页；
- 文件夹进入时展示加载骨架，不阻塞旧列表消失后的整帧重排；
- 列表滚动条保留当前目录正常长度，不出现跳顶。

#### 5.4.2 状态记忆

- 每个云盘记录最近一次浏览目录、排序键、排序方向、视图模式（列表 / 网格）；
- 可选记忆每个目录滚动位置，最多保留最近 20 个目录；
- 设置写入 `cloud_ui_state`，不写 `config.json` 以免污染主配置；
- 刷新 / 切换账户后行为：
  - 同一 provider 保留上次状态；
  - provider 被删除时清理对应记录。

#### 5.4.3 键盘操作

| 快捷键 | 行为 |
| --- | --- |
| `↑ / ↓` | 移动当前焦点项 |
| `Enter` | 打开当前项 / 进入文件夹 |
| `F2` | 重命名（主云盘可编辑时） |
| `Delete / Backspace` | 移入回收站（需确认或可配置） |
| `Cmd/Ctrl + A` | 当前目录全选 |
| `Cmd/Ctrl + F` | 聚焦搜索框 |
| `Cmd/Ctrl + C / X / V` | 云盘内复制 / 剪切 / 粘贴到当前目录（后续可扩展） |
| `Esc` | 清除选择 / 关闭弹出层 |
| `Space` | 快速预览当前文件 |

注意：快捷键在输入框聚焦或弹窗打开时不拦截，避免与编辑器 / 文本输入冲突。

#### 5.4.4 缓存清理

- 设置页「云盘」增加「本地缓存」卡片：显示缓存大小、工作副本数、临时分片数；
- 清理操作只删除本地缓存与 `.part` 临时文件，不删除云端文件，不影响当前已打开编辑器中的未保存内容；
- 正在使用的文件跳过清理并提示；
- 清理完成后释放空间并刷新配额统计。

#### 5.4.5 验收标准

- 10,000 条文件列表滚动稳定，无明显卡顿和跳顶；
- 切换目录再返回，视图 / 排序 / 滚动位置正确恢复；
- 上述快捷键在列表、网格、搜索和预览场景按语义生效；
- 清理缓存后云端文件仍完整可下载。

---

## 6. 后端与 Provider 接口扩展

### 6.1 官方云盘后端（markd-backend）建议接口

> 以下为需新增 / 扩展的接口草案，具体路径可按现有路由风格调整。

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| `DELETE /files/:id` | 软删除（移入回收站） | 返回 trash 条目元数据 |
| `GET /trash` | 回收站列表，支持 `cursor / limit / kind` | 返回条目、原路径、删除时间、剩余天数 |
| `POST /trash/:id/restore` | 恢复到原路径或指定 parent | 冲突时返回 409 或新名称 |
| `DELETE /trash/:id` | 彻底删除 | 幂等成功 |
| `POST /trash/empty` | 清空回收站 | 返回清理数量 |
| `GET /quota` | 配额、已用、文件数、保留天数 | 配额变更时实时更新 |
| `POST /files/upload/check` | hash + size 秒传预检 | 返回 `exists` / `upload_id` / 分片大小 |
| `POST /files/:id/multipart/init` | 初始化分片上传 | 返回 upload_id |
| `PUT /files/:id/multipart/:upload_id/:part` | 上传分片 | 支持幂等重传 |
| `POST /files/:id/multipart/:upload_id/complete` | 合并校验 | 返回最终 `CloudFileMeta` |
| `DELETE /files/:id/multipart/:upload_id` | 取消分片上传 | 清理临时分片 |
| `GET /files/search` | 全盘搜索 | `q / kind / from / to / min_size / max_size / sort / cursor` |
| `GET /files/recent` | 最近访问 | 基于服务端或本地索引 |
| `POST /files/batch` | 批量 move / copy / delete / favorite | 返回逐项结果 `results[]` |

兼容性要求：

- 老版本客户端不认识新字段时忽略；
- 新接口失败不能影响旧列表接口；
- 所有批量操作接口返回逐项 `{id, ok, error?, meta?}`，便于 UI 展示部分失败。

### 6.2 `CloudBackend` trait 扩展

```rust
#[derive(Clone, Copy, Debug, Default)]
pub struct BackendCapabilities {
    pub native_trash: bool,
    pub restore: bool,
    pub quota: bool,
    pub batch: bool,
    pub multipart_upload: bool,
    pub hash_dedup: bool,
    pub range_download: bool,
    pub preview_inline: bool,
}

pub trait CloudBackendExt {
    fn capabilities(&self) -> BackendCapabilities;

    // 回收站（不支持时返回 Unsupported，由上层降级）
    fn list_trash(&self, cursor: Option<&str>, limit: usize) -> Result<TrashPage>;
    fn restore_trash(&self, file_id: &str, target_parent: Option<&str>) -> Result<CloudFileMeta>;
    fn purge_trash(&self, file_id: &str) -> Result<()>;

    // 配额
    fn quota(&self) -> Result<Option<QuotaInfo>>;

    // 搜索（本地索引优先，不要求所有 provider 支持服务端搜索）
    fn search(&self, query: &SearchQuery) -> Result<SearchPage>;

    // 批量操作
    fn batch(&self, ops: Vec<BatchOp>) -> Result<Vec<BatchOpResult>>;
}
```

实现建议：

- 官方云盘优先走服务端能力；
- SFTP / WebDAV / S3 / LocalDir 复用现有目录遍历与 manifest 对比，提供本地兼容回收站和批量顺序执行；
- 不支持的能力返回 `Unsupported`，UI 根据 `capabilities()` 决定入口显示与文案，禁止“假成功”。

---

## 7. 状态与事件集成

### 7.1 `CloudEvent` 扩展

在现有事件枚举上增量添加，保持旧事件兼容：

```rust
pub enum CloudEvent {
    // 现有事件省略…

    TrashLoaded { provider_id: String, items: Vec<TrashEntry> },
    TrashChanged { provider_id: String, count: usize },

    TransferSnapshot { tasks: Vec<TransferTaskSnapshot> },
    TransferProgress { task_id: String, bytes_done: u64, total: Option<u64>, speed_bps: f64 },

    QuotaUpdated { provider_id: String, quota: QuotaInfo },
    ConflictsUpdated { provider_id: String, conflicts: Vec<ConflictRecord> },
    SearchIndexUpdated { provider_id: String, indexed: usize },
    BatchProgress { batch_id: String, done: usize, total: usize, failed: usize },
}
```

### 7.2 刷新与节流

- `TransferProgress` 高频事件在 `CloudUiState` 中只更新内存快照并 `ctx.request_repaint()`；
- 队列状态失败 / 完成事件立即触发重绘与通知；
- 回收站变化、配额变化、冲突变化使用事件驱动刷新，不靠定时轮询；
- 后台线程退出或 provider 被删除时，未完成任务标记为 canceled 并清理临时文件。

---

## 8. 交互与文案约定

### 8.1 删除确认

- 单文件：`将「文件名」移入回收站？可在 30 天内恢复。` 按钮：`移入回收站` / `取消`；
- 文件夹：`将「文件夹名」及其中 N 项移入回收站？`；
- 彻底删除：`彻底删除后无法恢复，确定删除「文件名」？` 按钮使用危险色；
- 批量删除：`将选中的 N 项移入回收站？` 确认后执行。

### 8.2 错误提示

统一使用短 toast + 可展开详情，不弹大段错误框：

- 网络错误：`网络连接失败，已加入重试队列`；
- 认证失败：`云盘认证已失效，请在云盘设置中重新连接`；
- 空间不足：`云端空间不足，还需 12.4 MB`；
- 冲突：`检测到同步冲突，请选择要保留的版本`；
- 不支持能力：`当前云盘不支持回收站，删除后将无法恢复`。

### 8.3 只读与备份云盘

- 备份云盘视图不显示新建、上传、重命名、删除、移动、批量修改、收藏（收藏可本地记录，但建议禁用写入类操作）；
- 备份云盘仍允许预览、下载、搜索、刷新、复制链接（若有）；
- 回收站、冲突中心只在主云盘生效；主云盘切换后对应状态重新加载。

---

## 9. 测试方案

### 9.1 单元测试

- `validate_name` / 路径合法性、回收站条目序列化与过期判断；
- 传输任务状态机转换，非法转换被拒绝；
- 断点续传：分片完成记录、已有分片跳过、过期清理；
- diff 算法：新增 / 删除 / 修改 / 空行 / 中文 / 大文件阈值；
- 配额聚合计算，目录递归大小与本地缓存清理选择；
- 冲突判定矩阵（本地改、云端改、双方同改、同 hash 收敛）。

### 9.2 集成测试（`markd-core-cloud/tests`）

新增测试文件建议：

- `trash_restore_cycle.rs`：删除 → 列表 → 恢复 → 同名冲突 → 恢复父目录链 → 彻底删除 → 过期清理；
- `transfer_queue_recovery.rs`：入队 → 并发执行 → 暂停 / 继续 / 取消 → 模拟网络失败重试 → 重启恢复；
- `sync_conflict_resolution.rs`：本地云端同时修改 → 冲突记录 → 三种解决策略 → 备份镜像更新；
- `quota_and_batch.rs`：配额拦截、批量移动 / 复制 / 删除部分失败；
- `search_index.rs`：中文 / 英文 / 子串 / 拼音不要求、筛选与增量索引更新；
- `preview_version_diff.rs`：历史版本恢复与 Markdown 差异计算。

Provider 测试矩阵：

- 官方云盘（mock backend）覆盖软删除、配额、分片、秒传、搜索接口；
- LocalDir 覆盖兼容回收站、批处理、断点续传；
- SFTP / WebDAV / S3 至少覆盖能力降级、上传校验、恢复失败提示；
- 备份云盘只读测试：禁止删除 / 移动 / 恢复，确认镜像同步与主盘一致。

### 9.3 UI 回归测试

在现有 `markd-ui-cloud` 测试基础上补充：

- 回收站空态 / 有数据 / 剩余天数展示 / 恢复确认；
- 传输队列浮层各状态渲染、进度不溢出、按钮命中；
- 冲突中心三种选择按钮可点击；
- 搜索面板输入防抖、筛选条件切换、结果高亮；
- 多选后在列表 / 网格视图高亮一致，批量操作栏可见；
- 预览抽屉图片 / Markdown 渲染和 Esc 关闭；
- 大列表虚拟滚动到第 1000 行不 panic、不越界。

### 9.4 性能指标

| 场景 | 目标 |
| --- | --- |
| 10,000 文件列表首屏 | 100ms 内出现首批行 |
| 列表滚动 | 平均 ≥ 50 FPS（MacBook / 普通 PC） |
| 全盘搜索输入 | 防抖后 200ms 内出首批结果 |
| 100 个文件批量入队 | 100ms 内队列可见 |
| 进度事件刷新 | UI 重绘 ≤ 4 次/秒/任务组 |
| 1 GB 文件上传暂停 / 恢复 | 不重复上传已完成分片（支持分片协议时） |

---

## 10. 实施里程碑

### 第一轮

| 阶段 | 内容 | 预估 |
| --- | --- | --- |
| R1-M1 | 数据表迁移、回收站 core API、官方 mock、LocalDir 兼容回收站 | 2–3 天 |
| R1-M2 | 回收站 UI、删除确认、恢复 / 彻底删除 / 过期清理 | 2 天 |
| R1-M3 | 传输任务表 + 队列调度 + 上传 / 下载暂停继续取消重试 + UI 队列 | 4–5 天 |
| R1-M4 | 官方 / S3 分片上传、秒传预检、哈希校验、断点恢复 | 3–4 天 |
| R1-M5 | 冲突记录与冲突中心、同步日志 | 2 天 |
| R1-M6 | 配额接口与空间统计、上传前检查、缓存清理入口 | 2 天 |

### 第二轮

| 阶段 | 内容 | 预估 |
| --- | --- | --- |
| R2-M1 | 搜索索引表、增量索引、全盘搜索与筛选、最近访问 | 3–4 天 |
| R2-M2 | 收藏状态与首页快捷入口 | 1 天 |
| R2-M3 | 多选模型、批量操作队列和批量操作栏 | 2–3 天 |
| R2-M4 | 列表 / 网格 / 目录树 / 面包屑拖拽移动 | 2–3 天 |
| R2-M5 | 预览抽屉（Markdown / 图片 / 文本）与历史版本 diff、恢复 | 3–4 天 |
| R2-M6 | 虚拟滚动、分页、视图状态记忆、快捷键、缓存清理 | 2–3 天 |

> 以上为粗略工作量，官方后端接口需要与 `markd-backend` 同步排期；若后端先以 mock / 兼容实现，前端可先完成交互，再切真实接口。

---

## 11. 风险与应对

| 风险 | 影响 | 应对 |
| --- | --- | --- |
| 自定义 provider 能力差异大 | 回收站、配额、分片无法统一 | 能力声明 + 兼容回收目录 + UI 明确降级 |
| 官方后端接口未就绪 | 上传队列 / 冲突 / 配额阻塞 | 先做本地索引与兼容层，官方 mock 先行 |
| 传输队列与现有同步 worker 重复写文件 | 数据竞争或重复上传 | 统一收口到任务队列，同步 worker 只提交任务并等待结果 |
| 回收站与备份盘镜像不一致 | 恢复后备份缺失或残留 | 以主盘最终活动树为准，恢复 / 删除都触发镜像对账 |
| 大目录全量渲染导致卡顿 | UI 掉帧 | 虚拟滚动 + 分页 + 限制索引更新批量大小 |
| 中文全文搜索性能差 | 搜索结果慢 | trigram FTS + LIKE 回退 + 限制首屏结果，后续再做 pinyin 分词 |
| 冲突副本命名重复 | 覆盖用户文件 | 统一用序号递增生成不重名副本，拒绝覆盖 |
| 多任务并发打满弱网 / SFTP 连接 | 超时率升高 | provider 级并发上限、指数退避、可暂停队列 |

---

## 12. 需要确认的事项

1. 官方云盘回收站默认保留 30 天、可配置 7 / 30 / 90 天，是否接受？
2. 回收站是否计入云端空间占用（官方云盘按后端策略决定，自定义云盘可计入）？
3. 传输队列默认并发 3，是否需要提供“同时上传 / 下载数量”设置项？
4. 文件预览抽屉是否优先支持 Markdown、图片、纯文本，PDF 接入现有能力即可？
5. 批量删除是否需要二次确认？默认建议需要，单文件可在设置中关闭确认。
6. 第二轮是否包含“云盘内复制 / 剪切 / 粘贴”快捷键，还是先只做批量按钮 + 拖拽？
7. 搜索是否只做文件名 / 路径匹配，还是需要 Markdown 正文全文搜索（全文索引需要额外存储与更新成本）？

---

## 13. 总体验收清单

### 第一轮

- [ ] 删除文件进入回收站，支持单条 / 批量恢复与彻底删除；
- [ ] 回收站过期自动清理，重启后数据保留；
- [ ] 上传 / 下载任务可暂停、继续、取消、重试，应用重启可恢复未完成任务；
- [ ] 大文件支持分片 / 断点续传且校验失败不覆盖目标；
- [ ] 本地云端同时修改产生冲突，三种处理策略结果正确；
- [ ] 配额展示、上传前空间检查、按目录占用统计与本地缓存清理可用；
- [ ] 备份云盘保持只读，主盘删除 / 恢复正确镜像。

### 第二轮

- [ ] 全盘搜索、筛选、结果路径与跳转可用，搜索索引随变更增量更新；
- [ ] 最近访问与收藏可查看、可清除；
- [ ] 多选、批量移动 / 复制 / 下载 / 删除 / 收藏可用且有逐项失败反馈；
- [ ] 文件可拖拽到文件夹、面包屑、目录树，自身 / 子目录移动被拒绝；
- [ ] Markdown / 图片 / 文本预览可用，历史版本可对比并可恢复；
- [ ] 10,000 文件下列表 / 网格滚动流畅，视图状态记忆和快捷键可用。
