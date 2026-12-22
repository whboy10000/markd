//! Author: aurelianus <aurelianus@126.com>

//! Mermaid 工具条按钮：按钮本体、模板下拉菜单与标准模板数据。
//!
//! 图表选项卡里的 Mermaid 按钮、下拉菜单以及菜单里的 23 种图类型模板都在这里维护；
//! app 层只负责接收选中的模板并写入编辑器，不再关心按钮绘制与菜单布局。

pub mod button;
pub mod templates;

pub use button::{MermaidButtonResponse, mermaid_button};
pub use templates::{DEFAULT_TEMPLATE, MERMAID_TEMPLATES, template_for, template_or_default};
