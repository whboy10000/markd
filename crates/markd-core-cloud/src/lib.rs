//! Markd 云盘同步核心。
//!
//! 设计文档：`docs/CLOUD_SYNC.md`。本 crate 不依赖 egui，界面层通过事件通道
//! （[`CloudHandle`] / [`CloudEvent`]）与后台同步线程交互。
//!
//! 分层：
//! - [`provider`]：`StorageProvider` 原始存储抽象（本地挂载目录 / WebDAV / S3 / SFTP），
//!   每个 provider 的根目录固定为「用户云目录」`<根>/<root_prefix>/users/<user_dir>/`；
//! - [`backend`]：云盘语义层（`file_id / rev / hash / 变更`），[`ProviderBackend`] 基于用户云目录的
//!   `.markd/manifest.json`，[`OfficialBackend`] 基于 markd-backend 的 `/api/v1/cloud/*`；
//! - [`workspace`] / [`manifest`]：用户云目录初始化与清单的条件写/租约；
//! - [`index`] / [`cache`] / [`transfer`] / [`sync`]：本地索引（SQLite）、工作副本缓存、
//!   首段优先下载与同步引擎；
//! - [`worker`]：后台线程与 [`CloudEvent`] 事件通道。

pub mod backend;
pub mod cache;
pub mod client;
pub mod crypto;
pub mod error;
pub mod folder_sync;
pub mod index;
pub mod manifest;
pub mod metrics;
pub mod model;
pub mod paths;
pub mod provider;
pub mod sync;
pub mod transfer;
pub mod trash;
pub mod worker;
pub mod workspace;

pub use backend::{ChangesPage, CloudBackend, OfficialBackend, ProviderBackend, UploadOutcome, UploadRequest};
pub use cache::CacheStats;
pub use client::{CloudClient, StaticToken, TokenSource};
pub use error::{CloudError, Result};
pub use folder_sync::{
    load_links, load_snapshot, run_folder_sync, save_links, FolderLink, FolderSnapshot, FolderSyncOptions,
    FolderSyncReport, SnapEntry,
};
pub use index::{Index, IndexEntry};
pub use manifest::{Manifest, ManifestEntry};
pub use metrics::OpenTrace;
pub use model::{
    ChangeKind, CloudChange, CloudFileMeta, ConflictPolicy, DeviceInfo, FileKind, ProviderConfig,
    ProviderKind, Quota, SyncState, WorkspaceInfo, WorkspaceState,
};
pub use paths::CloudPaths;
pub use provider::{
    Caps, ProbeReport, ProbeStep, RemoteEntry, RemoteStat, StorageProvider, WriteCond, build_provider,
    official_probe::probe_official, run_probe,
};
pub use sync::{
    ConflictCopy, OpenEvent, OpenOutcome, SyncConfig, SyncEngine, SyncFileAction, SyncReport, SyncedFile,
};
pub use transfer::{DownloadProgress, DownloadResult};
pub use trash::{TrashEntry, MS_PER_DAY, TRASH_RETENTION_DAYS};
pub use worker::{BatchOp, CloudEvent, CloudHandle, CloudRequest, CloudWorker};
