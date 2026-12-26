//! Markd 代码域 UI crate。
//!
//! 这里集中承载「代码」相关的界面与交互实现，`markd-ui-render` / `markd-ui-editor` /
//! `markd-ui` 只做组合与门面重导出：
//!
//! - [`syntax`]：syntect + VS Code TextMate 语法/主题的高亮引擎与排版缓存；
//! - [`language`] / [`codeblock`]：语言清单、别名归一、下拉搜索、粘贴语言识别；
//! - [`code_ui`]：代码块工作台（功能栏、设置/语言浮层、行号 gutter、全局偏好）；
//! - [`frames`]：代码块 / 代码组 / Front Matter 的三盒外框、分隔线与滚动条样式；
//! - [`panel`]：渲染态代码块与代码组的完整绘制（折叠摘要、部分预览、跨块选区、命中）；
//! - [`inline_code`]：行内代码样式解析、芯片排版 / 底形绘制与预览芯片；
//! - [`inline_code_popup`]：插入行内代码的样式轻弹窗（与 app 解耦的状态机 + 绘制）。
//!
//! 行内代码的持久化数据模型（`InlineCodeStyle` / `InlineCodePrefs` 与 HTML
//! 源码往返）仍留在 `markd-core-ast`：AST 解析与 `Config` 序列化都依赖它，
//! 属于核心数据层；本 crate 只负责把该模型画出来并提供交互。

pub use markd_core::{ast, theme};

pub mod code_image;
pub mod code_ui;
pub mod codeblock;
pub mod frames;
pub mod inline_code;
pub mod inline_code_popup;
pub mod lang_icons;
pub mod language;
pub mod mask_view;
pub mod panel;
pub mod syntax;

#[cfg(test)]
mod tests;

pub use self::{
    code_image::*, code_ui::*, codeblock::*, frames::*, inline_code::*, language::*, panel::*,
    syntax::*,
};
