//! 活表（Live Table）：动态数据块。
//!
//! 动态数据块（活表）：模板选择弹窗、模板调整弹窗、自定义表格字段配置弹窗，
//! 以及文章内可直接编辑的活表内嵌块（KPI 统计 + 搜索/筛选 + 图形分析侧栏）。
//! 文档里的存储形态是「标准 GFM 表格 + 紧随的 `^ live-table ...` 元数据行」，
//! 旧版 ```` ```livetable ```` JSON 围栏仍兼容读取并在下次编辑时升级。

pub mod block;
pub mod live;
pub mod modal;
pub mod model;
pub mod palette;
mod picker;

pub use block::{BlockOutcome, render_block};
pub use live::{
    BlockMeta, ComputedField, FieldSchema, FieldType, LiveTableBlock, LiveTableRow, TableViewConfig,
    TemplateRef, is_live_table_meta,
};
pub use modal::{AdjustState, CusDraft, CusDraftField, PickerState};
pub use model::{TableSpec, TemplateMeta, all_templates, template_meta};
