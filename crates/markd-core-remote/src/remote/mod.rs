//! 远程服务器连接模块。
//!
//! 目前提供纯 Rust 实现的 FTP 客户端（`FtpClient`）、后台工作线程（`FtpWorker`）
//! 与连接配置的本地持久化（`profiles`），供主界面「云文件」页面使用。

pub mod client;
pub mod guangyapan;
pub mod listing;
pub mod profile;
pub mod worker;

pub use client::{FtpClient, FtpError, FtpReply};
pub use listing::{EntryKind, FtpEntry, join_remote, normalize_remote, parent_remote};
pub use profile::{
    FtpOrigin, FtpProfile, load_origins, load_profiles, save_origins, save_profiles,
};
pub use guangyapan::{
    GuangyaClient, GuangyaCredentials, GuangyaEntry, GuangyaEvent, GuangyaRequest,
    GuangyaUploadInfo, GuangyaWorker, credentials_path, dev_sign, load_credentials,
    save_credentials,
};
pub use worker::{FtpEvent, FtpRequest, FtpWorker, TransferKind};
