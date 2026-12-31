//! 云盘数据模型：文件元数据、变更、提供方配置、同步状态。

use serde::{Deserialize, Serialize};

use crate::error::{CloudError, Result};

/// 官方云盘的固定 provider id。
pub const OFFICIAL_PROVIDER_ID: &str = "official";
/// 云端文件在编辑器里打开时的格式限制提示。
pub const MARKDOWN_ONLY_OPEN_NOTICE: &str = "只支持Markdown格式的文件";
/// 官方云盘上传的格式限制提示；自定义云盘不限制格式（兼容数据备份等任意文件）。
pub const OFFICIAL_MARKDOWN_UPLOAD_NOTICE: &str = "Markd 官方云盘只支持上传 Markdown 格式的文件";
/// 文件名是否为 Markdown（`.md` / `.markdown`，不区分大小写）。
pub fn is_markdown_name(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.ends_with(".md") || l.ends_with(".markdown")
}
/// 自定义云盘默认目录名前缀（`<根>/<root_prefix>/users/<user_dir>/`）。
pub const DEFAULT_ROOT_PREFIX: &str = "Markd";
/// 用户云目录里的可见文档目录。
pub const NOTES_DIR: &str = "notes";
/// 用户云目录里的附件目录。
pub const ASSETS_DIR: &str = "assets";
/// 用户云目录里的引擎私有目录。
pub const META_DIR: &str = ".markd";

/// 逻辑路径里的目录/文件名合法性校验：禁止空名、`.`/`..`、路径分隔符、控制字符与过长名称。
pub fn validate_name(name: &str) -> Result<()> {
    if name.is_empty() {
        return Err(CloudError::InvalidPath("文件名为空".into()));
    }
    if name == "." || name == ".." {
        return Err(CloudError::InvalidPath(format!("非法文件名 {name}")));
    }
    if name.contains('/') || name.contains('\\') || name.contains('\0') {
        return Err(CloudError::InvalidPath(format!("文件名包含非法字符：{name}")));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(CloudError::InvalidPath("文件名包含控制字符".into()));
    }
    if name.trim() != name || name.trim().is_empty() {
        return Err(CloudError::InvalidPath("文件名首尾不能有空白".into()));
    }
    if name.len() > 255 {
        return Err(CloudError::InvalidPath("文件名过长".into()));
    }
    Ok(())
}

/// 把相对逻辑路径规范化成 `a/b/c` 形式（`""` 表示根）。拒绝 `..`、绝对路径、反斜杠与控制字符。
///
/// 允许大小写、中文与空格；把重复的 `/` 折叠；去掉首尾 `/`。
pub fn normalize_rel(rel: &str) -> Result<String> {
    let trimmed = rel.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == "/" {
        return Ok(String::new());
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') {
        return Err(CloudError::InvalidPath(format!("不允许绝对路径：{rel}")));
    }
    if trimmed.contains('\\') || trimmed.contains('\0') || trimmed.chars().any(|c| c.is_control()) {
        return Err(CloudError::InvalidPath(format!("路径包含非法字符：{rel}")));
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(CloudError::InvalidPath(format!("路径不允许包含 ..：{rel}")));
        }
        validate_name(seg)?;
        parts.push(seg);
    }
    Ok(parts.join("/"))
}

/// 拼接逻辑目录与文件名。
pub fn join_rel(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_string()
    } else {
        format!("{parent}/{name}")
    }
}

/// 把逻辑路径拆成 `(parent, name)`；根返回 `("", "")`。
pub fn split_rel(rel: &str) -> (String, String) {
    match rel.rsplit_once('/') {
        Some((p, n)) => (p.to_string(), n.to_string()),
        None => (String::new(), rel.to_string()),
    }
}

/// 父目录：`"a/b/c"` → `"a/b"`；顶层或根返回 `""`。
pub fn parent_rel(rel: &str) -> String {
    split_rel(rel).0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    File,
    Dir,
}

