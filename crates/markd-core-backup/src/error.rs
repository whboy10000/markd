//! 统一错误类型。

use std::fmt;

pub type Result<T> = std::result::Result<T, BackupError>;

#[derive(Debug)]
pub enum BackupError {
    Io(std::io::Error),
    Sqlite(rusqlite::Error),
    Delta(delta::DeltaError),
    TomlDe(toml::de::Error),
    TomlSer(toml::ser::Error),
    Corrupt(String),
    VersionNotFound {
        doc_key: String,
        version_no: u32,
    },
    NoUsableAnchor {
        doc_key: String,
        version_no: u32,
    },
    ContentHashMismatch {
        version_no: u32,
        expected: String,
        actual: String,
    },
    InvalidConfig(String),
}

impl fmt::Display for BackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BackupError::Io(e) => write!(f, "备份存储读写失败: {e}"),
            BackupError::Sqlite(e) => write!(f, "版本索引数据库操作失败: {e}"),
            BackupError::Delta(e) => write!(f, "字节级 delta 计算失败: {e}"),
            BackupError::TomlDe(e) => write!(f, "备份配置解析失败: {e}"),
            BackupError::TomlSer(e) => write!(f, "备份配置序列化失败: {e}"),
            BackupError::Corrupt(msg) => write!(f, "版本库已损坏: {msg}"),
            BackupError::VersionNotFound { version_no, .. } => {
                write!(f, "找不到版本 #{version_no}")
            }
            BackupError::NoUsableAnchor { version_no, .. } => write!(
                f,
                "版本库已损坏: 版本 #{version_no} 之前找不到可用的锚点快照"
            ),
            BackupError::ContentHashMismatch {
                version_no,
                expected,
                actual,
            } => write!(
                f,
                "版本库已损坏: 版本 #{version_no} 内容 SHA-256 不匹配（期望 {expected}，实际 {actual}）"
            ),
            BackupError::InvalidConfig(msg) => write!(f, "备份配置无效: {msg}"),
        }
    }
}

impl std::error::Error for BackupError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            BackupError::Io(e) => Some(e),
            BackupError::Sqlite(e) => Some(e),
            BackupError::Delta(e) => Some(e),
            BackupError::TomlDe(e) => Some(e),
            BackupError::TomlSer(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for BackupError {
    fn from(e: std::io::Error) -> Self {
        BackupError::Io(e)
    }
}

impl From<rusqlite::Error> for BackupError {
    fn from(e: rusqlite::Error) -> Self {
        BackupError::Sqlite(e)
    }
}

impl From<delta::DeltaError> for BackupError {
    fn from(e: delta::DeltaError) -> Self {
        BackupError::Delta(e)
    }
}

impl From<toml::de::Error> for BackupError {
    fn from(e: toml::de::Error) -> Self {
        BackupError::TomlDe(e)
    }
}

impl From<toml::ser::Error> for BackupError {
    fn from(e: toml::ser::Error) -> Self {
        BackupError::TomlSer(e)
    }
}
