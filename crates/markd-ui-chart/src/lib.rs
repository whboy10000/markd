//! Author: aurelianus <aurelianus@126.com>

//! Mermaid 图表渲染、面板外框与下拉模板。
//!
//! 所有图表都用 egui 画布直接绘制，不依赖外部渲染器。

pub mod diagram;
pub mod frames;
pub mod templates;

pub use markd_core_theme::theme;
pub use templates::MERMAID_TEMPLATES;