/// 云端文件元数据（`file_id` 稳定不变，重命名/移动只改 `parent/name`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudFileMeta {
    pub file_id: String,
    /// 逻辑父目录，根为 `""`。
    #[serde(default)]
    pub parent: String,
    pub name: String,
    #[serde(default)]
    pub size: u64,
    /// 原始字节的 SHA-256 hex；目录为空串。
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub rev: i64,
    #[serde(default)]
    pub updated_at_ms: i64,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub kind: FileKind,
}

impl CloudFileMeta {
    pub fn rel_path(&self) -> String {
        join_rel(&self.parent, &self.name)
    }

    pub fn is_dir(&self) -> bool {
        self.kind == FileKind::Dir
    }

    pub fn is_markdown(&self) -> bool {
        is_markdown_name(&self.name)
    }
}

impl Default for FileKind {
    fn default() -> Self {
        FileKind::File
    }
}

/// 云端文件的某个历史版本（供「历史版本」列表展示）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionEntry {
    pub rev: i64,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub updated_at_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Upsert,
    Delete,
    Move,
}

/// 一次远端变更（官方云盘来自 `/changes`；自定义云盘由 manifest 对比得出）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudChange {
    #[serde(default)]
    pub seq: i64,
    pub file_id: String,
    #[serde(default)]
    pub rev: i64,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub parent: String,
    #[serde(default)]
    pub name: String,
    pub kind: ChangeKind,
    #[serde(default)]
    pub updated_at_ms: i64,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub is_dir: bool,
}

/// 云盘提供方类型（serde 用 `kind` 区分）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProviderKind {
    /// Markd 官方云盘（走 markd-backend）。
    #[serde(rename = "official")]
    Official {
        #[serde(default)]
        base_url: String,
        #[serde(default)]
        root_prefix: String,
        #[serde(default)]
        user_dir: String,
    },
    /// 本地目录 / 已挂载的 NAS（SMB/NFS）。
    #[serde(rename = "local_dir")]
    LocalDir {
        root: String,
        #[serde(default = "default_root_prefix")]
        root_prefix: String,
        #[serde(default)]
        user_dir: String,
    },
    /// WebDAV（群晖 / 威联通 / Nextcloud / Alist…）。
    #[serde(rename = "webdav")]
    WebDav {
        endpoint: String,
        #[serde(default)]
        root: String,
        #[serde(default = "default_root_prefix")]
        root_prefix: String,
        #[serde(default)]
        user_dir: String,
        #[serde(default)]
        username: String,
    },
    /// S3 兼容对象存储（OSS / TOS / COS / MinIO / R2）。
    #[serde(rename = "s3")]
    S3 {
        endpoint: String,
        bucket: String,
        #[serde(default)]
        region: String,
        #[serde(default = "default_true")]
        path_style: bool,
        #[serde(default)]
        access_key_id: String,
        #[serde(default = "default_root_prefix")]
        root_prefix: String,
        #[serde(default)]
        user_dir: String,
    },
    /// SFTP（自有 Linux 服务器 / 开启 SSH 的 NAS）。
    #[serde(rename = "sftp")]
    Sftp {
        endpoint: String,
        #[serde(default = "default_ssh_port")]
        port: u16,
        #[serde(default)]
        root: String,
        #[serde(default = "default_root_prefix")]
        root_prefix: String,
        #[serde(default)]
        user_dir: String,
        #[serde(default)]
        username: String,
        #[serde(default)]
        private_key_path: Option<String>,
    },
}

fn default_root_prefix() -> String {
    DEFAULT_ROOT_PREFIX.to_string()
}

fn default_ssh_port() -> u16 {
    22
}

fn default_true() -> bool {
    true
}

/// 一个云盘配置（不含敏感凭证；凭证单独加密存 `providers.json.secrets`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub kind: ProviderKind,
    /// 可选的局域网地址（WebDAV/SFTP）：连接时优先尝试。
    #[serde(default)]
    pub lan_endpoint: Option<String>,
}

