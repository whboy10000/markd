//! 架构图弹窗测试，按职责拆分。
//!
//! - `shell`：窗口壳、选项卡、侧栏与导出入口
//! - `library`：图形库与属性面板
//! - `fonts`：字体菜单、下拉与字体选择
//! - `canvas`：画布拖拽、连线、吸附、文本编辑与选区交互
//! - `tools`：绘图工具、多选与快捷键
//! - `insert`：插入表格、模板、公式、超链接与图片
//! - `objects`：图表、地图、时间线、文本、批注等对象插入
//! - `format`：层级、分组、翻转、旋转、对齐、尺寸、锁定与替换
//! - `style`：跳转样式、主题与一键美化

mod canvas;
mod fonts;
mod format;
mod insert;
mod library;
mod objects;
mod shell;
mod style;
mod tools;
