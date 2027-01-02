//! 应用层单元测试。
//!
//! 测试按主题拆成多个子模块；公共的 `test_app` / 帧渲染 / 拖拽等工具函数在
//! `harness` 里，子模块同时导入 `super::*` 和 `super::harness::*`。

use super::*;

/// 测试 harness 用的账号状态：纯内存存储（不读写 `~/.markd/account.json`）。
pub(super) fn test_account_ui() -> crate::app::account::AccountUi {
    crate::app::account::AccountUi::default()
}

mod account;
mod backup;
mod block_plus;
mod blocks;
mod bookmark;
mod chrome;
mod cloud_drop;
mod code_group;
mod code_workbench;
mod code_wrap;
mod dialogs;
mod drag;
mod editing;
mod harness;
mod interaction;
mod media;
mod misc;
mod p2;
mod pandoc_export_dialog;
mod pdf_engine;
mod pdf_export_dialog;
mod recovery;
mod tabs;
mod tag;
mod toolbar;