impl ProviderConfig {
    pub fn official() -> Self {
        Self {
            id: OFFICIAL_PROVIDER_ID.to_string(),
            name: "Markd 官方云盘".to_string(),
            kind: ProviderKind::Official {
                base_url: String::new(),
                root_prefix: String::new(),
                user_dir: String::new(),
            },
            lan_endpoint: None,
        }
    }

    pub fn is_official(&self) -> bool {
        matches!(self.kind, ProviderKind::Official { .. })
    }

    pub fn kind_tag(&self) -> &'static str {
        match self.kind {
            ProviderKind::Official { .. } => "official",
            ProviderKind::LocalDir { .. } => "local_dir",
            ProviderKind::WebDav { .. } => "webdav",
            ProviderKind::S3 { .. } => "s3",
            ProviderKind::Sftp { .. } => "sftp",
        }
    }

    /// 该云盘配置的根前缀与用户目录名（官方云盘无意义，返回空）。
    pub fn prefix_parts(&self) -> (String, String) {
        let (prefix, user_dir) = match &self.kind {
            ProviderKind::Official { .. } => return (String::new(), String::new()),
            ProviderKind::LocalDir {
                root_prefix, user_dir, ..
            }
            | ProviderKind::WebDav {
                root_prefix, user_dir, ..
            }
            | ProviderKind::S3 {
                root_prefix, user_dir, ..
            }
            | ProviderKind::Sftp {
                root_prefix, user_dir, ..
            } => (root_prefix.clone(), user_dir.clone()),
        };
        let prefix = if prefix.trim().is_empty() {
            DEFAULT_ROOT_PREFIX.to_string()
        } else {
            prefix.trim().trim_matches('/').to_string()
        };
        (prefix, user_dir.trim().trim_matches('/').to_string())
    }
}

/// 用户云目录的绑定信息（`.markd/workspace.json`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceInfo {
    pub workspace_id: String,
    #[serde(default)]
    pub account_id: String,
    /// 创建/绑定时的设备名。
    #[serde(default)]
    pub device_name: String,
    #[serde(default)]
    pub created_at_ms: i64,
    #[serde(default = "default_layout")]
    pub layout: u32,
}

fn default_layout() -> u32 {
    1
}

/// 云盘目录状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkspaceState {
    NotInitialized,
    Ready(WorkspaceInfo),
    OccupiedByOther { existing_account: String },
    Corrupted(String),
}

/// 冲突处理策略。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    /// 默认：保留两份，本地内容另存为冲突副本。
    #[default]
    ConflictCopy,
    /// 云端优先：本地修改备份到本地 trash 后丢弃，拉云端版本覆盖。
    CloudWins,
    /// 本地优先：用本地内容强制覆盖云端。
    LocalWins,
}

/// 设备信息。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub device_id: String,
    pub name: String,
    pub platform: String,
}

impl DeviceInfo {
    pub fn new(name: impl Into<String>, platform: impl Into<String>) -> Self {
        Self {
            device_id: uuid::Uuid::new_v4().to_string(),
            name: name.into(),
            platform: platform.into(),
        }
    }

    pub fn platform_default_name() -> &'static str {
        if cfg!(target_os = "macos") {
            "Mac"
        } else if cfg!(target_os = "windows") {
            "Windows"
        } else {
            "Linux"
        }
    }
}

/// 配额/用量。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quota {
    pub bytes_used: u64,
    #[serde(default)]
    pub file_count: u64,
    #[serde(default)]
    pub quota_bytes: Option<u64>,
}

/// 当前待同步状态（给 UI 的同步胶囊用）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncState {
    pub pending_uploads: usize,
    pub pending_downloads: usize,
    pub offline: bool,
}

impl SyncState {
    pub fn is_idle(&self) -> bool {
        self.pending_uploads == 0 && self.pending_downloads == 0
    }
}

