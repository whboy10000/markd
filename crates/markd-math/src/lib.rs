//! Markd 数学公式 crate。
//!
//! 这里集中承载「高级」选项卡里的整套公式能力，后续公式大重构都以本 crate 为准：
//! - [`syntax`]：`$...$` / `$$...$$` / `` $`...`$ `` / `^...^` / `\(...\)` / `\[...\]`
//!   与 ```math 围栏的识别、块级解析、AI LaTeX 定界符自动转换、纯文本美化；
//! - [`engine`]：RaTeX `DisplayList` → `lyon` 细分 → epaint `Mesh` 的原生渲染与
//!   物理像素栅格对齐（不走 PNG）；
//! - [`cache`]：按 (公式, 字号, 显示模式) 缓存原生形状；
//! - [`inline`]：行内公式占位排版与基线绘制；
//! - [`block`]：块级公式居中绘制；
//! - [`toolbar`]：高级选项卡/右键菜单公式下拉的图标、文案与插入模板；
//! - [`library`]：按小学 → 初中 → 高中 → 大学 → 研究生 → 博士整理的常用公式库；
//! - [`legacy_png`]：旧版 PNG 栅格化路径（仅兼容保留）。

pub mod block;
pub mod cache;
pub mod engine;
pub mod inline;
pub mod legacy_png;
pub mod library;
pub mod syntax;
pub mod toolbar;

pub use block::*;
pub use cache::*;
pub use engine::*;
pub use inline::*;
pub use legacy_png::*;
pub use library::*;
pub use syntax::*;
pub use toolbar::*;
