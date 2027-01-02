//! 定位随 crate 分发的 `protoc`。
//!
//! 构建期所需的 `protoc` 由 `protoc-bin-vendored` 提供（Google 官方编译的二进制，
//! 以及 `google/protobuf/*.proto` 等 well-known types），不依赖系统 PATH、
//! `$PROTOC` 环境变量或 `~/.markd-tools` 之类的外部安装目录。

use anyhow::Context;
use std::path::PathBuf;

/// 返回内置 `protoc` 可执行文件路径。
///
/// 二进制位于 cargo registry 中对应平台子 crate 的源码目录内，随 `cargo build`
/// 一起下载与缓存，无需联网（首次拉依赖除外）或额外安装步骤。
pub fn find_protoc() -> anyhow::Result<PathBuf> {
    protoc_bin_vendored::protoc_bin_path()
        .context("protoc-bin-vendored: 当前平台没有内置 protoc 二进制")
}

/// 返回内置 well-known types（`google/protobuf/*.proto`）的 include 目录。
pub fn protoc_include_dir() -> anyhow::Result<PathBuf> {
    protoc_bin_vendored::include_path()
        .context("protoc-bin-vendored: 缺少内置 well-known types include 目录")
}
