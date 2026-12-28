//! 编辑区周边浮窗：文档内查找/替换、退出确认、关闭标签确认、链接/锚点/
//! 块引用弹窗、字体颜色回退浮窗与批注管理。

use super::*;

impl MarkdApp {
    pub(super) fn show_find_and_link_dialogs(&mut self, ctx: &egui::Context) {
        // 文档内查找/替换：命中的块滚到视野里，并把命中的文字选中（像 Typora 那样）。
        let fr = self.find.show(ctx, &mut self.doc, &self.theme);
        if let Some(h) = fr.jump {
            self.editor.active = h.block;
            self.editor.scroll_req = Some(h.block);
            self.editor.scroll_top = false;
            if let Some((a, b)) = self.find.hit_chars(&self.doc, h) {
                // 查找框仍要保持输入焦点：命中只做选中预览，不把焦点抢回编辑区。
                self.editor.select_no_focus = true;
                self.editor.select_req = Some((h.block, a, b));
            }
        }
        if fr.changed {
            self.on_changed();
        }

        if self.recovery_prompt.is_some() {
            self.recovery_dialog(ctx);
        }

        if self.exit_dialog {
            self.exit_confirm(ctx);
        }
        self.close_tab_confirm_dialog(ctx);

        self.link_dialog_modal(ctx);

        self.anchor_dialog_modal(ctx);

        self.embed_dialog_modal(ctx);
    }

    pub(super) fn show_font_color_and_comment_dialogs(&mut self, ctx: &egui::Context) {
        // 高亮调色板只锚定在「开始」页工具条按钮下方；工具条消失/折叠或离开
        // 开始页时直接收起，避免留下看不见却仍标记为打开的浮层状态。
        if self.highlight_dialog.open
            && (self.home
                || !self.config.show_toolbar
                || self.toolbar_collapsed
                || self.toolbar_tab != ToolbarTab::Start)
        {
            self.highlight_dialog.open = false;
        }

        // 字体颜色调色板：工具条可见时锚定在「字体颜色」按钮下方弹出（见 `toolbar`）。
        // 菜单 / 快捷键打开时工具条可能隐藏、折叠或不在「开始」页，这里给一个
        // 居中回退浮窗，复用同一套色板 / 自定义页 / 取色器。
        if self.font_color_dialog.open
            && (self.home
                || !self.config.show_toolbar
                || self.toolbar_collapsed
                || self.toolbar_tab != ToolbarTab::Start)
            && let Some(action) = font_color_picker::font_color_fallback(
                ctx,
                &self.theme,
                &mut self.font_color_dialog,
            )
        {
            self.handle_font_color_action(action);
        }

        // 批注管理弹窗：列表 / 新建 / 编辑 / 删除 / 点击定位。
        self.comment_manager_modal(ctx);
    }
}
