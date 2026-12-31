//! 安装许可凭证：与后端 `markd-backend-service` 的 `InstallLicenseClaims` 一一对应的
//! compact JWS（`header.payload.signature`，EdDSA / Ed25519，base64url 无填充）。
//!
//! 载荷只用于「证明当前安装仍满足许可条件」+ 企业能力开关，不放任何敏感信息。

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::keys::KeySet;
use crate::LicenseError;

pub const LICENSE_ISSUER: &str = "markd-backend";
pub const LICENSE_AUDIENCE: &str = "markd-desktop";
/// 安装许可凭证的 `typ`（与会员 License 的 `markd-ent+license` 区分）。
pub const INSTALL_LICENSE_TYP: &str = "markd-install+license";
pub const LICENSE_ALG: &str = "EdDSA";

/// 安装许可凭证载荷。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstallLicenseClaims {
    pub iss: String,
    pub aud: String,
    /// 绑定到的安装标识（`install_id`）。
    pub sub: String,
    /// 授权层级：`community`（非商业 / 社区版）/ `commercial` / `enterprise`。
    #[serde(default)]
    pub tier: String,
    /// 商业授权主体名称（可选）。
    #[serde(default)]
    pub org: Option<String>,
    /// 企业能力开关：`team.collab` / `enterprise.sso` / `enterprise.audit` / `enterprise.on_premise`
    /// （`true` 表示已授权；未列出的按未授权处理）。
    #[serde(default)]
    pub features: BTreeMap<String, Value>,
    #[serde(default)]
    pub iat: i64,
    #[serde(default)]
    pub exp: i64,
    #[serde(default)]
    pub jti: String,
}

impl InstallLicenseClaims {
    /// 某项企业能力是否在凭证里被显式开启。
    pub fn has_feature(&self, feature_key: &str) -> bool {
        self.features
            .get(feature_key)
            .map(|v| match v {
                Value::Bool(b) => *b,
                Value::Number(n) => n.as_i64().unwrap_or(0) > 0,
                _ => false,
            })
            .unwrap_or(false)
    }

    /// 凭证到期时间（UTC）。
    pub fn expires_at(&self) -> Option<DateTime<Utc>> {
        DateTime::<Utc>::from_timestamp(self.exp, 0)
    }
}

#[derive(Debug, Clone, Deserialize)]
struct Header {
    alg: String,
    #[serde(default)]
    typ: String,
    #[serde(default)]
    kid: String,
}

/// 校验安装许可凭证：格式 → 头部 → 签名 → 声明（iss / aud / sub）→ 过期。
pub fn verify_install_license(
    token: &str,
    keys: &KeySet,
    expected_install: Option<&str>,
    now: DateTime<Utc>,
) -> Result<InstallLicenseClaims, LicenseError> {
    let claims = decode_install_license(token, keys, expected_install)?;
    if now.timestamp() > claims.exp {
        return Err(LicenseError::Expired);
    }
    Ok(claims)
}

/// 解析并验签安装许可凭证（**允许过期**：过期后由 [`crate::policy`] 判断宽限期）。
pub fn decode_install_license(
    token: &str,
    keys: &KeySet,
    expected_install: Option<&str>,
) -> Result<InstallLicenseClaims, LicenseError> {
    let mut parts = token.split('.');
    let (Some(h), Some(p), Some(s), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(LicenseError::Malformed);
    };

    let header: Header = decode_json(h)?;
    if header.alg != LICENSE_ALG || header.typ != INSTALL_LICENSE_TYP {
        return Err(LicenseError::Malformed);
    }

    let sig = URL_SAFE_NO_PAD
        .decode(s)
        .map_err(|_| LicenseError::Malformed)?;
    let signing_input = format!("{h}.{p}");
    keys.verify(&header.kid, signing_input.as_bytes(), &sig)?;

    let claims: InstallLicenseClaims = decode_json(p)?;
    if claims.iss != LICENSE_ISSUER {
        return Err(LicenseError::IssuerMismatch);
    }
    if claims.aud != LICENSE_AUDIENCE {
        return Err(LicenseError::AudienceMismatch);
    }
    if let Some(install) = expected_install
        && claims.sub != install
    {
        return Err(LicenseError::SubjectMismatch);
    }
    Ok(claims)
}

