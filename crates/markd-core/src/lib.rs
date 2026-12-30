//! Author: aurelianus <aurelianus@126.com>

//! 数据与逻辑层门面：把各子 crate 的模块重新挂到本 crate 根，
//! 上层仍可沿用 `markd_core::ast`、`markd_core::theme` 等路径。
//! 该层不依赖 eframe/窗口，可被 UI、平台集成等上层 crate 复用。

pub use markd_core_ast::{anchor, ast, code_mask, html_style, inline_code, percent_decode, yfm};
pub use markd_core_backup as backup;
pub use markd_core_command::command;
pub use markd_core_document::{document, embed, video};
pub use markd_core_export::{export, pdf};
pub use markd_core_media::{attachment, data_uri, image_host, workspace};
pub use markd_core_net as net;
pub use markd_core_pandoc::{engine, pandoc};
pub use markd_core_remote::remote;
pub use markd_core_theme::theme;
