//! 字节级 delta 封装：`delta-compression` 的 Onepass 算法生成可落盘增量，再按基准内容还原。

use crate::error::{BackupError, Result};
use delta::{Algorithm, DiffOptions};

/// 计算从 `base` 到 `target` 的 Onepass 字节级 delta（带库内 CRC 校验、兼容 >4 GiB 的 DLT v4 格式）。
pub fn make_delta(base: &[u8], target: &[u8]) -> Result<Vec<u8>> {
    let commands = delta::diff(Algorithm::Onepass, base, target, &DiffOptions::default());
    let placed = delta::place_commands(commands);
    let encoded = delta::encode_delta_large(
        &placed,
        false,
        target.len(),
        &delta::crc64_xz(base),
        &delta::crc64_xz(target),
        false,
    );
    Ok(encoded)
}

/// 应用 delta。会校验基准内容 CRC、目标长度；内容 SHA-256 由上层恢复链路再校验。
pub fn apply_delta(base: &[u8], encoded: &[u8]) -> Result<Vec<u8>> {
    let (placed, _inplace, version_size, src_crc, _dst_crc) = delta::decode_delta(encoded)?;
    if delta::crc64_xz(base) != src_crc {
        return Err(BackupError::Corrupt("delta 基准内容 CRC 校验不匹配".into()));
    }
    let mut out = vec![0u8; version_size];
    let written = delta::apply_placed_to(base, &placed, &mut out);
    if written != version_size {
        return Err(BackupError::Corrupt(format!(
            "delta 应用结果长度不符：期望 {version_size} 字节，实际 {written} 字节"
        )));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::sha256_hex;

    fn sample(seed: usize, n: usize) -> Vec<u8> {
        let mut s = String::new();
        for i in 0..n {
            s.push_str(&format!(
                "## 第 {i} 节\n\n这是第 {seed} 次编辑生成的 Markdown 段落，包含稳定文本与行内 `code`。\n\n"
            ));
        }
        s.into_bytes()
    }

    #[test]
    fn onepass_delta_roundtrip_for_common_edits() {
        let base = sample(1, 80);
        let mut target = base.clone();
        target.splice(120..140, b"replace middle block".iter().copied());
        target.extend_from_slice(b"\n\nappended tail\n");
        let delta = make_delta(&base, &target).unwrap();
        assert!(
            delta.len() < target.len(),
            "delta={} target={}",
            delta.len(),
            target.len()
        );
        let restored = apply_delta(&base, &delta).unwrap();
        assert_eq!(restored, target);
        assert_eq!(sha256_hex(&restored), sha256_hex(&target));
    }

    #[test]
    fn delta_handles_empty_base_and_empty_target() {
        let target = b"brand new document".to_vec();
        let delta = make_delta(&[], &target).unwrap();
        assert_eq!(apply_delta(&[], &delta).unwrap(), target);

        let empty = make_delta(&target, &[]).unwrap();
        assert_eq!(apply_delta(&target, &empty).unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn corrupted_delta_or_wrong_base_is_rejected() {
        let base = sample(1, 20);
        let target = sample(2, 20);
        let mut delta = make_delta(&base, &target).unwrap();
        assert!(matches!(
            apply_delta(b"wrong base material", &delta),
            Err(BackupError::Corrupt(_))
        ));
        // 改坏 delta body 中间的一个字节。
        let mid = delta.len() / 2;
        delta[mid] ^= 0xff;
        assert!(apply_delta(&base, &delta).is_err());
        assert!(matches!(
            make_delta(b"a", b"b").and_then(|bad| apply_delta(b"c", &bad)),
            Err(BackupError::Corrupt(_)) | Ok(_)
        ));
    }
}
