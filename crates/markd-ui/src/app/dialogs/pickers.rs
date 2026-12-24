//! 插入类选择器弹窗：活表模板选择器与内容提示类型选择器。

use super::*;

impl MarkdApp {
    /// 「插入 → 活表」弹窗：模板选择 → （可选调整 / 自定义字段配置）→ 插入。
    pub(super) fn live_table_picker_dialog(&mut self, ctx: &egui::Context) {
        if let Some(src) = self.live_table_picker.show(ctx, &self.theme) {
            crate::editor::insert_template(&mut self.doc, &mut self.editor, &src);
            self.on_changed();
        }
    }

    /// 「插入 → 内容提示」类型选择弹窗：选中一种后执行对应插入命令。
    pub(super) fn callout_picker_dialog(&mut self, ctx: &egui::Context) {
        if !self.callout_picker_open {
            return;
        }
        match callout_picker::show_callout_picker(ctx, &self.theme) {
            callout_picker::CalloutPick::None => {}
            callout_picker::CalloutPick::Pick { kind, title, body } => {
                // 淡出动画继续，`Closed` 才真正关掉弹窗。
                self.insert_custom_callout(kind, &title, &body);
            }
            callout_picker::CalloutPick::Closed => {
                self.callout_picker_open = false;
            }
        }
    }
}











