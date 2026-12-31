//! 本机凭证加密（`~/.markd/cloud/providers.json` 里的 secret 字段）。
//!
//! 设计约束（见 docs/CLOUD_SYNC.md 4.6）：**不使用系统钥匙串 CLI**，避免 macOS 每次读取都弹授权窗；
//! 采用本机密钥文件 + 加密文件。这里用现成依赖（hmac + sha2）实现 encrypt-then-MAC：
//! 密钥流 `K_i = HMAC-SHA256(key, nonce || counter)`，密文与明文异或，再对 `nonce || 密文`
//! 计算 HMAC-SHA256 标签做完整性校验。所有输入都带随机 nonce，同明文两次加密结果不同。

use std::path::Path;

use base64::Engine;
use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::error::{CloudError, Result};
use crate::paths::create_private_dir_all;

type HmacSha256 = Hmac<Sha256>;

pub const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 16;
const TAG_LEN: usize = 32;
const VERSION_PREFIX: &str = "v1:";

/// 读取或创建本机密钥（32 字节），文件权限 0600。
pub fn load_or_create_key(key_file: &Path) -> Result<[u8; KEY_LEN]> {
    if let Ok(bytes) = std::fs::read(key_file) {
        if bytes.len() == KEY_LEN {
            let mut k = [0u8; KEY_LEN];
            k.copy_from_slice(&bytes);
            return Ok(k);
        }
    }
    let key = random_bytes::<KEY_LEN>()?;
    if let Some(parent) = key_file.parent() {
        create_private_dir_all(parent)?;
    }
    std::fs::write(key_file, key)?;
    restrict_permissions(key_file);
    Ok(key)
}

#[cfg(unix)]
pub fn restrict_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
pub fn restrict_permissions(_path: &Path) {}

/// 加密明文，返回 `v1:<base64(nonce || ciphertext || tag)>`。
pub fn seal(key: &[u8; KEY_LEN], plaintext: &[u8]) -> Result<String> {
    let nonce = random_bytes::<NONCE_LEN>()?;
    let ct = xor_keystream(key, &nonce, plaintext);
    let tag = compute_tag(key, &nonce, &ct);
    let mut blob = Vec::with_capacity(NONCE_LEN + ct.len() + TAG_LEN);
    blob.extend_from_slice(&nonce);
    blob.extend_from_slice(&ct);
    blob.extend_from_slice(&tag);
    Ok(format!(
        "{VERSION_PREFIX}{}",
        base64::engine::general_purpose::STANDARD.encode(blob)
    ))
}

/// 解密 `seal` 的输出；格式不对或校验失败返回 [`CloudError::Crypto`]。
pub fn open(key: &[u8; KEY_LEN], sealed: &str) -> Result<Vec<u8>> {
    let b64 = sealed
        .strip_prefix(VERSION_PREFIX)
        .ok_or_else(|| CloudError::Crypto("未知的凭证格式".into()))?;
    let blob = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| CloudError::Crypto(e.to_string()))?;
    if blob.len() < NONCE_LEN + TAG_LEN {
        return Err(CloudError::Crypto("凭证内容过短".into()));
    }
    let (nonce, rest) = blob.split_at(NONCE_LEN);
    let (ct, tag) = rest.split_at(rest.len() - TAG_LEN);
    let expected = compute_tag(key, nonce, ct);
    if !constant_time_eq(&expected, tag) {
        return Err(CloudError::Crypto("凭证校验失败".into()));
    }
    Ok(xor_keystream(key, nonce, ct))
}

fn xor_keystream(key: &[u8; KEY_LEN], nonce: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut counter: u32 = 0;
    let mut pos = 0;
    while pos < data.len() {
        let mut mac = HmacSha256::new_from_slice(key).expect("HMAC 接受任意长度密钥");
        mac.update(nonce);
        mac.update(&counter.to_be_bytes());
        let block = mac.finalize().into_bytes();
        for b in block.iter() {
            if pos >= data.len() {
                break;
            }
            out.push(data[pos] ^ b);
            pos += 1;
        }
        counter = counter.wrapping_add(1);
    }
    out
}

fn compute_tag(key: &[u8; KEY_LEN], nonce: &[u8], ct: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC 接受任意长度密钥");
    mac.update(b"markd-cloud-secret-v1");
    mac.update(nonce);
    mac.update(ct);
    mac.finalize().into_bytes().to_vec()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// 读取系统随机源；失败时退回到时间 + 进程 id 的可预测混合（仅测试环境可能发生）。
fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let mut buf = [0u8; N];
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            if f.read_exact(&mut buf).is_ok() {
                return Ok(buf);
            }
        }
    }
    // Windows / 兜底：用 rand 不引入新依赖，走 uuid v4 的随机源（getrandom）。
    let mut filled = 0;
    while filled < N {
        let u = uuid::Uuid::new_v4();
        let bytes = u.as_bytes();
        let take = (N - filled).min(bytes.len());
        buf[filled..filled + take].copy_from_slice(&bytes[..take]);
        filled += take;
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_open_roundtrip_and_tamper_detection() {
        let key = [7u8; KEY_LEN];
        let sealed = seal(&key, b"super-secret-password").unwrap();
        assert!(sealed.starts_with("v1:"));
        assert_ne!(seal(&key, b"super-secret-password").unwrap(), sealed);
        assert_eq!(open(&key, &sealed).unwrap(), b"super-secret-password");

        // 篡改密文
        let mut blob = base64::engine::general_purpose::STANDARD
            .decode(sealed.strip_prefix("v1:").unwrap())
            .unwrap();
        let mid = blob.len() / 2;
        blob[mid] ^= 0x01;
        let tampered = format!(
            "v1:{}",
            base64::engine::general_purpose::STANDARD.encode(blob)
        );
        assert!(open(&key, &tampered).is_err());

        // 错误密钥
        let other = [8u8; KEY_LEN];
        assert!(open(&other, &sealed).is_err());

        // 非法格式
        assert!(open(&key, "plain").is_err());
        assert!(open(&key, "v1:AAAA").is_err());
    }

    #[test]
    fn long_plaintext_spans_multiple_keystream_blocks() {
        let key = [1u8; KEY_LEN];
        let data: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        let sealed = seal(&key, &data).unwrap();
        assert_eq!(open(&key, &sealed).unwrap(), data);
    }
}
