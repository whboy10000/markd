//! 用户云目录的初始化与绑定（`.markd/workspace.json`、`notes/`、`.markd/manifest.json`）。
//!
//! 目录约定（doc 4.2）：
//! ```text
//! <用户云目录>/
//!   notes/            可见文档（与同步引擎的文件树一致）
//!   assets/           附件
//!   .markd/
//!     workspace.json  绑定信息
//!     manifest.json   文件清单（file_id / rev / hash / seq）
//!     manifest.bak
//!     locks/          租约
//!     versions/<file_id>/<rev>.md
//!     trash/
//! ```

use crate::error::{CloudError, Result};
use crate::manifest::{load_manifest, save_manifest, Manifest, MANIFEST_PATH};
use crate::model::{
    WorkspaceInfo, WorkspaceState, ASSETS_DIR, META_DIR, NOTES_DIR,
};
use crate::paths::now_ms;
use crate::provider::StorageProvider;

pub const WORKSPACE_PATH: &str = ".markd/workspace.json";

/// 读取云端绑定信息；不存在或损坏返回不同结果。
pub fn inspect_workspace(provider: &dyn StorageProvider) -> Result<WorkspaceState> {
    let bytes = match provider.get(WORKSPACE_PATH) {
        Ok(b) => b,
        Err(CloudError::NotFound(_)) => {
            // 有的存储对目录/文件不存在报 NotFound；再确认一次
            return Ok(WorkspaceState::NotInitialized);
        }
        Err(e) => return Err(e),
    };
    if bytes.is_empty() {
        return Ok(WorkspaceState::Corrupted("workspace.json 为空".into()));
    }
    match serde_json::from_slice::<WorkspaceInfo>(&bytes) {
        Ok(info) => Ok(WorkspaceState::Ready(info)),
        Err(e) => Ok(WorkspaceState::Corrupted(format!("workspace.json 解析失败：{e}"))),
    }
}

/// 读取绑定信息（不存在返回 `Ok(None)`）。
pub fn read_workspace(provider: &dyn StorageProvider) -> Result<Option<WorkspaceInfo>> {
    match inspect_workspace(provider)? {
        WorkspaceState::Ready(info) => Ok(Some(info)),
        WorkspaceState::NotInitialized => Ok(None),
        WorkspaceState::OccupiedByOther { existing_account } => Err(CloudError::WorkspaceOccupied {
            existing_account,
            current_account: String::new(),
        }),
        WorkspaceState::Corrupted(m) => Err(CloudError::Json(m)),
    }
}

/// 初始化用户云目录（幂等）。
///
/// - 不存在：写入 `workspace.json`、`notes/`、`assets/`、空 `manifest.json`；
/// - 已存在且 `account_id` 相同：直接返回已有信息；
/// - 已存在但账号不同：返回 `WorkspaceOccupied`。
pub fn init_workspace(
    provider: &dyn StorageProvider,
    account_id: &str,
    device_name: &str,
) -> Result<WorkspaceInfo> {
    match inspect_workspace(provider)? {
        WorkspaceState::Ready(info) => {
            if !account_id.is_empty()
                && !info.account_id.is_empty()
                && info.account_id != account_id
            {
                return Err(CloudError::WorkspaceOccupied {
                    existing_account: info.account_id.clone(),
                    current_account: account_id.to_string(),
                });
            }
            ensure_layout(provider)?;
            Ok(info)
        }
        WorkspaceState::OccupiedByOther { existing_account } => Err(CloudError::WorkspaceOccupied {
            existing_account,
            current_account: account_id.to_string(),
        }),
        WorkspaceState::Corrupted(m) => Err(CloudError::Json(format!(
            "用户云目录的 workspace.json 已损坏（{m}）；请检查云盘或重新选择目录"
        ))),
        WorkspaceState::NotInitialized => {
            ensure_layout(provider)?;
            let info = WorkspaceInfo {
                workspace_id: uuid::Uuid::new_v4().to_string(),
                account_id: account_id.to_string(),
                device_name: device_name.to_string(),
                created_at_ms: now_ms(),
                layout: 1,
            };
            let bytes = serde_json::to_vec_pretty(&info)?;
            provider.put(WORKSPACE_PATH, &bytes, crate::provider::WriteCond::IfAbsent)?;
            // 清单若不存在则写一份空清单
            if load_manifest(provider)?.is_none() {
                let manifest = Manifest::new(&info.workspace_id);
                save_manifest(provider, &manifest, None, true, provider.caps().conditional_write)?;
            }
            Ok(info)
        }
    }
}

/// 确保标准目录存在（`notes/`、`assets/`、`.markd/`）。
pub fn ensure_layout(provider: &dyn StorageProvider) -> Result<()> {
    for dir in [NOTES_DIR, ASSETS_DIR, META_DIR, ".markd/locks", ".markd/versions"] {
        provider.mkdir(dir)?;
    }
    Ok(())
}

/// 确认清单存在（缺失但 workspace 已存在时补写一份空清单，例如被别人误删）。
pub fn ensure_manifest(provider: &dyn StorageProvider, workspace_id: &str) -> Result<Manifest> {
    if let Some(rm) = load_manifest(provider)? {
        return Ok(rm.manifest);
    }
    let manifest = Manifest::new(workspace_id);
    save_manifest(provider, &manifest, None, true, provider.caps().conditional_write)?;
    Ok(manifest)
}

/// 云端清单位置常量（给调用方拼路径用）。
pub fn manifest_path() -> &'static str {
    MANIFEST_PATH
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::local_dir::LocalDirProvider;

    #[test]
    fn init_is_idempotent_and_rejects_other_account() {
        let dir = tempfile::tempdir().unwrap();
        let p = LocalDirProvider::new(dir.path().join("u_1"));
        assert!(matches!(inspect_workspace(&p).unwrap(), WorkspaceState::NotInitialized));
        let info = init_workspace(&p, "acct-a", "Mac").unwrap();
        assert_eq!(info.account_id, "acct-a");
        // 幂等
        let again = init_workspace(&p, "acct-a", "Mac2").unwrap();
        assert_eq!(again.workspace_id, info.workspace_id);
        // 其他账号
        let err = init_workspace(&p, "acct-b", "Mac").unwrap_err();
        assert!(matches!(err, CloudError::WorkspaceOccupied { .. }), "{err}");
        // 目录与清单就位
        assert!(p.stat(".markd/workspace.json").unwrap().is_some());
        assert!(p.stat(".markd/manifest.json").unwrap().is_some());
        let m = load_manifest(&p).unwrap().unwrap();
        assert_eq!(m.manifest.workspace_id, info.workspace_id);
    }

    #[test]
    fn corrupted_workspace_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let p = LocalDirProvider::new(dir.path());
        p.mkdir(".markd").unwrap();
        p.put(".markd/workspace.json", b"{not json", crate::provider::WriteCond::None)
            .unwrap();
        assert!(matches!(inspect_workspace(&p).unwrap(), WorkspaceState::Corrupted(_)));
        assert!(init_workspace(&p, "a", "d").is_err());
    }
}
