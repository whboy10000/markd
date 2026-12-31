# Markd 云盘第三轮优化设计文档：分享、协作与安全

> 状态：设计稿（待评审 / 待排期）
> 范围：第三轮（对外分享、团队空间与权限、安全审计，并补齐前两轮遗留的传输队列、全文搜索与大目录性能底座）
> 前置文档：`docs/CLOUD_DRIVE_P0_P1.md`、`docs/CLOUD_SYNC.md`、`docs/CLOUD_PROVIDERS.md`、`docs/CLOUD_FOLDERS.md`、`docs/CLOUD_MULTI_SERVER.md`
> 适用端：Markd 桌面端（Rust / egui 0.37）、`markd-backend`（Rust + PostgreSQL）、`markd-backoffice`（Vue 3 管理端）

---
## 1. 背景与现状
### 1.1 前两轮已经完成的能力

结合 `CLOUD_DRIVE_P0_P1.md` 的落地结果，当前云盘已经具备：

- 多类型云盘接入：官方云盘、自定义云盘（SFTP / WebDAV / S3 / 本地目录等）；
- 多服务器只读备份镜像、多设备增量同步、历史版本读取；
- 文件夹创建、指定目录上传、拖拽移动、面包屑与目录树；
- 云盘主页：全部文件 / 最近访问 / 收藏 / 回收站四个范围入口；
- 当前目录与全盘文件名 / 路径搜索、类型与时间筛选；
- 多选、批量收藏 / 移动 / 复制 / 删除、快捷键（全选、批量删除、Esc）；
- 删除前本地回收站快照，支持恢复、彻底删除、清空与 30 天过期清理；
- 传输任务记录浮层、同步冲突中心、配额展示；
- 历史版本对比（LCS 行级 diff）；
- 按云盘 / 目录 / 范围记忆滚动位置。

### 1.2 前两轮遗留的技术缺口

以下问题在第三轮中不宜继续拖延，它们会直接影响“分享与协作”的体验上限，列为第三轮基础补强项：

1. **回收站、传输任务、冲突、收藏、最近访问目前仍是分散的本地 JSON / 目录快照**：缺少统一的 SQLite 状态表，重启恢复、查询与多任务调度能力有限；
2. **传输中心目前偏“记录展示”**：上传 / 下载还没有真正的持久化任务队列，未实现暂停、继续、取消、重试、分片与断点续传；
3. **全盘搜索只是拉取全量索引后本地过滤**：文件数量增长后延迟明显，也不支持 Markdown 正文全文检索；
4. **大目录还没做真正的虚拟滚动**：只做了滚动位置记忆，10,000 级目录仍有首屏与滚动性能风险；
5. **分享能力完全空白**：无法把单篇文档或整个文件夹以只读链接发给未登录用户；
6. **团队空间只有侧栏占位**：没有空间模型、成员角色、邀请与权限判定；
7. **云端安全治理不足**：缺少分享访问日志、敏感操作审计、链接撤销与限流策略。

### 1.3 第三轮定位

前两轮解决的是“**单个用户自己能管好云盘**”。

第三轮解决的是“**文件可以安全地交给别人看，也可以和团队一起管**”，把 Markd 云盘从“个人云存储”升级为“**可分享、可协作、可审计的文档云盘**”。

---

## 2. 第三轮总目标

### 2.1 一句话目标
> 在不破坏现有个人云盘体验与本地优先架构的前提下，建立完整的**外链分享 + 团队空间 + 权限与审计**体系，并把传输队列、全文搜索、大目录虚拟滚动补齐为可持续演进的基础设施。
### 2.2 分主线目标
#### 主线 A：对外分享（P0）

- 任意个人云盘文件 / 文件夹可以生成只读分享链接；
- 链接支持密码、有效期、下载开关、下载次数上限与随时撤销；
- 未登录用户在浏览器打开分享链接即可安全预览 / 下载，不暴露云盘其他目录；
- 桌面端提供分享弹窗、已有链接管理（查看访问 / 下载次数、复制、撤销）；
- 所有公开访问受速率限制、防枚举、安全响应头保护。

#### 主线 B：团队空间与权限（P0）

- 用户可以创建团队空间、邀请成员、设置角色（所有者 / 管理员 / 编辑者 / 查看者）；
- 团队空间拥有独立的文件树与配额归属，侧栏「团队空间」从占位变成真实入口；
- 权限判定统一在服务端完成，客户端只做展示与预判；
- 团队成员变更、文件移动、删除等敏感操作写入审计日志。

#### 主线 C：安全与可审计（P0）

- 分享 token 只存哈希，明文只在创建时返回一次；
- 分享密码使用 Argon2id 哈希存储，错误尝试有限流与锁定；
- 公开分享页使用严格 CSP、Markdown HTML 清洗、SVG / HTML 不当内联脚本执行；
- 敏感操作审计（分享创建 / 撤销、成员变更、空间删除、恢复 / 彻底删除、登录设备变更）。

#### 主线 D：基础能力补强（P0 收尾 / P1）

- 传输队列真实落地：SQLite 持久化、并发调度、暂停 / 继续 / 取消 / 重试、分片与断点续传；
- Markdown 正文全文搜索（SQLite FTS5 trigram）+ 文件名 / 路径搜索统一入口；
- 列表与网格视图虚拟滚动，10,000 文件可流畅浏览；
- 将收藏、最近访问、回收站元数据、冲突记录统一迁移到 `index.db`，JSON 作为兼容回退。
### 2.3 非目标（第三轮不做）

- 多人实时光标协同编辑（CRDT / OT）；
- 评论、批注、@ 提醒与消息中心；
- 公开分享的在线编辑权限（第三轮外链只读，`edit` 权限仅在表结构保留）；
- 文件夹级细粒度 ACL 的完整自定义授权（第三轮先做空间级角色，文件夹级 ACL 预留）；
- 完整 OAuth 对接各云厂商账号体系；
- 桌面端文件系统虚拟挂载（Finder / 资源管理器扩展）；
- 第三方云盘（SFTP / WebDAV / S3 / 本地目录）的外链分享。它们不支持 Markd 公开访问页，UI 明确提示「当前云盘不支持分享链接」。

---

## 3. 总体架构
### 3.1 分层与服务边界

