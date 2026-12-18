//! 原生思维导图（```mindmap 围栏）。
//!
//! 正文是缩进大纲，样式指令写成 `@style` / `@pos` / `@watermark` 行，
//! 不再依赖 Mermaid 语法；旧文档里的 `%% markd-*` 仍可读取。
//!
//! 性能上的两个关键点：
//! 1. 布局只在源码/字体/主题变化时重算，且以「子树指纹」为单位缓存——改一个
//!    节点只重算它所在的分支，其它分支直接拿上一次的相对布局；
//! 2. 绘制直接走 `egui::Painter`，并按当前视口裁剪节点与连线。没有 Label/Button
//!    这些即时模式 Widget，也没有持续 `request_repaint`：静止时这一块不产生
//!    额外帧。
//!
//! 模块划分：
//! - `enums` / `palette` / `skeleton` / `shape` / `font` / `style`：样式与模型定义；
//! - `codec` / `model`：源码指令编解码与大纲解析；
//! - `layout*`：布局计算与缓存；
//! - `geometry` / `paint_*` / `paint`：画布绘制；
//! - `svg*` / `export`：SVG 导出与位图编码。

mod prelude;

mod canvas;
mod canvas_types;
mod codec;
mod enums;
mod export;
mod font;
mod geometry;
mod layout;
mod layout_cache;
mod layout_extra;
pub mod marks;
mod model;
mod paint;
mod paint_basic;
mod paint_bracket;
mod paint_connections;
mod paint_helpers;
mod paint_skeleton;
mod paint_style;
mod palette;
pub mod ri_icons;
pub mod ri_path;
mod shape;
mod skeleton;
mod style;
mod svg;
mod svg_conn;

pub use canvas::*;
pub use canvas_types::*;
pub use codec::*;
pub use enums::*;
pub use export::*;
pub use font::*;
pub use geometry::*;
pub use layout::*;
pub use layout_cache::*;
pub use layout_extra::*;
pub use marks::*;
pub use model::*;
pub use paint::*;
pub use paint_basic::*;
pub use paint_bracket::*;
pub use paint_connections::*;
pub use paint_helpers::*;
pub use paint_skeleton::*;
pub use paint_style::*;
pub use palette::*;
pub use ri_icons::*;
pub use ri_path::*;
pub use shape::*;
pub use skeleton::*;
pub use style::*;
pub use svg::*;
pub use svg_conn::*;

#[cfg(test)]
mod tests;
