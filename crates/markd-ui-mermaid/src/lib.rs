//! Author: aurelianus <aurelianus@126.com>

//! Mermaid 工具条按钮：按钮本体、独立的 Mermaid Studio 窗口与标准模板数据。
//!
//! 图表选项卡里的 Mermaid 按钮触发独立的 Mermaid Studio 窗口：包含「分类 /
//! 布局 / 插件布局 / 网格布局 / Text 数学公式 / 配置 / 主题 / 字体」选项卡，
//! 按 Mermaid V13 语法生成带 YAML frontmatter 的完整代码，可复制或插入文档。

pub mod button;
pub mod studio;
pub mod templates;

pub use button::{
    BUTTON_LABEL, BUTTON_TOOLTIP, MERMAID_ICON_KEY, MermaidButtonResponse, mermaid_button,
    paint_mermaid_mark,
};
pub use studio::{
    ConfigOptions, FontOptions, GridOptions, LayoutOptions, MermaidStudio, PluginOptions,
    STUDIO_TABS, STUDIO_TITLE, StudioResponse, TextOptions, ThemeOptions,
};
pub use templates::{
    DEFAULT_TEMPLATE, MERMAID_GROUPS, MermaidDiagram, MermaidGroup, all_diagrams, diagram_count,
    template_for, template_or_default,
};