fn decode_json<T: for<'de> Deserialize<'de>>(b64: &str) -> Result<T, LicenseError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(b64)
        .map_err(|_| LicenseError::Malformed)?;
    serde_json::from_slice(&bytes).map_err(|_| LicenseError::Malformed)
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use crate::sign::sign_message;

    /// 测试用固定种子（与 `markd-backend` 测试固定 seed 一致）。
    pub const TEST_SEED: [u8; 32] = [42u8; 32];
    pub const TEST_KID: &str = "test-k1";

    pub fn b64_json<T: Serialize>(v: &T) -> String {
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(v).unwrap())
    }

    /// 构造测试载荷：开启 `team.collab`，层级 `commercial`。
    pub fn test_claims(install: &str, exp: i64) -> InstallLicenseClaims {
        let mut features = BTreeMap::new();
        features.insert("team.collab".to_string(), serde_json::json!(true));
        InstallLicenseClaims {
            iss: LICENSE_ISSUER.into(),
            aud: LICENSE_AUDIENCE.into(),
            sub: install.into(),
            tier: "commercial".into(),
            org: Some("Acme".into()),
            features,
            iat: 0,
            exp,
            jti: "j1".into(),
        }
    }

    /// 按后端 `LicenseSigner::sign_install` 相同格式签发测试凭证。
    pub fn sign_install_token(seed: &[u8; 32], kid: &str, claims: &InstallLicenseClaims) -> String {
        sign_install_token_with_typ(seed, kid, INSTALL_LICENSE_TYP, claims)
    }

    pub fn sign_install_token_with_typ(
        seed: &[u8; 32],
        kid: &str,
        typ: &str,
        claims: &InstallLicenseClaims,
    ) -> String {
        let header = b64_json(&serde_json::json!({
            "alg": LICENSE_ALG,
            "typ": typ,
            "kid": kid,
        }));
        let payload = b64_json(claims);
        let input = format!("{header}.{payload}");
        let sig = sign_message(seed, input.as_bytes()).unwrap();
        format!("{input}.{}", URL_SAFE_NO_PAD.encode(sig))
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;
    use crate::sign::public_key_from_seed;

    fn keyset() -> KeySet {
        KeySet::from_pairs([(TEST_KID.to_string(), public_key_from_seed(&TEST_SEED).unwrap())])
    }

    #[test]
    fn verify_roundtrip_and_feature_lookup() {
        let now = Utc::now();
        let exp = (now + chrono::Duration::days(7)).timestamp();
        let token = sign_install_token(&TEST_SEED, TEST_KID, &test_claims("abc", exp));
        let got = verify_install_license(&token, &keyset(), Some("abc"), now).unwrap();
        assert_eq!(got.sub, "abc");
        assert_eq!(got.tier, "commercial");
        assert!(got.has_feature("team.collab"));
        assert!(!got.has_feature("enterprise.sso"));
        assert_eq!(got.expires_at().unwrap().timestamp(), exp);
    }

    #[test]
    fn tampered_payload_and_wrong_typ_are_rejected() {
        let now = Utc::now();
        let exp = (now + chrono::Duration::days(7)).timestamp();
        let token = sign_install_token(&TEST_SEED, TEST_KID, &test_claims("abc", exp));
        let mut parts: Vec<&str> = token.split('.').collect();

        let forged = b64_json(&test_claims("evil", exp));
        parts[1] = &forged;
        let forged_token = parts.join(".");
        assert_eq!(
            verify_install_license(&forged_token, &keyset(), None, now).unwrap_err(),
            LicenseError::BadSignature
        );

        // 会员 License 的 typ 不被安装凭证接受
        let wrong_typ =
            sign_install_token_with_typ(&TEST_SEED, TEST_KID, "markd-ent+license", &test_claims("abc", exp));
        assert_eq!(
            verify_install_license(&wrong_typ, &keyset(), None, now).unwrap_err(),
            LicenseError::Malformed
        );
    }

    #[test]
    fn expired_subject_and_unknown_kid_are_rejected() {
        let now = Utc::now();
        let token = sign_install_token(
            &TEST_SEED,
            TEST_KID,
            &test_claims("abc", (now - chrono::Duration::seconds(1)).timestamp()),
        );
        assert_eq!(
            verify_install_license(&token, &keyset(), None, now).unwrap_err(),
            LicenseError::Expired
        );
        // 允许过期解析：decode 仍能拿到载荷
        assert_eq!(decode_install_license(&token, &keyset(), Some("abc")).unwrap().sub, "abc");

        let valid = sign_install_token(
            &TEST_SEED,
            TEST_KID,
            &test_claims("abc", (now + chrono::Duration::days(1)).timestamp()),
        );
        assert_eq!(
            verify_install_license(&valid, &keyset(), Some("other"), now).unwrap_err(),
            LicenseError::SubjectMismatch
        );

        let token_other_kid = sign_install_token(
            &TEST_SEED,
            "k9",
            &test_claims("abc", (now + chrono::Duration::days(1)).timestamp()),
        );
        assert_eq!(
            verify_install_license(&token_other_kid, &keyset(), None, now).unwrap_err(),
            LicenseError::UnknownKid("k9".into())
        );

        assert_eq!(
            verify_install_license("not-a-token", &keyset(), None, now).unwrap_err(),
            LicenseError::Malformed
        );
    }
}
