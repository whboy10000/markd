//! Author: aurelianus <aurelianus@126.com>

//! 字体子系统，独立成 crate 方便其他调用方复用。
//!
//! - [`fonts`]：扫描系统字体目录、注册随包内置的 JetBrains Mono，构造完整的
//!   egui `FontDefinitions`（正文链 / 代码链 / 粗体 / 标题组合字族 / 思维导图具名字族）。
//! - [`font_download`]：把阿里巴巴普惠体 3.0 从公共 CDN 拉到本地缓存目录并校验 SHA-256。
//!
//! 只依赖 `egui`（字体定义本身就是 egui 的类型）与网络/校验相关的 `ureq`、`sha2`、
//! `memmap2`，不依赖任何 UI 层或平台层 crate。
//!
//! 典型用法：
//!
//! ```no_run
//! let ctx = egui::Context::default();
//! // 启动时装一次字体。
//! markd_core_font::fonts::install(&ctx);
//! // 普惠体缺失时在后台线程按需下载，校验通过后自动重新注册。
//! if !markd_core_font::fonts::puhuiti_available() {
//!     let mut noop = |_: usize, _: u64, _: u64| {};
//!     let _ = markd_core_font::font_download::download_and_install(&ctx, &mut noop);
//! }
//! ```

pub mod font_download;
pub mod fonts;
