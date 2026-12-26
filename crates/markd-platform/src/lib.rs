//! Author: aurelianus <aurelianus@126.com>

//! 平台相关集成：原生菜单栏、显示器物理尺寸换算。
//! 本层只依赖 `markd-core`，不依赖 UI 层，避免 crate 间循环依赖。
//!
//! 字体相关能力已抽到独立的 `markd-core-font` crate。

pub mod display;
pub mod native_menu;