```text
┌─────────────────────────────────────────────────────────────────────┐
│ 客户端 markd-ui-cloud                                               │
│  分享弹窗 / 分享管理 / 团队空间侧栏 / 成员与角色管理 /               │
│  公共预览壳（仅本地文档预览复用）/ 传输队列 / 全文搜索面板 /         │
│  虚拟滚动列表与网格 / 审计提示                                       │
├─────────────────────────────────────────────────────────────────────┤
│ 客户端 markd-core-cloud                                             │
│  share（模型 / 请求） / team（空间 / 成员） / transfer_queue         │
│  search_index（FTS5） / index（SQLite 状态迁移） / worker（调度）    │
├─────────────────────────────────────────────────────────────────────┤
│ 官方后端 markd-backend（Rust + PostgreSQL）                          │
│  /api/v1/cloud/shares         分享管理（需登录）                     │
│  /api/v1/share/{token}        公开访问（无需登录，限流）             │
│  /api/v1/spaces               团队空间与成员                         │
│  /api/v1/cloud/spaces/{id}/files  空间内文件操作（复用现有文件服务） │
│  公共分享页 HTML 渲染 + 安全头                                       │
├─────────────────────────────────────────────────────────────────────┤
│ 管理端 markd-backoffice（Vue 3）                                     │
│  分享治理 / 空间治理 / 审计日志查询 / 异常访问统计                   │
├─────────────────────────────────────────────────────────────────────┤
│ 本地持久化                                                           │
│  ~/.markd/cloud/index.db（SQLite WAL）                                │
│  cloud_files / cloud_transfer_tasks / cloud_search_fts /            │
│  cloud_trash_meta / cloud_conflicts / cloud_favorites / cloud_recent │
└─────────────────────────────────────────────────────────────────────┘
```

### 3.2 关键设计原则

1. **个人云盘与团队空间共用文件服务内核**：文件元数据、版本、上传下载、历史版本逻辑复用，只在「作用域解析」与「权限检查」两层分叉，避免复制一套文件系统。
2. **权限服务端裁决**：所有空间文件接口先经过 `authorize(actor, space_id, action)`；客户端隐藏按钮只是体验优化，不作为安全边界。
3. **外链分享是只读投影**：公开访问只能看到分享目标本身（文件或目标文件夹子树），不能通过路径穿越访问其他文件；文件夹分享只按相对路径解析。
4. **能力声明驱动 UI**：`CloudBackend` 增加 `Caps.shares`、`Caps.spaces`，自定义云盘为 `false`；分享 / 团队空间入口在自定义云盘下显示说明而不是报错。
5. **本地优先不回退**：自定义云盘、离线阅读、本地工作副本、自动同步行为保持不变；新功能只在官方云盘启用。
6. **可撤销、可审计**：分享链接、成员权限、设备会话都可随时撤销；关键动作落审计表，不把敏感明文写入日志。

### 3.3 核心数据流

```text
[创建分享]
用户右键文件 → 分享弹窗 → POST /api/v1/cloud/shares
  → 服务端校验文件归属 / 团队角色（至少 viewer）
  → 生成随机 token（32 字节 base64url），DB 只存 SHA-256(token)
  → 返回 {share_id, url, token(仅此一次), expires_at}
  → 客户端复制链接，可在「分享管理」看到访问 / 下载统计

[访问分享]
未登录浏览器 GET /s/{token}
  → 后端按 token 哈希查 cloud_share_links（未撤销、未过期）
  → 有密码 → 输密码页 → Argon2id 校验 → 下发短时 share_session（HttpOnly Cookie，10 分钟）
  → 渲染安全预览页 / 列表页 / 下载（校验 max_downloads）
  → 写 cloud_share_access_logs（只记 IP 哈希与 UA 哈希，保留 90 天）

[团队空间操作]
客户端切到团队空间 → GET /api/v1/spaces
  → 选中 space_id → 文件接口带 space_id
  → 服务端解析成员角色 → 校验动作
  → 复用 cloud_files / cloud_file_versions / cloud_changes（带 space_id）
  → 写 cloud_audit_logs（敏感操作）

[传输队列]
用户上传 / 下载 / 批量移动 → 入队 cloud_transfer_tasks(SQLite)
  → 调度器按并发上限取任务 → 分片 / 流式传输
  → 进度事件节流发往 UI → 完成后更新 cloud_files 缓存并触发同步
  → 应用重启后扫描 queued / running 任务恢复
```

---

## 4. 数据模型设计

### 4.1 PostgreSQL（官方后端）

> 原则：尽量复用现有 `cloud_files`、`cloud_file_versions`、`cloud_changes`、`cloud_devices`、`cloud_usage`；新增表集中在分享、团队空间与审计。若现有后端表尚未完全按 `CLOUD_SYNC.md` 第 9 节落地，以该文档为准，本节只给增量。

#### 4.1.1 分享链接 `cloud_share_links`（替换原预留表）

```sql
CREATE TABLE cloud_share_links (
    share_id        UUID PRIMARY KEY,
    token_hash      TEXT NOT NULL UNIQUE,       -- SHA-256(token) hex；不存明文 token
    owner_user_id   BIGINT NOT NULL REFERENCES users(id),
    scope_kind      TEXT NOT NULL,              -- personal | space
    space_id        UUID,                       -- scope_kind = space 时必填
    file_id         UUID NOT NULL,              -- 被分享的文件或文件夹 id
    permission      TEXT NOT NULL DEFAULT 'read', -- 第三轮仅 read；edit 预留
    password_hash   TEXT,                       -- Argon2id PHC 字符串；NULL 表示无密码
    expires_at      TIMESTAMPTZ,                -- NULL 表示永久
    allow_download  BOOLEAN NOT NULL DEFAULT TRUE,
    max_downloads   INT,                        -- NULL 表示不限制
    download_count  INT NOT NULL DEFAULT 0,
    view_count      BIGINT NOT NULL DEFAULT 0,
    revoked_at      TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_accessed_at TIMESTAMPTZ
);
CREATE INDEX cloud_share_links_owner ON cloud_share_links (owner_user_id, created_at DESC);
CREATE INDEX cloud_share_links_file ON cloud_share_links (file_id) WHERE revoked_at IS NULL;
CREATE INDEX cloud_share_links_space ON cloud_share_links (space_id) WHERE space_id IS NOT NULL;
```

约束与说明：

- 同一文件可同时存在多个有效链接（不同密码 / 有效期 / 下载限制），便于「发给客户」和「发给同事」分别管理；
- 撤销通过 `revoked_at` 软标记，保留统计；创建新链接不覆盖旧链接；
- `scope_kind = personal` 时校验 `file_id` 属于 `owner_user_id`；`scope_kind = space` 时校验 `owner_user_id` 是空间成员且至少 `viewer`。

#### 4.1.2 分享访问日志 `cloud_share_access_logs`

