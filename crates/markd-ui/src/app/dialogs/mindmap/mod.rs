//! 思维导图对话框：配色、标记、形状、间距、骨架画廊与导出卡片。
//!
//! 按界面区域拆分为多个子模块，`dialogs.rs` 仍然通过 `use mindmap::*;` 使用。

use super::*;
use crate::render::{
    BasicStyle, BracketStyle, MindConnector, MindDir, MindShape, MindSkeleton, MindThemeKind,
};

mod canvas_style;
mod color;
mod controls;
mod marks;
mod node_preset;
mod palette;
pub(crate) mod skeleton;
mod skeleton_glyph;
mod text_style;
mod toolbar;
mod window;

pub(crate) use canvas_style::*;
pub(crate) use color::*;
pub(crate) use controls::*;
pub(crate) use marks::*;
pub(crate) use node_preset::*;
pub(crate) use palette::*;
pub(crate) use skeleton::*;
pub(crate) use skeleton_glyph::*;
pub(crate) use text_style::*;
pub(crate) use toolbar::*;
