//! 构建期信息：发布构建标识（`build_id`）与内置许可公钥。
//!
//! - `MARKD_BUILD_ID`：CI 发布时注入，如 `2026.12.30+a1b2c3d4e5f6`；缺省回落到
//!   `版本+目标三元组+git 短哈希`，保证本地构建也有可追溯的构建标识。
//! - `MARKD_LICENSE_PUBLIC_KEYS`：正式构建注入 `kid:base64[,kid:base64]`；
//!   未设置时使用与后端测试固定种子（`test-k1` / seed `[42; 32]`）配对的开发公钥。

use std::process::Command;

/// 开发 / 测试默认公钥（kid = `test-k1`，对应 `markd-backend` 测试固定 seed `[42; 32]`）。
/// 正式发行构建必须通过 `MARKD_LICENSE_PUBLIC_KEYS` 覆盖为自己的公钥。
const DEV_PUBLIC_KEYS: &str = "test-k1:GX9rI+FshTLGq8g4+s1ep4m+DHaykgM0A5v6iz02jWE=";

fn main() {
    println!("cargo:rerun-if-env-changed=MARKD_BUILD_ID");
    println!("cargo:rerun-if-env-changed=MARKD_LICENSE_PUBLIC_KEYS");
    println!("cargo:rerun-if-changed=build.rs");

    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let target = std::env::var("TARGET").unwrap_or_else(|_| "unknown".to_string());

    let build_id = std::env::var("MARKD_BUILD_ID")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| {
            let hash = git_short_hash().unwrap_or_else(|| "nogit".to_string());
            format!("{version}+{target}+{hash}")
        });
    println!("cargo:rustc-env=MARKD_LICENSE_BUILD_ID={}", build_id.trim());
    println!("cargo:rustc-env=MARKD_LICENSE_TARGET={target}");

    let keys = std::env::var("MARKD_LICENSE_PUBLIC_KEYS")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| DEV_PUBLIC_KEYS.to_string());
    println!("cargo:rustc-env=MARKD_LICENSE_PUBLIC_KEYS={}", keys.trim());
}

fn git_short_hash() -> Option<String> {
    let out = Command::new("git")
        .args(["rev-parse", "--short=12", "HEAD"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let hash = String::from_utf8(out.stdout).ok()?.trim().to_string();
    if hash.is_empty() { None } else { Some(hash) }
}
