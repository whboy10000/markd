//! 对话框与浮层相关测试。
//!
//! 按功能拆分为多个主题文件；架构图弹窗测试较多，单独放在 `architecture/` 下，
//! 再按外壳、画布交互、工具、插入对象、格式与主题等职责继续拆分。

mod anchor;
mod architecture;
mod editor_dialogs;
mod find;
mod git_graph;
mod mindmap;
mod outline;
mod table;
