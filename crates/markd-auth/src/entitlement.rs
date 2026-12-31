//! 会员权益本地缓存（`~/.markd/membership.json`）。
//!
//! 登录成功后把 `GET /api/v1/me/membership` 的快照缓存到本地，界面判断
//! 「某功能是否可用」时读这份缓存，不必每帧请求后端；同时缓存 `free`
//! 套餐的基线权益，会员过期后自动按免费基线降级。
//! 退出登录 / 切换账号时清空（由界面层调用 [`EntitlementStore::clear`]）。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::dto::{MembershipSnapshotDto, PlanDto, PlanFeatureDto, PlansResponse};

/// 缓存文件内容。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct EntitlementCache {
    /// 这份快照属于哪个用户（切换账号时据此作废）。
    #[serde(default)]
    pub user_id: i64,
    /// 登录时使用的后端地址（变更后旧缓存失效）。
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub snapshot: MembershipSnapshotDto,
    /// `free` 套餐的基线权益（会员失效后按此降级）。
    #[serde(default)]
    pub free_features: Vec<PlanFeatureDto>,
    /// 本地拉取快照的时间（RFC 3339）。
    #[serde(default)]
    pub fetched_at: String,
}

impl EntitlementCache {
    /// 用快照与套餐列表构造缓存（`free_features` 取 `tier == free` 的套餐）。
    pub fn from_snapshot(
        base_url: &str,
        snapshot: MembershipSnapshotDto,
        plans: &PlansResponse,
    ) -> Self {
        let free_features = plans
            .plans
            .iter()
            .find(|p: &&PlanDto| p.tier == "free")
            .map(|p| p.features.clone())
            .unwrap_or_default();
        Self {
            user_id: snapshot.user_id,
            base_url: base_url.to_string(),
            snapshot,
            free_features,
            fetched_at: chrono::Utc::now().to_rfc3339(),
        }
    }

    /// 仅更新快照（保留已有免费基线）。
    pub fn with_snapshot(mut self, snapshot: MembershipSnapshotDto) -> Self {
        self.snapshot = snapshot;
        self.fetched_at = chrono::Utc::now().to_rfc3339();
        self
    }

    /// 当前是否是有效付费会员。
    pub fn is_member(&self) -> bool {
        self.snapshot.is_member()
    }

    /// 当前档位展示名（会员取套餐名，否则「免费版」）。
    pub fn tier_label(&self) -> String {
        self.snapshot.tier_label()
    }

    /// 某项 boolean 权益当前是否可用：
    /// 有效会员按快照里该权益的 `enabled`（快照已叠加套餐与人工特批）；
    /// 非会员（未开通 / 已过期 / 被撤销）按 `free` 套餐基线。
    pub fn has(&self, feature_key: &str) -> bool {
        if self.is_member() {
            if let Some(f) = self.snapshot.feature(feature_key) {
                return f.enabled;
            }
            return false;
        }
        self.free_features
            .iter()
            .find(|f| f.feature_key == feature_key)
            .map(|f| f.enabled)
            .unwrap_or(false)
    }

    /// 某项权益当前状态（用于在界面上展示剩余额度）。
    pub fn feature_state(&self, feature_key: &str) -> Option<&crate::dto::FeatureStateDto> {
        if self.is_member() {
            return self.snapshot.feature(feature_key);
        }
        None
    }
}

/// 权益缓存的持久化后端：内存（测试）/ 0600 权限 JSON 文件（正式运行）。
#[derive(Debug, Clone)]
pub struct EntitlementStore {
    path: Option<PathBuf>,
}

impl EntitlementStore {
    /// 纯内存（单元测试 / 测试 harness 用，不碰用户主目录）。
    pub fn in_memory() -> Self {
        Self { path: None }
    }

