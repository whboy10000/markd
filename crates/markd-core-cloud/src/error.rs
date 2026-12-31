//! 云盘统一错误类型。

use std::fmt;

/// 云盘错误。所有对外接口都返回 `Result<T, CloudError>`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloudError {
    /// 本地 IO 失败。
    Io(String),
    /// SQLite 失败。
    Sqlite(String),
    /// JSON 序列化/解析失败。
    Json(String),
    /// 本机凭证加解密失败。
    Crypto(String),
    /// 配置缺失或非法。
    Config(String),
    /// 逻辑路径不合法（包含 `..`、绝对路径、控制字符、非法文件名等）。
    InvalidPath(String),
    /// 远端不存在该对象。
    NotFound(String),
    /// 同名文件/目录已存在。
    AlreadyExists(String),
    /// 上传时云端版本已经前进（等价于官方云盘的 409）。
    Conflict {
        head_rev: i64,
        head_hash: String,
        updated_at_ms: i64,
    },
    /// 条件写（If-Match / If-None-Match）前置条件不满足。
    PreconditionFailed,
    /// 鉴权失败（401/403 / 凭证错误）。
    Auth(String),
    /// 超出配额（官方云盘）。
    Quota(String),
    /// HTTP 状态异常。
    Http { status: u16, message: String },
    /// 网络/传输层失败。
    Transport(String),
    /// 下载内容校验失败。
    ChecksumMismatch { expected: String, actual: String },
    /// 当前存储不支持该操作。
    Unsupported(String),
    /// 离线（没有网络或连接测试失败）。
    Offline,
    /// 存储提供方返回的错误。
    Provider(String),
    /// 用户云目录尚未初始化。
    NotInitialized,
    /// 用户云目录已被其他账号/工作空间占用。
    WorkspaceOccupied {
        existing_account: String,
        current_account: String,
    },
    /// 任务被取消。
    Cancelled,
}

impl CloudError {
    pub fn is_offline(&self) -> bool {
        matches!(self, CloudError::Offline | CloudError::Transport(_))
    }

    /// 是否适合做自动重试（离线/临时网络错误/5xx）。
    pub fn is_retryable(&self) -> bool {
        match self {
            CloudError::Offline | CloudError::Transport(_) => true,
            CloudError::Http { status, .. } => *status >= 500 || *status == 429,
            _ => false,
        }
    }

    pub fn other(msg: impl Into<String>) -> Self {
        CloudError::Provider(msg.into())
    }
}

impl fmt::Display for CloudError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CloudError::Io(m) => write!(f, "本地文件错误：{m}"),
            CloudError::Sqlite(m) => write!(f, "本地索引错误：{m}"),
            CloudError::Json(m) => write!(f, "数据解析错误：{m}"),
            CloudError::Crypto(m) => write!(f, "凭证加解密失败：{m}"),
            CloudError::Config(m) => write!(f, "云盘配置错误：{m}"),
            CloudError::InvalidPath(m) => write!(f, "路径不合法：{m}"),
            CloudError::NotFound(m) => write!(f, "云端不存在：{m}"),
            CloudError::AlreadyExists(m) => write!(f, "已存在同名项目：{m}"),
            CloudError::Conflict { head_rev, .. } => {
                write!(f, "云端已有更新版本（rev {head_rev}）")
            }
            CloudError::PreconditionFailed => write!(f, "云端版本已变化（条件写失败）"),
            CloudError::Auth(m) => write!(f, "鉴权失败：{m}"),
            CloudError::Quota(m) => write!(f, "云盘配额不足：{m}"),
            CloudError::Http { status, message } => write!(f, "服务异常（{status}）：{message}"),
            CloudError::Transport(m) => write!(f, "网络错误：{m}"),
            CloudError::ChecksumMismatch { expected, actual } => {
                write!(f, "校验失败：期望 {expected}，实际 {actual}")
            }
            CloudError::Unsupported(m) => write!(f, "当前云盘不支持：{m}"),
            CloudError::Offline => write!(f, "当前离线"),
            CloudError::Provider(m) => write!(f, "{m}"),
            CloudError::NotInitialized => write!(f, "用户云目录尚未初始化"),
            CloudError::WorkspaceOccupied {
                existing_account,
                current_account,
            } => write!(
                f,
                "该云目录已绑定其他账号（{existing_account}），当前账号 {current_account} 无法使用"
            ),
            CloudError::Cancelled => write!(f, "已取消"),
        }
    }
}

impl std::error::Error for CloudError {}

impl From<std::io::Error> for CloudError {
    fn from(e: std::io::Error) -> Self {
        CloudError::Io(e.to_string())
    }
}

impl From<rusqlite::Error> for CloudError {
    fn from(e: rusqlite::Error) -> Self {
        CloudError::Sqlite(e.to_string())
    }
}

impl From<serde_json::Error> for CloudError {
    fn from(e: serde_json::Error) -> Self {
        CloudError::Json(e.to_string())
    }
}

impl From<ureq::Error> for CloudError {
    fn from(e: ureq::Error) -> Self {
        CloudError::Transport(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, CloudError>;
