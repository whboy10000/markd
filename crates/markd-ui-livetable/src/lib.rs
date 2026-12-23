//! 活表（Live Table）：动态数据块。
//!
//! 参考网页 1:1 复刻的 Rust 实现：模板选择弹窗、模板调整弹窗、自定义表格字段配置弹窗，
//! 以及文章内可直接编辑的活表内嵌块（KPI 统计 + 搜索/筛选 + 图形分析侧栏）。
//! 文档里的存储形式是 ```` ```livetable ```` 围栏，正文为一行 JSON。

pub mod block;
pub mod modal;
pub mod model;
pub mod palette;

pub use block::{BlockOutcome, render_block};
pub use modal::{AdjustState, CusDraft, CusDraftField, PickerState};
pub use model::{TableSpec, TemplateMeta, all_templates, template_meta};
