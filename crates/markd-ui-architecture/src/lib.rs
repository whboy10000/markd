//! Markd 原生架构图：用 egui 自己画，不依赖 Mermaid 渲染器。
//!
//! 模块边界：
//! - `model`：SlotMap 节点 + Vec 边的数据层；
//! - `geometry`：锚点、命中检测、二次贝塞尔控制点与箭头（纯函数）；
//! - `style`：Mermaid / 思维导图风格的柔和卡片配色；
//! - `canvas`：大 Response 画布、拖拽、平移缩放、从锚点拉连线。
//!
//! 应用外壳（顶部选项卡、右侧抽屉、独立 viewport）留在 `markd-ui`，
//! 这样以后文档里的架构图块也能直接复用本 crate。

mod canvas;
mod chart;
mod codec;
mod export;
mod formula;
mod geometry;
mod glyph;
mod image_codec;
mod map;
mod model;
mod rotate;
mod style;
mod templates;
mod theme;

pub use canvas::*;
pub use chart::*;
mod export_pack;
pub use export::*;
pub use export_pack::*;
pub use formula::*;
pub use geometry::*;
pub use glyph::*;
pub use image_codec::{
    MAX_WIDTH, ProcessedImage, SvgConvertJob, decode_image_uri, process_image, raster_to_svg,
    start_svg_convert, svg_to_data_uri,
};
pub use map::*;
pub use model::*;
pub use rotate::{
    flip_shape, flip_shape_range, rotate_point, rotate_point_by, rotate_shape, rotate_shape_range,
    shape_count,
};
pub use style::*;
pub use templates::*;
pub use theme::*;

#[cfg(test)]
mod tests;