    /// JSON 文件存储（正式运行：`~/.markd/membership.json`）。
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: Some(path.into()),
        }
    }

    /// 读取缓存；文件不存在 / 解析失败返回 `None`。
    pub fn load(&self) -> Option<EntitlementCache> {
        let path = self.path.as_ref()?;
        let text = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// 原子写入缓存并收紧权限（Unix 0600）。
    pub fn save(&self, cache: &EntitlementCache) -> bool {
        let Some(path) = self.path.as_ref() else {
            return true;
        };
        let Ok(text) = serde_json::to_string_pretty(cache) else {
            return false;
        };
        if let Some(dir) = path.parent()
            && !dir.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, text.as_bytes()).is_err() {
            return false;
        }
        restrict_permissions(&tmp);
        match std::fs::rename(&tmp, path) {
            Ok(()) => true,
            Err(_) => {
                let _ = std::fs::remove_file(&tmp);
                false
            }
        }
    }

    /// 删除缓存（退出登录 / 切换账号时调用）。
    pub fn clear(&self) {
        let Some(path) = self.path.as_ref() else {
            return;
        };
        let _ = std::fs::remove_file(path);
    }

    /// 缓存文件路径（测试用）。
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::{FeatureStateDto, MembershipSnapshotDto, PlanDto, PlansResponse};

    fn plans() -> PlansResponse {
        PlansResponse {
            plans: vec![
                PlanDto {
                    code: "free".into(),
                    tier: "free".into(),
                    features: vec![
                        PlanFeatureDto {
                            feature_key: "export.pdf".into(),
                            enabled: false,
                            ..Default::default()
                        },
                        PlanFeatureDto {
                            feature_key: "formula.ocr.monthly".into(),
                            enabled: true,
                            quota_limit: Some(20),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
                PlanDto {
                    code: "pro_monthly".into(),
                    tier: "pro".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    fn pro_snapshot() -> MembershipSnapshotDto {
        let future = (chrono::Utc::now() + chrono::Duration::days(30)).to_rfc3339();
        MembershipSnapshotDto {
            user_id: 1,
            tier: "pro".into(),
            state: "active".into(),
            plan_name: Some("专业版 · 月付".into()),
            expires_at: Some(future),
            features: vec![FeatureStateDto {
                feature_key: "export.pdf".into(),
                enabled: true,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn free_snapshot() -> MembershipSnapshotDto {
        MembershipSnapshotDto {
            user_id: 1,
            tier: "free".into(),
            state: "free".into(),
            ..Default::default()
        }
    }

    #[test]
    fn member_uses_snapshot_then_expired_falls_back_to_free_baseline() {
        let cache =
            EntitlementCache::from_snapshot("http://127.0.0.1:8080", pro_snapshot(), &plans());
        assert!(cache.is_member());
        assert_eq!(cache.tier_label(), "专业版 · 月付");
        assert!(cache.has("export.pdf"));
        // 快照里没有的 key：会员也按 false 处理（不回落免费基线）
        assert!(!cache.has("cloud.sync"));
        assert!(cache.feature_state("export.pdf").is_some());

        let free =
            EntitlementCache::from_snapshot("http://127.0.0.1:8080", free_snapshot(), &plans());
        assert!(!free.is_member());
        assert_eq!(free.tier_label(), "免费版");
        assert!(!free.has("export.pdf"), "免费基线关闭无水印 PDF");
        assert!(free.has("formula.ocr.monthly"), "免费基线含公式识别额度");
        assert!(free.feature_state("export.pdf").is_none());
    }

    #[test]
    fn expired_member_snapshot_is_not_member_even_if_tier_pro() {
        let mut snap = pro_snapshot();
        snap.expires_at = Some((chrono::Utc::now() - chrono::Duration::days(1)).to_rfc3339());
        let cache = EntitlementCache::from_snapshot("http://127.0.0.1:8080", snap, &plans());
        assert!(!cache.is_member());
        assert!(!cache.has("export.pdf"));
    }

    #[test]
    fn file_store_round_trip_and_clear() {
        let dir = std::env::temp_dir().join(format!(
            "markd-entitlement-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = EntitlementStore::new(dir.join("membership.json"));
        assert!(store.load().is_none());
        let cache = EntitlementCache::from_snapshot("http://x", pro_snapshot(), &plans());
        assert!(store.save(&cache));
        let loaded = store.load().expect("应能读回缓存");
        assert_eq!(loaded.user_id, 1);
        assert!(loaded.is_member());
        assert!(loaded.has("export.pdf"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(store.path().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "缓存文件权限应为 0600");
        }
        store.clear();
        assert!(store.load().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn memory_store_never_touches_disk() {
        let store = EntitlementStore::in_memory();
        let cache = EntitlementCache::from_snapshot("http://x", free_snapshot(), &plans());
        assert!(store.save(&cache));
        assert!(store.load().is_none());
        store.clear();
    }
}