```sql
CREATE TABLE cloud_share_access_logs (
    id          BIGSERIAL PRIMARY KEY,
    share_id    UUID NOT NULL REFERENCES cloud_share_links(share_id) ON DELETE CASCADE,
    action      TEXT NOT NULL,      -- view | list | download | auth_fail | expired_hit | revoked_hit
    file_id     UUID,               -- 文件夹分享时具体访问的文件
    ip_hash     TEXT NOT NULL,      -- HMAC-SHA256(ip, 服务端盐)；不存原始 IP
    ua_hash     TEXT NOT NULL,      -- 同上
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX cloud_share_access_logs_share_time ON cloud_share_access_logs (share_id, created_at DESC);
```

- 仅保留最近 90 天，定时任务按 `created_at` 清理；
- 不做细粒度用户追踪，桌面端管理仅展示「最近访问时间 + 次数」，后台管理端可按 `share_id` 查异常访问。

#### 4.1.3 团队空间 `cloud_spaces`

```sql
CREATE TABLE cloud_spaces (
    space_id      UUID PRIMARY KEY,
    owner_user_id BIGINT NOT NULL REFERENCES users(id),
    name          TEXT NOT NULL,
    description   TEXT NOT NULL DEFAULT '',
    icon          TEXT NOT NULL DEFAULT 'team',
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at    TIMESTAMPTZ
);
CREATE INDEX cloud_spaces_owner ON cloud_spaces (owner_user_id) WHERE deleted_at IS NULL;
```

#### 4.1.4 空间成员 `cloud_space_members`

```sql
CREATE TABLE cloud_space_members (
    space_id    UUID   NOT NULL REFERENCES cloud_spaces(space_id) ON DELETE CASCADE,
    user_id     BIGINT NOT NULL REFERENCES users(id),
    role        TEXT   NOT NULL,     -- owner | admin | editor | viewer
    invited_by  BIGINT,
    joined_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (space_id, user_id)
);
CREATE INDEX cloud_space_members_user ON cloud_space_members (user_id);
```

- 每个空间至少保留一名 `owner`；转让所有权通过单独接口完成；
- 删除成员是硬删除成员行，同时写审计日志；
- 第三轮角色为空间级统一权限，不做文件夹级 ACL。

#### 4.1.5 空间邀请 `cloud_space_invites`

```sql
CREATE TABLE cloud_space_invites (
    invite_id   UUID PRIMARY KEY,
    space_id    UUID NOT NULL REFERENCES cloud_spaces(space_id) ON DELETE CASCADE,
    token_hash  TEXT NOT NULL UNIQUE,
    role        TEXT NOT NULL,       -- admin | editor | viewer
    created_by  BIGINT NOT NULL,
    expires_at  TIMESTAMPTZ NOT NULL,
    max_uses    INT,
    used_count  INT NOT NULL DEFAULT 0,
    revoked_at  TIMESTAMPTZ,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX cloud_space_invites_space ON cloud_space_invites (space_id);
```

- 第三轮邀请形态为「邀请链接 / 邀请码」：管理员生成链接发给同事，对方在 Markd 登录后打开链接接受；
- 邀请链接同样只存 token 哈希，默认 7 天有效，可设使用次数与角色；
- 邮件邀请、手机号邀请作为后续扩展，不阻塞第三轮。

#### 4.1.6 文件表扩展 `cloud_files` 与唯一索引调整

```sql
ALTER TABLE cloud_files
    ADD COLUMN space_id   UUID REFERENCES cloud_spaces(space_id),
    ADD COLUMN created_by BIGINT;

-- 原唯一索引只覆盖个人文件；空间文件按 space_id 唯一。
DROP INDEX IF EXISTS cloud_files_active_path;
CREATE UNIQUE INDEX cloud_files_active_personal_path
    ON cloud_files (user_id, path, name)
    WHERE deleted_at IS NULL AND space_id IS NULL;
CREATE UNIQUE INDEX cloud_files_active_space_path
    ON cloud_files (space_id, path, name)
    WHERE deleted_at IS NULL AND space_id IS NOT NULL;
CREATE INDEX cloud_files_space_updated
    ON cloud_files (space_id, updated_at DESC)
    WHERE deleted_at IS NULL AND space_id IS NOT NULL;
```

兼容性说明：

- 个人文件保持 `space_id IS NULL`，原有行为完全不变；
- 空间文件 `user_id` 记录空间所有者（用于配额归属与旧查询兼容），`created_by` 记录实际创建者，`space_id` 标识归属空间；
- 现有查询需统一加作用域条件：个人文件 `space_id IS NULL AND user_id = :uid`，空间文件 `space_id = :sid` 且已通过成员权限校验；
- 空间内上传、版本、删除、恢复都复用 `cloud_file_versions` 与 `cloud_changes`。`cloud_changes` 增加：

```sql
ALTER TABLE cloud_changes ADD COLUMN space_id UUID;
CREATE INDEX cloud_changes_space_seq ON cloud_changes (space_id, seq) WHERE space_id IS NOT NULL;
```

#### 4.1.7 审计日志 `cloud_audit_logs`

```sql
CREATE TABLE cloud_audit_logs (
    id            BIGSERIAL PRIMARY KEY,
    actor_user_id BIGINT NOT NULL,
    space_id      UUID,
    action        TEXT NOT NULL,
    target_type   TEXT NOT NULL,     -- file | folder | share | space | member | invite | trash
    target_id     TEXT NOT NULL,
    metadata      JSONB NOT NULL DEFAULT '{}'::jsonb,
    ip_hash       TEXT,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX cloud_audit_logs_actor_time ON cloud_audit_logs (actor_user_id, created_at DESC);
CREATE INDEX cloud_audit_logs_space_time ON cloud_audit_logs (space_id, created_at DESC) WHERE space_id IS NOT NULL;
```

审计覆盖动作：

| 类别 | action |
| --- | --- |
| 分享 | `share.create`、`share.update`、`share.revoke`、`share.access_denied` |
| 空间 | `space.create`、`space.update`、`space.delete`、`space.transfer_owner` |
| 成员 | `member.invite`、`member.join`、`member.role_change`、`member.remove`、`member.leave` |
| 文件 | `file.delete`、`file.restore`、`file.purge`、`file.move`、`file.rename` |
| 设备 | `device.register`、`device.revoke`（若已有设备接口则复用事件） |

### 4.2 客户端 SQLite `index.db`

沿用现有 `~/.markd/cloud/index.db`，通过 `meta.schema_version` 顺序迁移；迁移前备份 `index.db.bak.<version>`，最多保留 2 份。

#### 4.2.1 传输任务表 `cloud_transfer_tasks`

