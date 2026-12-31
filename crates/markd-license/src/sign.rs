//! Ed25519 签名 / 验签工具（CLI 工具与测试共用）。
//!
//! 客户端只做验签（见 [`crate::keys::KeySet::verify`]）；这里的签名能力供
//! `markd-license-tool`（发布包签名、生成密钥、签发测试凭证）与单元测试使用。

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{Ed25519KeyPair, KeyPair};

use crate::LicenseError;

/// 生成一把新的 Ed25519 私钥 seed（32 字节随机）。
pub fn generate_seed() -> Result<[u8; 32], LicenseError> {
    let rng = SystemRandom::new();
    let mut seed = [0u8; 32];
    rng.fill(&mut seed)
        .map_err(|_| LicenseError::InvalidKey("系统随机源不可用".into()))?;
    Ok(seed)
}

/// 由 seed 推导 32 字节公钥。
pub fn public_key_from_seed(seed: &[u8; 32]) -> Result<[u8; 32], LicenseError> {
    let pair = Ed25519KeyPair::from_seed_unchecked(seed)
        .map_err(|_| LicenseError::InvalidKey("Ed25519 seed 无效".into()))?;
    let pubkey = pair.public_key().as_ref();
    let mut out = [0u8; 32];
    out.copy_from_slice(pubkey);
    Ok(out)
}

/// 用 seed 对 `message` 签名，返回 64 字节签名。
pub fn sign_message(seed: &[u8; 32], message: &[u8]) -> Result<Vec<u8>, LicenseError> {
    let pair = Ed25519KeyPair::from_seed_unchecked(seed)
        .map_err(|_| LicenseError::InvalidKey("Ed25519 seed 无效".into()))?;
    Ok(pair.sign(message).as_ref().to_vec())
}

/// 解析私钥 seed：64 位 hex，或 base64（标准 / URL-safe，可带填充）。
pub fn parse_seed(raw: &str) -> Result<[u8; 32], LicenseError> {
    let s = raw.trim();
    if s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit()) {
        let mut out = [0u8; 32];
        for (i, chunk) in s.as_bytes().chunks(2).enumerate() {
            let hex = std::str::from_utf8(chunk)
                .map_err(|_| LicenseError::InvalidKey("hex 解析失败".into()))?;
            out[i] = u8::from_str_radix(hex, 16)
                .map_err(|_| LicenseError::InvalidKey("hex 解析失败".into()))?;
        }
        return Ok(out);
    }
    for engine in [&STANDARD, &STANDARD_NO_PAD, &URL_SAFE, &URL_SAFE_NO_PAD] {
        if let Ok(bytes) = engine.decode(s) {
            if bytes.len() == 32 {
                let mut out = [0u8; 32];
                out.copy_from_slice(&bytes);
                return Ok(out);
            }
            return Err(LicenseError::InvalidKey(format!(
                "私钥长度需为 32 字节，实际 {} 字节",
                bytes.len()
            )));
        }
    }
    Err(LicenseError::InvalidKey(
        "私钥需为 base64 或 hex 的 32 字节 seed".into(),
    ))
}

pub fn seed_to_base64(seed: &[u8; 32]) -> String {
    STANDARD.encode(seed)
}

pub fn seed_to_hex(seed: &[u8; 32]) -> String {
    seed.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn public_key_to_base64(pubkey: &[u8; 32]) -> String {
    STANDARD.encode(pubkey)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::KeySet;

    #[test]
    fn sign_and_verify_round_trip() {
        let seed = generate_seed().unwrap();
        let pubkey = public_key_from_seed(&seed).unwrap();
        let set = KeySet::from_pairs([("k1".to_string(), pubkey)]);
        let sig = sign_message(&seed, b"hello").unwrap();
        assert_eq!(sig.len(), 64);
        set.verify("k1", b"hello", &sig).unwrap();
        assert!(set.verify("k1", b"tampered", &sig).is_err());
        assert!(set.verify("k2", b"hello", &sig).is_err());
    }

    #[test]
    fn seed_parsing_accepts_hex_and_base64() {
        let hex = "07".repeat(32);
        assert_eq!(parse_seed(&hex).unwrap(), [7u8; 32]);
        assert_eq!(parse_seed(&seed_to_base64(&[7u8; 32])).unwrap(), [7u8; 32]);
        assert!(parse_seed("short").is_err());
    }

    #[test]
    fn test_seed_matches_embedded_dev_public_key() {
        // 后端测试固定种子 [42; 32] ↔ 内置开发公钥 test-k1
        let pubkey = public_key_from_seed(&[42u8; 32]).unwrap();
        let set = KeySet::embedded();
        assert_eq!(set.get("test-k1"), Some(&pubkey));
    }
}
