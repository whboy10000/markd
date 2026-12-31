//! 云盘语义层：`file_id / rev / hash / 变更`。
//!
//! - [`ProviderBackend`]：自定义云盘（本地目录 / WebDAV / S3 / SFTP），语义全部落在用户云目录的
//!   `.markd/manifest.json` 与 `notes/` 下的明文文档上；
//! - [`OfficialBackend`]：Markd 官方云盘，直接调 markd-backend 的 `/api/v1/cloud/*`。

use crate::error::Result;
use crate::model::{CloudChange, CloudFileMeta, Quota, VersionEntry, WorkspaceInfo, WorkspaceState};
use crate::provider::Caps;
use crate::paths::sha256_hex;

pub mod official;
pub mod provider_backend;

/// 一次上传结果（语义层）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadOutcome {
    pub meta: CloudFileMeta,
    pub deduplicated: bool,
}

pub use official::OfficialBackend;
pub use provider_backend::ProviderBackend;

/// 一次上传请求。
#[derive(Clone, Debug)]
pub struct UploadRequest {
    /// `Some(id)`：更新已有文件；`None`：在 `parent` 下新建 `name`。
    pub file_id: Option<String>,
    pub parent: String,
    /// 新建时必填；更新已有文件时忽略（传空串）。
    pub name: String,
    /// 更新时的基线版本：云端 `rev` 不等于它时返回 `Conflict`；`None` 表示强制覆盖。
    pub base_rev: Option<i64>,
    pub data: Vec<u8>,
    pub device_id: String,
}

impl UploadRequest {
    pub fn new_file(parent: impl Into<String>, name: impl Into<String>, data: Vec<u8>, device_id: impl Into<String>) -> Self {
        Self {
            file_id: None,
            parent: parent.into(),
            name: name.into(),
            base_rev: None,
            data,
            device_id: device_id.into(),
        }
    }

    pub fn update(file_id: impl Into<String>, base_rev: i64, data: Vec<u8>, device_id: impl Into<String>) -> Self {
        Self {
            file_id: Some(file_id.into()),
            parent: String::new(),
            name: String::new(),
            base_rev: Some(base_rev),
            data,
            device_id: device_id.into(),
        }
    }

    pub fn hash(&self) -> String {
        sha256_hex(&self.data)
    }
}

/// 变更分页。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangesPage {
    pub changes: Vec<CloudChange>,
    pub cursor: i64,
    pub has_more: bool,
}

/// 云盘后端统一接口（同步引擎只依赖这一层）。
pub trait CloudBackend: Send + Sync {
    /// 配置里的 provider id（官方云盘固定为 `official`）。
    fn provider_id(&self) -> &str;

    /// official / local_dir / webdav / s3 / sftp。
    fn kind_tag(&self) -> &'static str;

    fn caps(&self) -> Caps;

    fn workspace(&self) -> Result<WorkspaceState>;

    fn init_workspace(&self, account_id: &str, device_name: &str) -> Result<WorkspaceInfo>;

    /// 列出存活条目（`prefix` 为空 = 全部；`recursive=false` 只列直接子项）。
    fn list(&self, prefix: &str, recursive: bool) -> Result<Vec<CloudFileMeta>>;

    fn stat(&self, file_id: &str) -> Result<Option<CloudFileMeta>>;

    /// 按逻辑路径找存活条目（`rel` 形如 `工作/周报.md`）。
    fn find_by_rel(&self, rel: &str) -> Result<Option<CloudFileMeta>>;

    /// 整文件读取。
    fn read(&self, file_id: &str) -> Result<Vec<u8>>;

    /// 区间读取，返回 `(数据, 总大小)`；`end_inclusive=None` 读到末尾。
    fn read_range(&self, file_id: &str, start: u64, end_inclusive: Option<u64>) -> Result<(Vec<u8>, Option<u64>)>;

    /// 上传（新建或更新），返回新元数据与是否秒传/无变化。
    fn upload(&self, req: UploadRequest) -> Result<UploadOutcome>;

    /// 新建目录。
    fn mkdir(&self, parent: &str, name: &str) -> Result<CloudFileMeta>;

    /// 移动/重命名。
    fn rename(&self, file_id: &str, new_parent: &str, new_name: &str) -> Result<CloudFileMeta>;

    /// 删除（软删，留墓碑；目录递归删除）。
    fn delete(&self, file_id: &str) -> Result<()>;

    /// 增量变更；`wait_secs > 0` 时长轮询后端可挂起等待（本地/自定义云盘忽略它立即返回）。
    fn changes(&self, since: i64, wait_secs: u64) -> Result<ChangesPage>;

    /// 用量统计。
    fn usage(&self) -> Result<Quota>;

    /// 读某文件的指定历史版本（自定义云盘读 `.markd/versions/`，官方云盘走服务端）。
    fn read_version(&self, file_id: &str, rev: i64) -> Result<Vec<u8>> {
        let _ = (file_id, rev);
        Err(crate::error::CloudError::Unsupported("该云盘不支持历史版本读取".into()))
    }

    /// 列出某文件的历史版本（按 rev 倒序）；不支持的云盘返回 `Unsupported`。
    fn list_versions(&self, file_id: &str) -> Result<Vec<VersionEntry>> {
        let _ = file_id;
        Err(crate::error::CloudError::Unsupported("该云盘不支持列出历史版本".into()))
    }
}