```sql
CREATE TABLE cloud_transfer_tasks (
    task_id       TEXT PRIMARY KEY,          -- UUID
    provider_id   TEXT NOT NULL,
    kind          TEXT NOT NULL,             -- upload | download | move | copy | delete | restore | diff
    state         TEXT NOT NULL,             -- queued | running | paused | succeeded | failed | cancelled
    file_id       TEXT,
    file_name     TEXT NOT NULL DEFAULT '',
    src           TEXT NOT NULL DEFAULT '',
    dst           TEXT NOT NULL DEFAULT '',
    total_bytes   INTEGER NOT NULL DEFAULT 0,
    done_bytes    INTEGER NOT NULL DEFAULT 0,
    chunk_size    INTEGER NOT NULL DEFAULT 0,
    uploaded_parts TEXT NOT NULL DEFAULT '[]', -- JSON: [{part, etag, size}]
    upload_id     TEXT,
    retry_count   INTEGER NOT NULL DEFAULT 0,
    last_error    TEXT,
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
);
CREATE INDEX cloud_transfer_tasks_state ON cloud_transfer_tasks (state, updated_at);
```

#### 4.2.2 统一状态表

```sql
CREATE TABLE cloud_trash_meta (
    provider_id  TEXT NOT NULL,
    file_id      TEXT NOT NULL,
    entry_json   TEXT NOT NULL,
    deleted_at   INTEGER NOT NULL,
    expires_at   INTEGER NOT NULL,
    PRIMARY KEY (provider_id, file_id)
);

CREATE TABLE cloud_conflicts (
    conflict_id  TEXT PRIMARY KEY,
    provider_id  TEXT NOT NULL,
    file_id      TEXT NOT NULL,
    record_json  TEXT NOT NULL,
    resolved     INTEGER NOT NULL DEFAULT 0,
    created_at   INTEGER NOT NULL
);

CREATE TABLE cloud_favorites (
    provider_id  TEXT NOT NULL,
    file_id      TEXT NOT NULL,
    created_at   INTEGER NOT NULL,
    PRIMARY KEY (provider_id, file_id)
);

CREATE TABLE cloud_recent (
    provider_id  TEXT NOT NULL,
    file_id      TEXT NOT NULL,
    opened_at    INTEGER NOT NULL,
    PRIMARY KEY (provider_id, file_id)
);
```

兼容迁移：

- 首次升级把 `favorites.json`、`recent.json` 导入对应表；之后以 SQLite 为主，JSON 文件保留只读备份；
- 回收站文件快照仍在 `~/.markd/cloud/trash/`，`cloud_trash_meta` 只做快速索引，目录内容缺失时从快照重建；
- `CloudUiState` 仍保留内存态用于渲染，启动时从 SQLite 加载。

#### 4.2.3 全文搜索 `cloud_search_fts`

```sql
CREATE VIRTUAL TABLE cloud_search_fts USING fts5(
    file_id UNINDEXED,
    provider_id UNINDEXED,
    name,
    path,
    body,
    tokenize = 'trigram'
);

CREATE TABLE cloud_search_meta (
    provider_id  TEXT PRIMARY KEY,
    indexed_files INTEGER NOT NULL DEFAULT 0,
    indexed_bytes INTEGER NOT NULL DEFAULT 0,
    last_indexed_at INTEGER NOT NULL DEFAULT 0,
    body_enabled INTEGER NOT NULL DEFAULT 1
);
```

- `name / path` 支持子串匹配，`body` 存 Markdown 去语法后的纯文本（保留标题、段落、列表文本；代码块可选只保留语言与首行注释，避免体积膨胀）；
- 单文件正文上限 1 MiB，超出部分截断并记录；二进制文件只索引文件名与路径；
- 增量更新：本地保存、上传完成、下载完成、重命名、移动、删除时同步更新索引；删除时从 FTS 移除；
- 首次启用后台批量建立索引，UI 显示「正在建立全文索引 n / m」，可暂停；未完成前搜索自动退回当前已有的文件名 / 路径过滤；
- 默认只索引当前已启用的云盘，关闭全文搜索时不写入正文、不占索引空间。

---

## 5. 权限模型

### 5.1 空间角色矩阵

| 动作 | owner | admin | editor | viewer | 非成员 | 未登录 |
| --- | :---: | :---: | :---: | :---: | :---: | :---: |
| 查看 / 列出空间 | ✅ | ✅ | ✅ | ✅ | ❌ | — |
| 读取 / 下载文件 | ✅ | ✅ | ✅ | ✅ | ❌ | 仅公开分享链接 |
| 新建 / 上传 / 覆盖 | ✅ | ✅ | ✅ | ❌ | ❌ | — |
| 移动 / 重命名 | ✅ | ✅ | ✅ | ❌ | ❌ | — |
| 删除到回收站 / 恢复 | ✅ | ✅ | ✅ | ❌ | ❌ | — |
| 彻底删除 / 清空回收站 | ✅ | ✅ | ❌ | ❌ | ❌ | — |
| 查看历史版本 / 对比 | ✅ | ✅ | ✅ | ✅ | ❌ | — |
| 创建 / 撤销空间内分享 | ✅ | ✅ | ✅ | ❌ | ❌ | — |
| 邀请成员 / 调整角色 | ✅ | ✅（不含 owner / admin 变更） | ❌ | ❌ | ❌ | — |
| 移除成员 | ✅ | ✅（不含 owner / admin） | ❌ | ❌ | ❌ | — |
| 修改空间信息 | ✅ | ✅ | ❌ | ❌ | ❌ | — |
| 删除空间 / 转让所有权 | ✅ | ❌ | ❌ | ❌ | ❌ | — |

补充规则：

- **不可越权授予**：`admin` 不能把成员提升为 `owner/admin`，不能移除 `owner`；`owner` 至少保留一人；
- **空间所有者离开**：必须先把所有权转让给另一名成员，否则只能先删除空间；
- **备份云盘**：团队空间仅支持官方云盘；备份镜像仍以只读副本形式存在，只读不可操作；
- **公开分享**：仅 `read`，不区分角色，只能访问分享目标；`edit` 权限本轮不开放。

### 5.2 权限判定顺序

```text
resolve_scope(request):
  1. 解析访问者身份 actor（登录 session / access token；公开链接为 anonymous + share_token）
  2. 若为公开分享访问：走 share 专用校验（token 哈希、revoked_at、expires_at、密码 session、下载次数）
  3. 若为个人作用域：要求 file.user_id == actor.user_id
  4. 若为空间作用域：要求 cloud_space_members(space_id, actor.user_id) 存在且角色允许该 action
  5. 若为备份云盘：要求当前视图为只读且 action 属于只读集合
  6. 全部失败返回统一错误码，不泄露资源是否存在（避免枚举）
```

