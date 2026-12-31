//! 许可心跳（作为许可条件的遥测，见仓库根目录 `TELEMETRY.md`）的客户端状态。
//!
//! - 启动后异步发送第一次心跳，之后每 6 小时（带按安装标识派生的随机抖动）续期；
//! - 服务端签发的 Ed25519 安装许可凭证缓存到 `~/.markd/license.json`，离线期间按宽限期使用；
//! - 企业能力（`team.collab` / `enterprise.sso` / `enterprise.audit` / `enterprise.on_premise`）
//!   统一经 [`MarkdApp::license_enterprise_allowed`] 门控：社区版与降级状态下全部关闭。

use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use markd_license::{
    DEFAULT_BASE_URL, ENV_BASE_URL, HeartbeatRequest, HeartbeatResponse, KeySet, LicenseClient,
    LicenseError, LicenseState, LicenseStore, load_or_create_install_id,
};

use super::*;

/// 心跳续期间隔（秒）：默认 6 小时。
const HEARTBEAT_INTERVAL_SECS: u64 = 6 * 3600;
/// 心跳失败后的重试间隔（秒）：15 分钟。
const HEARTBEAT_RETRY_SECS: u64 = 15 * 60;

/// 许可心跳相关的全部客户端状态（挂在 `MarkdApp::license`）。
pub(super) struct LicenseUi {
    store: LicenseStore,
    keys: KeySet,
    install_id: String,
    state: LicenseState,
    pending: Option<Receiver<(String, Result<HeartbeatResponse, LicenseError>)>>,
    last_error: Option<String>,
    next_attempt_at: Option<Instant>,
    /// 测试 harness 里关闭后台心跳（不碰真实用户目录）。
    enabled: bool,
}

impl LicenseUi {
    /// 正式运行：读取 / 生成 `dir/install_id`，加载 `dir/license.json` 并按内置公钥判定状态。
    pub(super) fn new(dir: &Path) -> Self {
        let install_id = load_or_create_install_id(&dir.join("install_id"));
        let store = LicenseStore::new(dir.join("license.json"));
        let keys = KeySet::embedded();
        let state = Self::state_from_store(&store, &keys, &install_id);
        Self {
            store,
            keys,
            install_id,
            state,
            pending: None,
            last_error: None,
            next_attempt_at: None,
            enabled: true,
        }
    }

    /// 测试 harness 用：不碰真实用户目录、不发网络请求。
    pub(super) fn disabled() -> Self {
        let store = LicenseStore::in_memory();
        let keys = KeySet::embedded();
        let install_id = "0".repeat(markd_license::INSTALL_ID_LEN);
        let state = LicenseState::evaluate(None, &keys, Some(&install_id), chrono::Utc::now());
        Self {
            store,
            keys,
            install_id,
            state,
            pending: None,
            last_error: None,
            next_attempt_at: None,
            enabled: false,
        }
    }

    fn state_from_store(store: &LicenseStore, keys: &KeySet, install_id: &str) -> LicenseState {
        let now = chrono::Utc::now();
        match store.load() {
            // 安装标识变了（重装 / 手动删过 install_id）→ 旧凭证作废
            Some(rec) if rec.install_id == install_id => {
                LicenseState::evaluate(Some(&rec.token), keys, Some(install_id), now)
            }
            _ => LicenseState::evaluate(None, keys, Some(install_id), now),
        }
    }

    pub(super) fn state(&self) -> &LicenseState {
        &self.state
    }

    #[allow(dead_code)]
    pub(super) fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    #[allow(dead_code)]
    pub(super) fn install_id(&self) -> &str {
        &self.install_id
    }

    /// 解析许可服务地址：`MARKD_BACKEND_URL` 优先，否则本地默认地址。
    fn resolve_base_url() -> String {
        std::env::var(ENV_BASE_URL)
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_BASE_URL.to_string())
    }

    /// 按安装标识派生的随机抖动（0..1800 秒），避免大量客户端整点同时请求。
    fn jitter_secs(&self) -> u64 {
        let prefix = self
            .install_id
            .get(..4)
            .and_then(|s| u64::from_str_radix(s, 16).ok())
            .unwrap_or(0);
        prefix % 1800
    }

    /// 每帧调用：回收心跳结果；到期则发起下一次心跳。
    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = self.pending.take() {
            match rx.try_recv() {
                Ok((base_url, res)) => self.apply_heartbeat(base_url, res),
                Err(TryRecvError::Empty) => self.pending = Some(rx),
                Err(TryRecvError::Disconnected) => {
                    self.last_error = Some("许可心跳线程意外中断".to_string());
                    self.next_attempt_at = Some(Instant::now() + Duration::from_secs(HEARTBEAT_RETRY_SECS));
                }
            }
        }
        if !self.enabled || self.pending.is_some() {
            return;
        }
        if let Some(at) = self.next_attempt_at
            && Instant::now() < at
        {
            return;
        }
        // 先预约下一次，避免线程尚未回包时每帧重复起线程
        let base_url = Self::resolve_base_url();
        let client = LicenseClient::new(base_url.clone());
        let req = HeartbeatRequest::for_this_install(self.install_id.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let res = client.heartbeat(&req);
            let _ = tx.send((base_url, res));
        });
        self.pending = Some(rx);
        // 线程回包后会重设；这里给一个兜底间隔，防止线程卡死时无节制重试
        self.next_attempt_at = Some(Instant::now() + Duration::from_secs(HEARTBEAT_INTERVAL_SECS));
        ctx.request_repaint_after(Duration::from_secs(2));
    }

    fn apply_heartbeat(&mut self, base_url: String, res: Result<HeartbeatResponse, LicenseError>) {
        let now = chrono::Utc::now();
        match res {
            Ok(resp) => {
                let mut rec = self.store.load().unwrap_or_default();
                rec.install_id = self.install_id.clone();
                rec.token = resp.token;
                rec.kid = resp.kid;
                rec.tier = resp.tier;
                rec.issued_at = resp.issued_at;
                rec.expires_at = resp.expires_at;
                rec.last_heartbeat_at = now.to_rfc3339();
                rec.last_error = None;
                rec.base_url = base_url;
                if !self.store.save(&rec) {
                    self.last_error = Some("许可状态写入失败".to_string());
                } else {
                    self.last_error = None;
                }
                self.state = LicenseState::evaluate(
                    Some(&rec.token),
                    &self.keys,
                    Some(&self.install_id),
                    now,
                );
                self.next_attempt_at = Some(
                    Instant::now()
                        + Duration::from_secs(HEARTBEAT_INTERVAL_SECS + self.jitter_secs()),
                );
            }
            Err(e) => {
                self.last_error = Some(e.to_string());
                if let Some(mut rec) = self.store.load()
                    && rec.install_id == self.install_id
                {
                    rec.last_error = Some(e.to_string());
                    self.store.save(&rec);
                }
                // 用现有凭证重新判定（可能仍在有效期内 / 宽限期）
                self.state = Self::state_from_store(&self.store, &self.keys, &self.install_id);
                self.next_attempt_at =
                    Some(Instant::now() + Duration::from_secs(HEARTBEAT_RETRY_SECS));
            }
        }
    }
}

