//! 各功能弹窗：查找、命令面板、设置、关于、文件操作确认等。
//!
//! 体量较大的窗口已按职责拆到 `dialogs/` 下的子模块；本文件只负责
//! 声明子模块，并按固定顺序编排 `windows()` 里各窗口的显示。

use super::*;

pub(crate) mod anchor_dialog;
pub(crate) mod architecture;
pub(crate) mod backup;
pub(crate) mod backup_center;
pub(crate) mod callout_picker;
pub(crate) mod cloud_drop_choice;
pub(crate) mod comment;
pub(crate) mod delete_confirm;
pub(crate) mod editor_overlays;
pub(crate) mod embed_dialog;
pub(crate) mod exit_confirm;
pub(crate) mod file_dialogs;
pub(crate) mod file_tree_menu;
pub(crate) mod git_graph;
pub(crate) mod image_insert;
pub(crate) mod link_dialog;
pub(crate) mod local_backup;
pub(crate) mod media_dialogs;
pub(crate) mod mindmap;
pub(crate) mod pandoc_dialog;
pub(crate) mod pandoc_install_dialog;
pub(crate) mod pdf_engine_dialog;
pub(crate) mod pdf_export_dialog;
pub(crate) mod pickers;
pub(crate) mod table_dialog;
pub(crate) mod window_shell;
pub(crate) mod yfm_modal;

impl MarkdApp {
    pub(super) fn windows(&mut self, ctx: &egui::Context) {
        // 1. 窗口壳层：快速打开 / 搜索 / 关系图 / 备份恢复 / 统计 / 菜单 / 关于 / 设置。
        self.show_window_shell(ctx);
        self.show_local_backup_settings_dialog(ctx);
        // 2. 文件树右键菜单与文件、工作区对话框。
        self.show_file_tree_menu(ctx);
        self.show_file_dialogs(ctx);
        // 3. 编辑区查找、链接/锚点/块引用与退出、关闭标签确认。
        self.show_find_and_link_dialogs(ctx);
        // 4. 媒体插入：视频 / 附件 / 图片 / 字体颜色 / 批注。
        self.show_media_dialogs(ctx);
        self.show_font_color_and_comment_dialogs(ctx);
        // 5. 图表类独立窗口：架构图 / Mermaid / Git 图 / 思维导图。
        self.show_architecture_dialog(ctx);
        self.show_mermaid_dialog(ctx);
        self.show_git_graph_dialog(ctx);
        self.mindmap_dialog_window(ctx);
        // 6. 导出与其余插入选择器。
        self.pandoc_dialog_window(ctx);
        self.pandoc_install_dialog(ctx);
        self.pdf_export_dialog_window(ctx);
        self.show_export_precheck_window(ctx);
        self.self_pdf_dialog_window(ctx);
        self.pdf_engine_install_dialog(ctx);
        self.table_insert_dialog(ctx);
        self.yfm_modal_dialog(ctx);
        self.callout_picker_dialog(ctx);
        self.live_table_picker_dialog(ctx);
        self.list_picker_dialog(ctx);
        self.bookmark_dialog_window(ctx);
        // 7. 账号中心：账号菜单 + 登录 / 注册弹窗（模态，盖在最上层）。
        self.account_windows(ctx);
        self.membership_windows(ctx);
        // 8. 云盘页面拖入 Markdown 文件的三选一弹窗（模态，盖在最上层）。
        self.show_cloud_drop_choice(ctx);
    }
}