统一错误码：

| 错误码 | 含义 | HTTP |
| --- | --- | --- |
| `cloud.unauthorized` | 未登录 / 会话失效 | 401 |
| `cloud.forbidden` | 非成员或角色权限不足 | 403 |
| `cloud.not_found` | 文件 / 空间不存在或不可见 | 404 |
| `share.password_required` | 需要输入提取码 | 401（带 challenge） |
| `share.invalid_password` | 提取码错误（限流） | 403 |
| `share.expired` | 分享已过期 | 410 |
| `share.revoked` | 分享已撤销 | 410 |
| `share.download_limit_reached` | 下载次数用尽 | 410 |
| `share.download_disabled` | 分享禁止下载 | 403 |
| `space.quota_exceeded` | 团队空间配额不足 | 409 |

---

## 6. 后端接口设计

### 6.1 分享管理（需登录，前缀 `/api/v1/cloud`）

| 方法 & 路径 | 作用 | 请求 / 返回要点 |
| --- | --- | --- |
| `POST /shares` | 创建分享链接 | body `{file_id, scope_kind, space_id?, password?, expires_in_seconds?, allow_download?, max_downloads?}`；只返回一次 `token` 与 `url`；密码为空表示无密码 |
| `GET /shares?file_id=&space_id=` | 某个文件 / 空间的分享列表 | 返回 `share_id, url, has_password, expires_at, allow_download, max_downloads, download_count, view_count, revoked_at, created_at`；不返回 token 与密码哈希 |
| `GET /shares/mine` | 我创建的全部分享 | 支持按空间、状态（有效 / 已过期 / 已撤销）过滤 |
| `PATCH /shares/{share_id}` | 修改分享设置 | 可修改密码（传空清除）、有效期、下载开关、下载上限；修改密码后旧密码 session 全部失效 |
| `POST /shares/{share_id}/revoke` | 撤销分享 | 立即生效；幂等 |
| `DELETE /shares/{share_id}` | 删除记录 | 仅对已撤销或已过期记录；仅清理记录与日志 |

### 6.2 公开分享访问（无需登录，前缀 `/api/v1/share/{token}`）

| 方法 & 路径 | 作用 | 要点 |
| --- | --- | --- |
| `GET /api/v1/share/{token}` | 获取分享基本信息 | 返回 `kind(file/folder), name, size, updated_at, has_password, expires_at, allow_download`；不返回内部 `file_id` 以外的目录信息 |
| `POST /api/v1/share/{token}/unlock` | 校验提取码 | body `{password}`；成功后下发短时 `share_session`（HttpOnly、Secure、SameSite=Lax，10 分钟） |
| `GET /api/v1/share/{token}/content` | 文件预览内容 | 文本 / Markdown 返回清洗后的 HTML 或纯文本；图片返回受限大小的二进制；范围受 token 作用域约束 |
| `GET /api/v1/share/{token}/download` | 下载文件 | 校验 `allow_download`、`max_downloads`；文件流式返回，不落 CDN 公共缓存 |
| `GET /api/v1/share/{token}/list?path=` | 文件夹分享列表 | `path` 必须位于被分享根目录内；规范化后校验，拒绝 `..`、绝对路径、符号链接 |
| `GET /api/v1/share/{token}/file?path=` | 文件夹内单文件预览 / 下载 | 同上，路径相对分享根目录 |

### 6.3 公共预览页

- `GET /s/{token}`：返回分享预览 HTML 页面；
- 页面元素：
  - 顶部：文件名、大小、更新时间、过期提示；
  - 主体：Markdown 安全渲染（标题 / 列表 / 表格 / 代码高亮 / 图片）；图片文件直接展示；文本文件以 `<pre>` 展示；文件夹展示列表 + 面包屑（相对路径）；
  - 底部：下载按钮（若允许）、「由 Markd 分享」；
- 安全响应头：

```http
Content-Security-Policy: default-src 'none'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'
X-Content-Type-Options: nosniff
X-Frame-Options: DENY
Referrer-Policy: no-referrer
Cache-Control: no-store, private
```

- Markdown 渲染前去除 `<script>`、`<style>`、`<iframe>`、`<object>`、事件属性、`javascript:` 链接；外链图片默认转为占位链接（不自动加载第三方资源，防止隐私泄漏）；
- 所有用户文本都做 HTML 转义；分享页不加载用户自定义 CSS / JS。

### 6.4 团队空间接口（需登录，前缀 `/api/v1/spaces`）

| 方法 & 路径 | 作用 | 权限 |
| --- | --- | --- |
| `POST /spaces` | 创建空间 | 任意登录用户；创建者为 owner |
| `GET /spaces` | 我加入的空间列表 | 成员；返回角色、成员数、占用、创建时间 |
| `GET /spaces/{id}` | 空间详情 | 成员 |
| `PATCH /spaces/{id}` | 修改名称 / 描述 / 图标 | owner / admin |
| `DELETE /spaces/{id}` | 删除空间（软删，进入 30 天保留期） | owner |
| `POST /spaces/{id}/transfer-owner` | 转让所有权 | owner |
| `GET /spaces/{id}/members` | 成员列表 | 成员 |
| `POST /spaces/{id}/invites` | 生成邀请链接 | owner / admin |
| `GET /spaces/{id}/invites` | 查看有效邀请 | owner / admin |
| `DELETE /spaces/{id}/invites/{invite_id}` | 撤销邀请 | owner / admin |
| `POST /invites/{token}/accept` | 接受邀请加入空间 | 登录用户；校验过期、次数、是否已是成员 |
| `PATCH /spaces/{id}/members/{user_id}` | 修改成员角色 | owner / admin（受矩阵限制） |
| `DELETE /spaces/{id}/members/{user_id}` | 移除成员 | owner / admin（受矩阵限制） |
| `POST /spaces/{id}/leave` | 主动退出空间 | 非 owner；owner 需先转让 |

空间内文件接口复用现有文件接口语义，路径前缀：

- `/api/v1/cloud/spaces/{space_id}/files`（列表、新建、上传、重命名、移动、删除、回收站、恢复、版本、下载）；
- 为减少客户端重复代码，内部复用个人文件 handler，作用域通过 `Scope::Space(space_id)` 注入；
- 响应补充 `space_id`、`created_by`、`updated_by_name` 字段，便于列表显示操作者。

### 6.5 管理端接口（`markd-backoffice` 使用，前缀 `/api/v1/admin`）