impl MarkdApp {
    /// 每帧轮询许可心跳（在 `membership_poll` 之后调用）。
    pub(super) fn license_poll(&mut self, ctx: &egui::Context) {
        self.license.poll(ctx);
    }

    /// 企业能力门控：需要有效许可凭证（或宽限期）且凭证里签发了该项。
    pub(super) fn license_enterprise_allowed(&self, feature_key: &str) -> bool {
        self.license.state().allows_enterprise(feature_key)
    }

    /// 当前许可状态（关于页 / 状态栏展示用，预留）。
    #[allow(dead_code)]
    pub(super) fn license_state(&self) -> &LicenseState {
        self.license.state()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use markd_license::sign::sign_message;
    use markd_license::token::{
        INSTALL_LICENSE_TYP, InstallLicenseClaims, LICENSE_ALG, LICENSE_AUDIENCE, LICENSE_ISSUER,
    };
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use std::collections::BTreeMap;

    /// 内置开发公钥 `test-k1` 对应的测试私钥种子（与 markd-backend 测试种子一致）。
    const SEED: [u8; 32] = [42u8; 32];

    fn install_token(install_id: &str, exp: i64) -> String {
        let mut claims = InstallLicenseClaims {
            iss: LICENSE_ISSUER.into(),
            aud: LICENSE_AUDIENCE.into(),
            sub: install_id.into(),
            tier: "commercial".into(),
            org: Some("Acme".into()),
            features: BTreeMap::new(),
            iat: 0,
            exp,
            jti: "t1".into(),
        };
        claims
            .features
            .insert("team.collab".to_string(), serde_json::json!(true));
        let header = serde_json::json!({"alg": LICENSE_ALG, "typ": INSTALL_LICENSE_TYP, "kid": "test-k1"});
        let h = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&header).unwrap());
        let p = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).unwrap());
        let input = format!("{h}.{p}");
        let sig = sign_message(&SEED, input.as_bytes()).unwrap();
        format!("{input}.{}", URL_SAFE_NO_PAD.encode(sig))
    }

    #[test]
    fn new_without_record_degrades_and_disabled_never_hits_network() {
        let ui = LicenseUi::disabled();
        assert!(!ui.state().is_usable());
        assert!(!ui.state().allows_enterprise("team.collab"));
        assert_eq!(ui.install_id().len(), markd_license::INSTALL_ID_LEN);
    }

    #[test]
    fn apply_heartbeat_saves_record_and_authorizes_enterprise_features() {
        let dir = std::env::temp_dir().join(format!(
            "markd-license-ui-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut ui = LicenseUi::new(&dir);
        assert!(!ui.state().is_usable(), "首次无凭证应为未激活");

        let exp = (chrono::Utc::now() + chrono::Duration::days(7)).timestamp();
        let token = install_token(&ui.install_id(), exp);
        ui.apply_heartbeat(
            "http://127.0.0.1:8080".into(),
            Ok(HeartbeatResponse {
                token,
                kid: "test-k1".into(),
                issued_at: chrono::Utc::now().to_rfc3339(),
                expires_at: "2027-01-01T00:00:00Z".into(),
                tier: "commercial".into(),
                server_time: String::new(),
            }),
        );
        assert!(ui.state().is_authorized());
        assert!(ui.state().allows_enterprise("team.collab"));
        assert!(!ui.state().allows_enterprise("enterprise.sso"));
        assert!(ui.last_error().is_none());

        // 落盘后重新构造：读回同一凭证
        let reloaded = LicenseUi::new(&dir);
        assert!(reloaded.state().is_authorized());
        assert_eq!(reloaded.install_id(), ui.install_id());

        // 网络失败不清掉仍然有效的凭证
        let mut ui2 = LicenseUi::new(&dir);
        ui2.apply_heartbeat(
            "http://127.0.0.1:8080".into(),
            Err(LicenseError::Network("connection refused".into())),
        );
        assert!(ui2.state().is_authorized());
        assert!(ui2.last_error().is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