/// 冲突副本命名：`原名 (冲突副本 来自 <设备> <YYYY-MM-DD HHMM>).md`。
///
/// 保留原扩展名；设备名与时间里的非法字符做清理。
pub fn conflict_copy_name(name: &str, device: &str, ts_ms: i64) -> String {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !e.is_empty() && e.len() <= 16 => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    let dev = sanitize_component(device);
    let dev = if dev.is_empty() { "设备".to_string() } else { dev };
    let dt = chrono::DateTime::from_timestamp_millis(ts_ms)
        .unwrap_or_else(chrono::Utc::now)
        .with_timezone(&chrono::Local)
        .format("%Y-%m-%d %H%M")
        .to_string();
    format!("{stem} (冲突副本 来自 {dev} {dt}){ext}")
}

/// 清理一个字符串，使其可安全用作单层文件名/路径片段。
pub fn sanitize_component(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    trimmed.chars().take(64).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_rel_rejects_escape_and_absolute() {
        assert!(normalize_rel("../etc/passwd").is_err());
        assert!(normalize_rel("a/../../b").is_err());
        assert!(normalize_rel("/abs/path").is_err());
        assert!(normalize_rel("a\\b").is_err());
        assert!(normalize_rel("a/b\u{0000}c").is_err());
        assert_eq!(normalize_rel("a//b/./c").unwrap(), "a/b/c");
        assert_eq!(normalize_rel("").unwrap(), "");
        assert_eq!(normalize_rel("/").unwrap(), "");
        assert_eq!(normalize_rel(" 工作/周报.md ").unwrap(), "工作/周报.md");
    }

    #[test]
    fn split_and_join_roundtrip() {
        assert_eq!(join_rel("工作", "周报.md"), "工作/周报.md");
        assert_eq!(join_rel("", "a.md"), "a.md");
        assert_eq!(split_rel("a/b/c.md"), ("a/b".into(), "c.md".into()));
        assert_eq!(split_rel("a.md"), (String::new(), "a.md".into()));
        assert_eq!(parent_rel("a/b/c.md"), "a/b");
    }

    #[test]
    fn conflict_copy_name_keeps_ext_and_sanitizes() {
        let ts = chrono::NaiveDate::from_ymd_opt(2026, 12, 31)
            .unwrap()
            .and_hms_opt(14, 5, 0)
            .unwrap()
            .and_utc()
            .timestamp_millis();
        let n = conflict_copy_name("周报.md", "Mac/Book:1", ts);
        assert!(n.starts_with("周报 (冲突副本 来自 Mac_Book_1 "));
        assert!(n.ends_with(".md"));
        let n2 = conflict_copy_name("README", "Mac", ts);
        assert!(n2.starts_with("README (冲突副本 来自 Mac "));
        assert!(!n2.contains('.'));
    }

    #[test]
    fn meta_paths_and_kinds() {
        let m = CloudFileMeta {
            file_id: "f1".into(),
            parent: "工作".into(),
            name: "周报.md".into(),
            size: 12,
            hash: "abc".into(),
            rev: 3,
            updated_at_ms: 1,
            deleted: false,
            kind: FileKind::File,
        };
        assert_eq!(m.rel_path(), "工作/周报.md");
        assert!(m.is_markdown());
        assert!(!m.is_dir());
    }

    #[test]
    fn provider_config_serde_roundtrip() {
        let cfg = ProviderConfig {
            id: "nas".into(),
            name: "家里 NAS".into(),
            kind: ProviderKind::WebDav {
                endpoint: "https://nas.example.com:5006".into(),
                root: "/share/Notes".into(),
                root_prefix: "Markd".into(),
                user_dir: "u_1042".into(),
                username: "markd".into(),
            },
            lan_endpoint: Some("http://192.168.1.10:5006".into()),
        };
        let s = serde_json::to_string(&cfg).unwrap();
        assert!(s.contains("\"kind\":\"webdav\""), "{s}");
        let back: ProviderConfig = serde_json::from_str(&s).unwrap();
        assert_eq!(back, cfg);
        assert_eq!(cfg.prefix_parts(), ("Markd".into(), "u_1042".into()));
    }
}
