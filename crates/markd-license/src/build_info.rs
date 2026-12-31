//! 构建期元信息（由 `build.rs` 注入）。

/// 当前二进制的构建标识：CI 发布时是 `版本+提交`，本地构建是 `版本+目标三元组+git 短哈希`。
pub const BUILD_ID: &str = env!("MARKD_LICENSE_BUILD_ID");

/// 当前二进制的目标三元组（如 `aarch64-apple-darwin`）。
pub const TARGET: &str = env!("MARKD_LICENSE_TARGET");

/// 编译期内置的许可公钥集（`kid:base64[,kid:base64]`）。
pub const PUBLIC_KEYS: &str = env!("MARKD_LICENSE_PUBLIC_KEYS");

/// 编译期版本号（`CARGO_PKG_VERSION`）。
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// 操作系统名：`macos` / `windows` / `linux` / 其他目标三元组首段。
pub fn os() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "other"
    }
}

/// CPU 架构名：`aarch64` / `x86_64` / 其他。
pub fn arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else if cfg!(target_arch = "x86") {
        "x86"
    } else {
        "other"
    }
}
