//! 行内文本排版：样式 span、链接、选区高亮与双击选词。

use super::*;

mod annotation;
mod job;
mod link;
mod tag;
mod widget;

pub use self::annotation::{
    annotation_at, annotation_rect, annotation_shapes, collect_annotation_ranges,
    show_annotation_tip,
};
pub use self::widget::*;
pub use self::{job::*, link::*, tag::*};