| 方法 & 路径 | 作用 |
| --- | --- |
| `GET /admin/cloud/shares` | 分页查询分享链接（按用户、状态、创建时间） |
| `POST /admin/cloud/shares/{share_id}/revoke` | 管理员强制撤销 |
| `GET /admin/cloud/shares/{share_id}/logs` | 查看分享访问日志 |
| `GET /admin/cloud/spaces` | 查询团队空间概览 |
| `GET /admin/cloud/audit-logs` | 按用户 / 空间 / 动作 / 时间查询审计日志 |

---

## 7. 客户端设计

### 7.1 `markd-core-cloud` 新增模块

```text
crates/markd-core-cloud/src/
├── share.rs          # ShareLink / CreateShareRequest / ShareError / 分享能力判断
├── team.rs           # Space / SpaceMember / SpaceRole / InviteLink 模型与请求封装
├── transfer_queue.rs # TransferTask / TransferScheduler / 持久化队列 / 分片续传
├── search_index.rs   # FTS5 建索引 / 增量更新 / 搜索查询与高亮片段
└── index.rs          # 扩展 schema 迁移（v2）：新表、JSON 迁移、旧版本兼容
```

`CloudBackend` / `Caps` 扩展：

```rust
pub struct Caps {
    // ...现有字段
    /// 是否支持 Markd 外链分享（官方云盘 true；自定义云盘 false）。
    pub shares: bool,
    /// 是否支持团队空间（官方云盘 true；自定义云盘 false）。
    pub spaces: bool,
    /// 上传是否支持分片与断点续传。
    pub resumable_upload: bool,
}
```

`CloudRequest` / `CloudEvent` 扩展（不破坏已有事件）：

- `CloudRequest::CreateShare / UpdateShare / RevokeShare / ListShares`
- `CloudRequest::ListSpaces / CreateSpace / UpdateSpace / DeleteSpace / ListMembers / UpdateMemberRole / RemoveMember / ListInvites / CreateInvite / RevokeInvite / AcceptInvite`
- `CloudEvent::SharesLoaded / ShareCreated / ShareUpdated / ShareRevoked`
- `CloudEvent::SpacesLoaded / SpaceUpdated / MembersLoaded / InvitesLoaded`

### 7.2 分享入口与弹窗

入口：

- 文件 / 文件夹右键菜单增加「分享…」；
- 云盘主页顶部「分享管理」入口（列出我创建的全部分享）；
- 历史版本 / 预览弹窗不提供分享（分享对象是当前 head）；
- 自定义云盘右键「分享…」置灰，悬停提示「当前云盘类型不支持分享链接，请切换到官方云盘」。

分享弹窗结构（贴合现有轻弹窗风格，不新增大模态）：

1. 顶部：目标文件名 / 文件夹名 + 路径；
2. 创建表单：
   - 分享链接（只读）；
   - 有效期：7 天 / 30 天 / 永久（默认 7 天）；
   - 提取码开关 + 4 位数字或自定义 6 位字符（默认关闭）；
   - 允许下载开关（默认开启）；
   - 下载次数上限（可选，留空不限）；
   - 「创建链接」按钮；
3. 已创建链接列表：状态标签（有效 / 已过期 / 已撤销）、访问次数、下载次数、到期时间、复制、编辑、撤销；
4. 底部提示：撤销后链接立即失效，已下载内容无法收回。

列表 / 网格卡片显示分享角标（小链条图标），便于识别已分享文件。

### 7.3 团队空间界面

- 侧栏「团队空间」从占位改为真实列表：
  - 展开显示「创建团队空间」与已加入空间列表；
  - 每个空间显示图标、名称、成员数，当前空间高亮；
  - 空间内可折叠显示文件夹树（复用现有目录树组件）。
- 进入团队空间后，云盘主页复用现有布局，头部显示空间名与角色胶囊（owner / admin / editor / viewer）；
- 空间工具条增加「成员管理」按钮：
  - 成员列表（头像、名称、角色下拉、移除）；
  - 「邀请成员」：生成邀请链接（选角色、有效期、使用次数），复制链接；
  - 「邀请记录」：查看 / 撤销；
  - 非管理员只读查看成员列表，不显示操作按钮；
- 只读角色（viewer）：隐藏上传、新建文件夹、删除、移动、重命名、分享按钮；列表只显示下载、预览、复制链接（若允许）；
- 空间文件列表显示「创建者 / 最后修改者」列（可折叠，默认显示在详情弹窗）。

### 7.4 传输队列与调度器

#### 7.4.1 状态机

```text
queued ──► running ──► succeeded
  ▲           │  │
  │           │  ├──► failed ──(重试)──► queued
  │           │  └──► cancelled
  │           ├──(暂停)──► paused ──(继续)──► queued
  └───────────┘
```

#### 7.4.2 调度规则

- 默认并发：上传 2、下载 2，可在设置中调整（1–5）；同步任务与手动传输共享配额，同步优先；
- 每个任务一个 `task_id`，进度事件节流到每任务最多 4 次 / 秒，避免重绘风暴；
- 分片上传：官方云盘 / S3 支持 `resumable_upload`，分片大小 8 MiB（可配置 5–32 MiB）；每片完成后记录 `uploaded_parts`；
- 暂停：仅停止后续分片 / 流读取，已上传分片保留在服务端会话中；
- 取消：删除服务端未完成会话与本地临时文件；
- 重试：指数退避（1s / 2s / 4s / 8s），最多 5 次；`401/403/404` 等永久错误不自动重试；
- 校验失败：完成后校验 `size + sha256`，失败不覆盖云端目标，任务标记失败并提供「重新上传」；
- 应用重启：启动时把 `running` 重置为 `queued`（或 `paused` 若之前被用户暂停），恢复未完成任务；
- 不支持分片的后端（部分 WebDAV / SFTP）：退化为整文件重传，并在任务详情中提示「该云盘不支持断点续传」。

### 7.5 全文搜索体验

- 搜索框增加范围切换：`名称 / 路径`（默认）与 `名称 / 路径 + 正文`；
- 正文模式结果展示命中片段（前后各 24 字高亮），点击打开文件并定位到首个命中行附近；
- 索引进度显示在搜索面板底部，可暂停 / 重建；
- 设置页「云盘 → 搜索」提供「开启 Markdown 正文搜索」开关，默认关闭（保护隐私与磁盘空间）；
- 搜索范围跟随当前作用域：个人云盘 / 团队空间分别检索，不跨空间泄漏。

### 7.6 大目录虚拟滚动

