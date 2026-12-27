//! Markd 本地数据备份与恢复核心。
//!
//! 按规格实现：`delta-compression`（Onepass）字节级增量 + zstd 二次压缩 +
//! SHA-256 去重 + 锚点快照（默认 N=10）+ Delta 链回溯 + SQLite 版本索引 +
//! 分层保留 + 原子写入，全部数据落在 `ProjectDirs::from("", "", "mark")` 的标准目录。

pub mod diff;
pub mod error;
pub mod index;
pub mod paths;
pub mod recovery;
pub mod store;
pub mod versioning;

pub use error::{BackupError, Result};
pub use index::{VersionKind, VersionMeta};
pub use paths::{BackupConfig, BackupPaths, RetentionConfig, TieringConfig, doc_key_for_path};
pub use recovery::{RecoveryEntry, RecoveryStore, cleanup_stale_tmps};
pub use versioning::{SaveOutcome, Versioning};
