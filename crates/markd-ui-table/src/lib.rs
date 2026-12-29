//! Markd 表格领域 UI crate。
//!
//! 把「表格」这一内容域从渲染层与编辑器状态机中独立出来，供
//! `markd-ui-render`、`markd-ui-editor`、`markd-ui` 共同依赖：
//!
//! - [`config`]：显示配置、可见性与主题配色；
//! - [`geometry`]：列宽、拖拽、网格线、吸顶表头与外框；
//! - [`bar`]：快捷工具条、齿轮设置浮层、边缘加号与 TSV；
//! - [`image`]：表格转图片 SVG 生成器；
//! - [`ops`]：与编辑器状态无关的纯表格数据操作（行列操作、源码重建、CSV/TSV 解析）。

pub(crate) use markd_core::{ast, document, export, html_style, theme, workspace};

pub mod bar;
pub mod config;
pub mod geometry;
pub mod image;
pub mod ops;

pub use bar::{
    TABLE_BAR_RECT_KEY, TableBarIcon, TableBarOut, TableFloatParams, dismiss_table_settings_pop, table_float_bar,
    table_bar_rect_id, table_caption_ui, table_edge_plus_menu, table_tsv,
};
pub use config::{
    TableDisplayConfig, TablePalette, apply_table_scroll_style, set_table_bar_visible, set_table_display, table_bar_visible,
    table_cell_fill, table_display, table_fold_is_partial, table_palette, table_text_size,
    table_visible_data_rows_for,
};
pub use geometry::{
    TABLE_HSCROLL_COL_THRESHOLD, TABLE_MIN_COL_WIDTH, TableColDrag, TableResizeOutcome,
    normalize_table_row_rects, table_scroll_content_width,
    paint_table_grid_lines, paint_table_rounded_frame, paint_table_sticky_header,
    table_col_drag_widths, table_col_resize_busy, table_column_resize_ui, table_column_widths,
    table_column_widths_weighted, table_partial_footer,
};
pub use image::table_image_svg;
