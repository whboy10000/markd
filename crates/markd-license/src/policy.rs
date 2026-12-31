//! 许可状态判定与降级策略。
//!
//! 判定规则：
//! - 凭证验签通过、未过期、`sub == install_id` → [`LicenseState::Authorized`]；
//! - 凭证验签通过但已过期，仍在 [`GRACE_DAYS`] 天宽限期内 → [`LicenseState::Grace`]（功能照常）；
//! - 无凭证 / 验签失败 / 超出宽限期 → [`LicenseState::Degraded`]（企业能力关闭）。

use chrono::{DateTime, Duration, Utc};

use crate::keys::KeySet;
use crate::token::{InstallLicenseClaims, decode_install_license};

/// 离线宽限期：凭证过期后仍可正常使用多少天。
pub const GRACE_DAYS: i64 = 14;

/// 需要许可凭证显式授权的企业能力（社区版全部关闭）。
pub const ENTERPRISE_FEATURES: &[&str] = &[
    "team.collab",
    "enterprise.sso",
    "enterprise.audit",
    "enterprise.on_premise",
];

/// 许可状态。
#[derive(Debug, Clone, PartialEq)]
pub enum LicenseState {
    /// 凭证有效。
    Authorized(InstallLicenseClaims),
    /// 凭证已过期但仍在宽限期内（功能照常，仅提示续期）。
    Grace {
        claims: InstallLicenseClaims,
        expired_at: DateTime<Utc>,
        grace_until: DateTime<Utc>,
    },
    /// 无有效凭证，进入降级状态。
    Degraded { reason: DegradeReason },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DegradeReason {
    /// 尚未有过心跳 / 本地没有凭证。
    NoLicense,
    /// 凭证无效（验签失败 / 账号绑定不符 / 格式错误）。
    Invalid(String),
    /// 宽限期也已过。
    GraceExpired { expired_at: DateTime<Utc> },
}

impl LicenseState {
    /// 按本地凭证判定当前状态。
    pub fn evaluate(
        token: Option<&str>,
        keys: &KeySet,
        expected_install: Option<&str>,
        now: DateTime<Utc>,
    ) -> Self {
        let Some(token) = token.map(str::trim).filter(|t| !t.is_empty()) else {
            return Self::Degraded {
                reason: DegradeReason::NoLicense,
            };
        };
        let claims = match decode_install_license(token, keys, expected_install) {
            Ok(claims) => claims,
            Err(e) => {
                return Self::Degraded {
                    reason: DegradeReason::Invalid(e.to_string()),
                };
            }
        };
        let expired_at = DateTime::<Utc>::from_timestamp(claims.exp, 0).unwrap_or(now);
        if now.timestamp() <= claims.exp {
            return Self::Authorized(claims);
        }
        let grace_until = expired_at + Duration::days(GRACE_DAYS);
        if now <= grace_until {
            Self::Grace {
                claims,
                expired_at,
                grace_until,
            }
        } else {
            Self::Degraded {
                reason: DegradeReason::GraceExpired { expired_at },
            }
        }
    }

    /// 是否持有有效（未过期）凭证。
    pub fn is_authorized(&self) -> bool {
        matches!(self, LicenseState::Authorized(_))
    }

    /// 是否仍可正常使用（有效或处于宽限期）。
    pub fn is_usable(&self) -> bool {
        !matches!(self, LicenseState::Degraded { .. })
    }

    pub fn claims(&self) -> Option<&InstallLicenseClaims> {
        match self {
            LicenseState::Authorized(c) | LicenseState::Grace { claims: c, .. } => Some(c),
            LicenseState::Degraded { .. } => None,
        }
    }

    /// 授权层级（`community` / `commercial` / `enterprise`）；降级时视为 `community`。
    pub fn tier(&self) -> &str {
        self.claims()
            .map(|c| c.tier.as_str())
            .filter(|t| !t.is_empty())
            .unwrap_or("community")
    }

    /// 展示用状态标签。
    pub fn label(&self) -> String {
        match self {
            LicenseState::Authorized(_) => "已授权".to_string(),
            LicenseState::Grace { grace_until, .. } => {
                format!("宽限期（至 {}）", grace_until.format("%Y-%m-%d"))
            }
            LicenseState::Degraded { reason } => match reason {
                DegradeReason::NoLicense => "未激活".to_string(),
                DegradeReason::Invalid(_) => "凭证无效".to_string(),
                DegradeReason::GraceExpired { .. } => "已降级为社区版".to_string(),
            },
        }
    }

