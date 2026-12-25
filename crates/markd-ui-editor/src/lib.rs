//! Author: aurelianus <aurelianus@126.com>

//! 编辑器子系统：Hybrid View 编辑器、查找替换与文件/大纲侧栏。
//!
//! 渲染层与共享类型以模块形式重新挂到根上，保持 `crate::render`、
//! `crate::ast` 等原有路径不变。

pub mod editor;
pub mod find;
pub mod sidebar;

pub use markd_core::{
    anchor, ast, attachment, document, export, html_style, image_host, inline_code, pandoc, pdf, theme, video,
    workspace,
};
pub use markd_ui_clipboard::clipboard;
pub use markd_ui_icons::icons;
pub use markd_ui_render::render;
pub use markd_ui_shared::{TableOp, TableSel, table_sel_rect};