- 列表视图：改为 `ScrollArea::show_rows` 按固定行高 `D_ROW_H` 只渲染可视区行；
- 网格视图：按可用宽度计算列数 `cols`，行高固定 `D_CARD_H + gap`，按行区间渲染；
- 表头、批量操作条、底栏保持固定，不参与虚拟列表；
- 数据源仍然是内存 `Vec<CloudFileMeta>`（10,000 行约几 MB），过滤 / 排序仍在前端完成，渲染只处理可视区；
- 拖拽命中与右键菜单仍按可视行交互，跨行拖拽滚动由现有自动滚动逻辑接管；
- 目标：10,000 文件首屏 100ms 内出现，滚动 ≥ 50 FPS。

---

## 8. 安全设计

### 8.1 分享链接安全

- token：32 字节 `CSPRNG` → base64url（43 字符），不可枚举、不可猜测；
- 数据库只存 `SHA-256(token)`；日志、埋点、错误响应绝不打印明文 token；
- 防暴力破解：同一 token + IP 每分钟最多 10 次失败尝试，超限返回 429 并延迟；
- 密码：Argon2id（memory 64 MiB、iterations 3、parallelism 1），校验走恒定时间比较；
- 修改密码 / 撤销 / 过期后，已签发的 `share_session` 通过 `session_version` 或服务端记录失效；
- 下载：`Content-Disposition: attachment` 强制下载，文件名做头注入过滤；不暴露对象存储真实 URL（使用服务端流式代理或短时签名且保留鉴权）；
- 路径穿越：文件夹分享请求的 `path` 做规范化，解析后的逻辑路径必须 `starts_with(share_root)`，拒绝 `..`、绝对路径、控制字符，防止逃逸到其他目录；
- 频率限制：公开接口按 IP + token 限流（元信息 60 次/分、内容 / 下载 30 次/分），由网关 / 中间件统一处理；
- 分享对象删除后：列表与下载返回 410 或 404，不泄露内部状态；备份盘不参与分享。

### 8.2 团队空间安全

- 成员变更、角色调整全部校验操作者角色与目标角色，防越权；
- 邀请 token 与分享 token 同样只存哈希，一次性 / 次数限制 / 过期 / 可撤销；
- 接受邀请必须登录，且不自动创建账号；邀请链接被非目标用户获得时仍需登录，按 token 有效性与次数决定是否加入（默认不绑定邮箱，若需绑定在 P1 增加邮箱验证）；
- 空间删除为软删，30 天后清理；期间 owner 可恢复；
- 审计日志记录操作者、目标、时间和必要元数据，不记录文件正文与密码；
- 管理端只有具备运维权限的角色可查询审计与强制撤销分享。

### 8.3 内容安全

- Markdown 预览 HTML 清洗白名单：`h1`–`h6`、`p`、`ul/ol/li`、`blockquote`、`pre/code`、`table/thead/tbody/tr/th/td`、`a`（仅 http/https）、`img`（仅同源或 data:image）、`strong/em/del`；
- 禁止行内事件属性、`style` 中的 `url()` 与 `expression()`、`iframe`、`object`、`embed`、`form`；
- 文本 / 二进制预览限制大小：文本 1 MiB、图片 20 MiB，超出提示下载查看；
- 文件名展示 HTML 转义，避免反射型 XSS。

---

## 9. 实施里程碑

> 工作量为粗略估算，按单人开发估算；后端、客户端可并行但接口契约先冻结。

### 阶段一：基础设施与状态迁移（R3-M1，3–4 天）

- `index.db` schema v2 迁移：传输任务、冲突、收藏、最近访问、回收站索引表；
- 旧 JSON 数据迁移与回滚保护；
- 传输队列数据结构与调度器骨架；
- 搜索结果数据结构与 FTS5 表创建。

### 阶段二：真实传输队列（R3-M2，4–5 天）

- 上传 / 下载任务入队、并发控制、进度事件节流；
- 暂停 / 继续 / 取消 / 重试；
- 官方云盘与 S3 分片上传、断点续传、hash 校验；
- 重启恢复未完成任务；
- UI 任务详情（速率、剩余时间、分片进度、失败原因）。

### 阶段三：搜索与性能底座（R3-M3，4–5 天）

- Markdown 正文提取与 FTS5 增量索引；
- 搜索范围切换、命中片段高亮、索引重建 / 暂停；
- 列表 / 网格虚拟滚动；
- 10,000 文件性能压测与回归。

### 阶段四：官方后端分享能力（R3-M4，4–5 天）

- `cloud_share_links`、`cloud_share_access_logs` 表与迁移；
- 分享管理 API、公开访问 API；
- 公共预览页（Markdown 安全渲染、图片、文本、文件夹）；
- 安全头、限流、防枚举、token 哈希与密码哈希；
- 公开页端到端测试。

### 阶段五：客户端分享体验（R3-M5，3–4 天）

- `markd-core-cloud::share` 模型与请求；
- 右键「分享…」、分享弹窗、分享管理列表；
- 分享角标、过期 / 撤销状态、复制链接；
- 自定义云盘能力降级提示。

### 阶段六：团队空间后端（R3-M6，5–6 天）

- `cloud_spaces`、`cloud_space_members`、`cloud_space_invites`、`cloud_files` 扩展与索引调整；
- 空间 CRUD、成员与邀请 API；
- 空间文件接口复用现有文件服务并加权限判定；
- 审计日志接入。

### 阶段七：客户端团队空间（R3-M7，4–5 天）

- 侧栏团队空间列表、创建空间；
- 空间主页复用现有云盘页面、角色只读态；
- 成员管理弹窗、邀请链接生成 / 复制 / 撤销；
- 邀请链接接受流程；
- 空间文件创建者 / 修改者显示。

### 阶段八：管理端与收尾（R3-M8，3–4 天）

- `markd-backoffice` 新增分享治理、空间概览、审计日志页面；
- 端到端测试、安全测试、性能测试；
- 文档更新（`CLOUD_SYNC.md`、`CLOUD_PROVIDERS.md`、用户手册）。

---

## 10. 测试方案

### 10.1 后端单元 / 集成测试

- 分享 token：生成长度与熵、数据库只存哈希、创建仅返回一次；
- 密码校验：正确 / 错误 / 限流 / 修改密码后旧 session 失效；
- 分享状态：过期、撤销、下载次数用尽、禁止下载、文件被删除；
- 路径穿越：`../`、绝对路径、编码绕过、符号链接（文件夹分享）；
- 文件夹分享只可访问子树，不可访问兄弟目录；
- 权限矩阵全组合（5 种角色 × 14 个动作）；
- 空间唯一索引：个人 / 空间同路径互不冲突；
- 邀请链接：过期、次数用尽、撤销、重复加入；
- 审计日志：关键动作均落库且不含正文 / 密码明文；
- 限流：429 返回与窗口恢复。

