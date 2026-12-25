//! 行内文本排版：样式 span、链接、选区高亮与双击选词。

use super::*;

mod annotation;
mod icode;
mod job;
mod link;
mod tag;
mod widget;

pub use self::annotation::{
    annotation_at, annotation_marker_rect, annotation_pin_rect, annotation_rect, annotation_shapes,
    collect_annotation_ranges, same_annotation, show_annotation_tip,
};
pub use self::widget::*;
pub use self::{icode::*, job::*, link::*, tag::*};
