//! Author: aurelianus <aurelianus@126.com>

//! egui 界面层门面。
//!
//! 这里用 `pub use` 把各子 crate 的模块重新挂到本 crate 根，
//! 因此 `app` 内仍可沿用 `crate::ast`、`crate::theme`、`crate::render` 等路径。

pub use markd_core::{
    anchor, ast, attachment, code_mask, command, data_uri, document, embed, engine, export,
    html_style, image_host, inline_code, pandoc, pdf, remote, theme, video, workspace, yfm,
};
pub use markd_platform::{file_assoc, macos_open, native_menu};

pub mod app;
pub use markd_ui_acp as acp;
pub use markd_ui_clipboard::clipboard;
pub use markd_ui_editor::{editor, find, sidebar};
pub use markd_ui_features::features;
pub use markd_ui_icons::icons;
pub use markd_ui_image_insert::{image_insert, optimize};
pub use markd_ui_livetable as livetable;
pub use markd_ui_mermaid as mermaid;
pub use markd_ui_render::render;
pub use markd_ui_settings::settings;
pub use markd_ui_terminal::terminal;

/// 打开文档的分阶段耗时探针，`MARKD_TRACE_OPEN=1` 时打到 stderr。
/// 用来定位「大文档开起来卡在哪一步」，平时只有一次环境变量判断的开销。
#[macro_export]
macro_rules! trace_open {
    ($tag:literal, $elapsed:expr) => {
        if std::env::var_os("MARKD_TRACE_OPEN").is_some() {
            eprintln!("OPEN {} {:.1}ms", $tag, $elapsed.as_secs_f64() * 1000.0);
        }
    };
}