### 10.2 客户端测试

- `markd-core-cloud`：
  - schema v1 → v2 迁移幂等、断点恢复；
  - 传输队列：暂停 / 继续 / 取消 / 失败重试 / 重启恢复；
  - 分片上传：模拟部分分片成功后恢复，不重复上传已完成分片；
  - FTS5：建索引、增量更新、删除清理、查询高亮片段、超过 1 MiB 截断；
- `markd-ui-cloud`：
  - 分享弹窗各状态渲染与按钮命中；
  - 分享管理列表空态 / 有效 / 过期 / 已撤销；
  - 团队空间只读角色下按钮隐藏；
  - 成员管理弹窗角色下拉与操作按钮权限；
  - 虚拟列表 10,000 行滚动不 panic、选中与滚动位置保持；
  - 全文搜索进度条与结果片段展示。

### 10.3 端到端 / 性能指标

| 场景 | 目标 |
| --- | --- |
| 10,000 文件列表首屏 | 100ms 内出现首批行 |
| 列表 / 网格滚动 | 平均 ≥ 50 FPS |
| 全文搜索（10,000 文件） | 输入防抖后 200ms 内返回首批结果 |
| 1 GB 文件上传暂停 / 恢复 | 不重复上传已完成分片（官方 / S3） |
| 100 个文件批量入队 | 100ms 内队列可见 |
| 分享页首屏（1 MB Markdown） | 500ms 内返回安全 HTML |
| 公开分享接口异常尝试 | 超限后 429，不泄露资源是否存在 |

---

## 11. 风险与应对

| 风险 | 影响 | 应对 |
| --- | --- | --- |
| 公开分享页被 XSS / 枚举 / 爬取 | 文件泄露或安全事件 | 严格 HTML 清洗 + CSP + 限流 + token 高熵 + 不暴露内部路径 |
| 团队空间与个人文件权限判定遗漏 | 越权读写 | 统一 `resolve_scope` + 权限矩阵单测覆盖 + 后端强制校验 |
| `cloud_files` 索引调整影响存量个人云盘 | 上传报唯一冲突 | 分作用域部分唯一索引 + 灰度和回滚脚本 + 集成测试 |
| 传输队列改造影响既有同步 worker | 重复上传 / 竞态 | 同步提交队列任务并等待结果，文件写入单出入口 |
| FTS5 正文索引占用磁盘 / 隐私顾虑 | 用户不满意 | 默认关闭、可清理、单文件上限 1 MiB、只索引已启用云盘 |
| 虚拟滚动重构引入点击 / 拖拽回归 | 交互异常 | 保留原有 hit 测试，补 10,000 行滚动与拖拽测试 |
| 自定义云盘无法分享导致预期落差 | 用户困惑 | 能力声明 + 明确提示 + 文档说明仅官方云盘支持 |
| 邀请链接被转发 | 非预期成员加入 | 默认 7 天 + 次数限制 + 可撤销；P1 增加邮箱绑定 |

---

## 12. 需要确认的事项

1. **团队空间配额归属**：默认按「空间所有者个人配额」计费，还是为每个团队空间单独分配配额池？建议第三轮先按所有者配额，后续接会员权益再扩展。
2. **团队空间是否支持自定义云盘**：当前设计仅官方云盘支持，避免在 SFTP / WebDAV 上实现权限与分享代理；是否接受？
3. **外链分享是否只读**：第三轮仅提供只读 `read`，不开放公开编辑；表结构预留 `edit`，是否接受？
4. **分享密码默认策略**：默认不设密码、用户可手动开启；还是默认开启随机 4 位提取码？建议默认关闭、创建时可一键开启。
5. **审计日志保留时长**：建议 180 天（访问日志 90 天），是否需要按会员等级延长？
6. **全文搜索默认状态**：默认关闭、用户主动开启；还是官方云盘默认开启？建议默认关闭并在搜索面板引导开启。
7. **传输并发默认值**：默认同时上传 2、下载 2，是否提供设置项调整到 1–5？
8. **管理端权限**：分享强制撤销、审计查询是否需要单独的运维角色，避免普通管理员越权查看用户文件元数据？

---

## 13. 总体验收清单

### 13.1 分享

- [ ] 个人文件 / 文件夹可创建分享链接，返回的链接未登录浏览器可打开；
- [ ] 提取码、有效期、下载开关、下载次数上限均生效；
- [ ] 撤销、过期、删除原文件后链接不可访问，并返回明确状态；
- [ ] 分享管理可查看访问 / 下载次数、复制链接、修改设置、撤销；
- [ ] 文件夹分享只能访问目标子树，路径穿越被拒绝；
- [ ] 分享页无脚本执行风险，敏感操作 / 访问日志可查；
- [ ] 自定义云盘入口显示不支持提示，不产生不可用链接。

### 13.2 团队空间

- [ ] 可创建空间、生成邀请链接、接受邀请加入；
- [ ] 五种角色权限矩阵全部生效，越权操作被服务端拒绝；
- [ ] 空间内文件的上传、下载、移动、重命名、删除、回收站、历史版本、搜索全部可用；
- [ ] 个人文件与空间文件同路径不冲突，个人云盘行为无回归；
- [ ] owner 至少一人、转让所有权、退出空间流程完整；
- [ ] 侧栏「团队空间」显示空间列表，切换后主页正确进入空间；
- [ ] viewer 只读、editor 可编辑、admin 可管理成员，UI 与后端一致；
- [ ] 敏感操作写入审计日志，管理端可查询。

### 13.3 基础补强

- [ ] 传输任务重启后保留，可暂停 / 继续 / 取消 / 重试；
- [ ] 官方 / S3 大文件分片上传支持断点续传并通过 hash 校验；
- [ ] 全文搜索可开关、可重建索引、命中片段高亮、增量更新正确；
- [ ] 10,000 文件下列表 / 网格虚拟滚动流畅、点击 / 右键 / 拖拽无回归；
- [ ] 收藏、最近访问、冲突、回收站索引迁移后数据不丢失。

---

## 14. 后续演进（第四轮候选）

第三轮完成后，可继续评估：

- 分享链接的在线编辑与多人协作（CRDT / OT）；
- 文件夹级自定义 ACL（按用户 / 群组授权、继承与覆盖规则）；
- 评论、批注、@ 提醒与变更订阅；
- 邮箱 / 企业微信 / 飞书邀请，SSO / OAuth 登录；
- 客户端文件系统虚拟挂载与离线访问；
- 云盘数据去重（内容哈希引用计数）、版本保留策略与冷归档；
- 官方对象存储 CDN 加速与全球边缘节点。
