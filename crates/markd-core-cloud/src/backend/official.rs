//! 官方云盘后端：把 `CloudClient` 适配成 [`CloudBackend`]。

use crate::backend::{ChangesPage, CloudBackend, UploadRequest};
use crate::client::CloudClient;
use crate::error::Result;
use crate::model::{
    CloudFileMeta, Quota, WorkspaceInfo, WorkspaceState, OFFICIAL_PROVIDER_ID,
};
use crate::backend::UploadOutcome;
use crate::provider::Caps;

pub struct OfficialBackend {
    client: CloudClient,
    provider_id: String,
}

impl OfficialBackend {
    pub fn new(client: CloudClient) -> Self {
        Self {
            client,
            provider_id: OFFICIAL_PROVIDER_ID.to_string(),
        }
    }

    pub fn client(&self) -> &CloudClient {
        &self.client
    }
}

impl CloudBackend for OfficialBackend {
    fn provider_id(&self) -> &str {
        &self.provider_id
    }

    fn kind_tag(&self) -> &'static str {
        "official"
    }

    fn caps(&self) -> Caps {
        Caps {
            range_read: true,
            conditional_write: true,
            server_move: true,
            presign: true,
            cdn: true,
            listing_etag: true,
            zstd: true,
        }
    }

    fn workspace(&self) -> Result<WorkspaceState> {
        match self.client.get_workspace()? {
            Some(info) => Ok(WorkspaceState::Ready(info)),
            None => Ok(WorkspaceState::NotInitialized),
        }
    }

    fn init_workspace(&self, account_id: &str, device_name: &str) -> Result<WorkspaceInfo> {
        self.client.init_workspace(account_id, device_name)
    }

    fn list(&self, prefix: &str, recursive: bool) -> Result<Vec<CloudFileMeta>> {
        self.client.list_files(prefix, recursive)
    }

    fn stat(&self, file_id: &str) -> Result<Option<CloudFileMeta>> {
        self.client.stat_file(file_id)
    }

    fn find_by_rel(&self, rel: &str) -> Result<Option<CloudFileMeta>> {
        let rel = crate::model::normalize_rel(rel)?;
        if rel.is_empty() {
            return Ok(None);
        }
        let (parent, name) = crate::model::split_rel(&rel);
        // 官方接口没有按路径查，list 直接子项过滤（目录条目很多时可让后端加接口）
        let entries = self.client.list_files(&parent, false)?;
        Ok(entries.into_iter().find(|e| e.parent == parent && e.name == name && !e.deleted))
    }

    fn read(&self, file_id: &str) -> Result<Vec<u8>> {
        Ok(self.client.read_range(file_id, 0, None)?.0)
    }

    fn read_range(&self, file_id: &str, start: u64, end_inclusive: Option<u64>) -> Result<(Vec<u8>, Option<u64>)> {
        self.client.read_range(file_id, start, end_inclusive)
    }

    fn upload(&self, req: UploadRequest) -> Result<UploadOutcome> {
        self.client.upload(&req)
    }

    fn mkdir(&self, parent: &str, name: &str) -> Result<CloudFileMeta> {
        self.client.mkdir(parent, name)
    }

    fn rename(&self, file_id: &str, new_parent: &str, new_name: &str) -> Result<CloudFileMeta> {
        self.client.move_file(file_id, new_parent, new_name)
    }

    fn delete(&self, file_id: &str) -> Result<()> {
        self.client.delete_file(file_id)
    }

    fn changes(&self, since: i64, wait_secs: u64) -> Result<ChangesPage> {
        self.client.changes(since, wait_secs)
    }

    fn usage(&self) -> Result<Quota> {
        self.client.usage()
    }

    fn read_version(&self, file_id: &str, rev: i64) -> Result<Vec<u8>> {
        self.client.read_version(file_id, rev)
    }
}
