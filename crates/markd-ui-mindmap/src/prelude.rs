//! 各模块共用的外部类型导入。
//!
//! 原实现位于 `markd-ui-chart/src/diagram/mindmap.rs`，通过 `use super::*;`
//! 从图表模块获得 egui 类型；拆分到独立 crate 后用这个 prelude 等价提供。

pub(crate) use egui::text::{LayoutJob, TextFormat};
pub(crate) use egui::{self, Color32, FontFamily, FontId, Pos2, Rect, Sense, Stroke, Vec2};
pub(crate) use markd_core_theme::theme::Theme;
pub(crate) use std::hash::{DefaultHasher, Hash, Hasher};
pub(crate) use std::sync::{Arc, OnceLock};
