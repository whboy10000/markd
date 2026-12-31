//! 内置公钥集：按 `kid` 索引的 Ed25519 公钥，负责验签。
//!
//! 公钥由 `build.rs` 注入（`MARKD_LICENSE_PUBLIC_KEYS=kid:base64[,kid:base64]`），
//! 客户端只持有公钥，无法伪造凭证；私钥只存在于服务端。

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use ring::signature;

use crate::LicenseError;
use crate::build_info::PUBLIC_KEYS;

/// 一组用于验签的 Ed25519 公钥（`kid → 32 字节公钥`）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeySet {
    keys: BTreeMap<String, [u8; 32]>,
}

impl KeySet {
    /// 解析 `kid:base64[,kid:base64]` 形式的公钥集。
    pub fn parse(spec: &str) -> Result<Self, LicenseError> {
        let mut keys = BTreeMap::new();
        for entry in spec.split(',') {
            let entry = entry.trim();
            if entry.is_empty() {
                continue;
            }
            let (kid, b64) = entry.split_once(':').ok_or_else(|| {
                LicenseError::InvalidKey(format!("公钥条目缺少 `kid:` 前缀：{entry}"))
            })?;
            let kid = kid.trim();
            if kid.is_empty() {
                return Err(LicenseError::InvalidKey("公钥条目的 kid 为空".into()));
            }
            let bytes = decode_32(b64.trim()).ok_or_else(|| {
                LicenseError::InvalidKey(format!("公钥 {kid} 不是 32 字节 base64"))
            })?;
            keys.insert(kid.to_string(), bytes);
        }
        if keys.is_empty() {
            return Err(LicenseError::InvalidKey("公钥集为空".into()));
        }
        Ok(Self { keys })
    }

    /// 编译期内置的公钥集。
    pub fn embedded() -> Self {
        Self::parse(PUBLIC_KEYS).unwrap_or_else(|_| Self {
            keys: BTreeMap::new(),
        })
    }

    /// 直接由 `(kid, 公钥字节)` 构造（测试 / CLI 用）。
    pub fn from_pairs(pairs: impl IntoIterator<Item = (String, [u8; 32])>) -> Self {
        Self {
            keys: pairs.into_iter().collect(),
        }
    }

    pub fn get(&self, kid: &str) -> Option<&[u8; 32]> {
        self.keys.get(kid)
    }

    pub fn kids(&self) -> Vec<&str> {
        self.keys.keys().map(String::as_str).collect()
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// 用 `kid` 对应的公钥验证 Ed25519 签名。
    pub fn verify(&self, kid: &str, message: &[u8], signature: &[u8]) -> Result<(), LicenseError> {
        let key = self
            .keys
            .get(kid)
            .ok_or_else(|| LicenseError::UnknownKid(kid.to_string()))?;
        signature::UnparsedPublicKey::new(&signature::ED25519, key.as_slice())
            .verify(message, signature)
            .map_err(|_| LicenseError::BadSignature)
    }
}

/// 解码 32 字节公钥：兼容标准 / URL-safe、带或不带填充的 base64。
fn decode_32(raw: &str) -> Option<[u8; 32]> {
    for engine in [&STANDARD, &STANDARD_NO_PAD, &URL_SAFE, &URL_SAFE_NO_PAD] {
        if let Ok(bytes) = engine.decode(raw)
            && bytes.len() == 32
        {
            let mut out = [0u8; 32];
            out.copy_from_slice(&bytes);
            return Some(out);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multiple_keys_and_rejects_bad_entries() {
        let a = STANDARD.encode([1u8; 32]);
        let b = URL_SAFE_NO_PAD.encode([2u8; 32]);
        let set = KeySet::parse(&format!("k1:{a}, k2:{b}")).unwrap();
        assert_eq!(set.len(), 2);
        assert_eq!(set.kids(), vec!["k1", "k2"]);
        assert_eq!(set.get("k1"), Some(&[1u8; 32]));
        assert_eq!(set.get("k2"), Some(&[2u8; 32]));

        assert!(KeySet::parse("").is_err());
        assert!(KeySet::parse("nocolon").is_err());
        assert!(KeySet::parse("k1:short").is_err());
    }

    #[test]
    fn embedded_key_set_contains_dev_key() {
        let set = KeySet::embedded();
        assert!(set.get("test-k1").is_some(), "开发默认公钥应存在");
    }
}