    /// 某项企业能力当前是否可用：必须处于有效 / 宽限期，且凭证里显式签发了该项。
    pub fn allows_enterprise(&self, feature_key: &str) -> bool {
        if !ENTERPRISE_FEATURES.contains(&feature_key) {
            return false;
        }
        self.claims()
            .map(|c| c.has_feature(feature_key))
            .unwrap_or(false)
    }

    /// 功能门控总入口：企业能力走许可凭证校验，其他功能不受许可状态影响（返回 `true`）。
    pub fn allows(&self, feature_key: &str) -> bool {
        if ENTERPRISE_FEATURES.contains(&feature_key) {
            self.allows_enterprise(feature_key)
        } else {
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::KeySet;
    use crate::token::test_support::{sign_install_token, test_claims};
    use crate::sign::public_key_from_seed;

    const SEED: [u8; 32] = [42u8; 32];
    const INSTALL: &str = "0123456789abcdef0123456789abcdef";

    fn keyset() -> KeySet {
        KeySet::from_pairs([("test-k1".to_string(), public_key_from_seed(&SEED).unwrap())])
    }

    #[test]
    fn valid_token_is_authorized_and_enterprise_enabled() {
        let now = Utc::now();
        let claims = test_claims(INSTALL, (now + Duration::days(7)).timestamp());
        let token = sign_install_token(&SEED, "test-k1", &claims);
        let state = LicenseState::evaluate(Some(&token), &keyset(), Some(INSTALL), now);
        assert!(state.is_authorized());
        assert!(state.is_usable());
        assert_eq!(state.tier(), "commercial");
        assert_eq!(state.label(), "已授权");
        assert!(state.allows_enterprise("team.collab"));
        assert!(!state.allows_enterprise("enterprise.sso"));
        // 非企业能力始终放行
        assert!(state.allows("export.pdf"));
        assert!(!state.allows("team.collab") || state.allows_enterprise("team.collab"));
    }

    #[test]
    fn expired_token_within_grace_is_usable_but_after_grace_degrades() {
        let now = Utc::now();
        let exp = (now - Duration::days(2)).timestamp();
        let token = sign_install_token(&SEED, "test-k1", &test_claims(INSTALL, exp));
        let state = LicenseState::evaluate(Some(&token), &keyset(), Some(INSTALL), now);
        assert!(matches!(state, LicenseState::Grace { .. }));
        assert!(state.is_usable());
        assert!(state.allows_enterprise("team.collab"));
        assert!(state.label().starts_with("宽限期"));

        let too_late = now + Duration::days(GRACE_DAYS);
        let degraded = LicenseState::evaluate(Some(&token), &keyset(), Some(INSTALL), too_late);
        assert!(matches!(
            degraded,
            LicenseState::Degraded {
                reason: DegradeReason::GraceExpired { .. }
            }
        ));
        assert!(!degraded.allows_enterprise("team.collab"));
        assert!(degraded.allows("export.pdf"));
        assert_eq!(degraded.tier(), "community");
    }

    #[test]
    fn missing_or_invalid_token_degrades_and_closes_enterprise_features() {
        let now = Utc::now();
        let none = LicenseState::evaluate(None, &keyset(), Some(INSTALL), now);
        assert!(matches!(
            none,
            LicenseState::Degraded {
                reason: DegradeReason::NoLicense
            }
        ));
        assert_eq!(none.label(), "未激活");
        assert!(!none.allows_enterprise("team.collab"));

        let other_install = LicenseState::evaluate(
            Some(&sign_install_token(
                &SEED,
                "test-k1",
                &test_claims("other-install", (now + Duration::days(1)).timestamp()),
            )),
            &keyset(),
            Some(INSTALL),
            now,
        );
        assert!(matches!(
            other_install,
            LicenseState::Degraded {
                reason: DegradeReason::Invalid(_)
            }
        ));

        let garbage = LicenseState::evaluate(Some("garbage"), &keyset(), Some(INSTALL), now);
        assert!(matches!(garbage, LicenseState::Degraded { .. }));
    }
}
