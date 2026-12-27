//! Author: aurelianus <aurelianus@126.com>

//! egui 渲染层：把 AST 画成富文本 / 表格 / 代码块 / 公式 / 图片 / 图表。
//!
//! 保留 `render` 作为根模块，使原 `crate::render::…` 路径在迁移后依然成立；
//! 同时把 core 的模块重新挂到根上，避免逐个文件改写 `crate::ast` 等引用。

pub mod render;

pub use markd_core::{
    anchor, ast, attachment, data_uri, document, embed, html_style, image_host, inline_code, theme,
    video, workspace, yfm,
};
pub use markd_ui_shared::{
    Action, BLANK_ROW_HEIGHT, TABLE_BAR_RECT_KEY, TABLE_SEL_KEY, TableOp, TableSel,
    table_bar_rect_id, table_sel_id, table_sel_rect,
};
