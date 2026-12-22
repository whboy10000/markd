//! Author: aurelianus <aurelianus@126.com>

//! Mermaid 图表渲染与面板外框。
//!
//! 所有图表都用 egui 画布直接绘制，不依赖外部渲染器。

pub mod diagram;
pub mod frames;

pub use markd_core_theme::theme;
