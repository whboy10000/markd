//! 首页「Markd 云盘」整页（设计文档 7.1）。
//!
//! 视觉语言与首页其它云文件页 / 设置页保持一致：自绘圆角按钮、彩色文件图标、
//! 卡片式列表与状态胶囊；单击文件 = 秒开（走 `CloudUiState::open_file`），不弹下载框。

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Margin, Pos2, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2,
};
use markd_core_cloud::WorkspaceState;
use markd_core_cloud::model::{CloudFileMeta, OFFICIAL_PROVIDER_ID};
use markd_core_cloud::worker::UploadConflictPolicy;
use markd_core_theme::theme::Theme;
use markd_ui_icons::icons::IconCache;

use crate::state::{
    CloudScope, CloudUiState, DeleteDialog, DiffKind, DragEntry, ExportFormat, ItemMenuState,
    TagDialog, TransferMode, TransferTaskState, split_name_ext,
};

/// 页面里产生、需要主应用处理的动作。
#[derive(Clone, Debug)]
pub enum CloudPageAction {
    /// 打开设置窗口的「云盘」页（管理云盘提供方）。
    ManageProviders,
    /// 官方云盘「去登录」（主应用打开账号登录弹窗）。
    LoginOfficial,
    /// 云盘页打开了某个文件（主应用切换首页为编辑器）。
    None,
}

// ---------------------------------------------------------------------------
// 模块组织
// ---------------------------------------------------------------------------
//
// - `style`：云盘主页调色板（DrivePal）、自绘图标 / 按钮、基础绘制辅助；
// - `view`：整页入口 `cloud_page`、顶部工具条 / 搜索 / 同步横幅 / 云盘切换 / 面包屑；
// - `scope`：范围切换栏（全部 / 最近 / 收藏 / 回收站）、回收站区域、批量操作栏、列宽计算；
// - `file_list`：文件列表 / 网格区域及条目交互；
// - `empty_state`：卡片内加载 / 空态 / 搜索无结果占位；
// - `inline_row`：列表顶部原地「新建文件夹 / 新建文件」行；
// - `context_menu`：空白处与条目的右键菜单；
// - `dialogs`：移动 / 复制 / 删除 / 标签 / 传输队列 / 冲突 / 版本对比等弹窗与标签上传面板；
// - `settings_controls`：云功能设置弹窗的调色板与自绘控件；
// - `settings`：云功能设置弹窗与文档 / 文件夹同步卡片。

mod context_menu;
mod dialogs;
mod drawers;
mod empty_state;
mod file_list;
mod inline_row;
mod scope;
mod settings;
mod settings_controls;
mod share_space;
mod style;
mod team_space;
mod view;

pub use dialogs::tab_upload_dialog;
pub use team_space::team_space_page;
pub use view::cloud_page;
