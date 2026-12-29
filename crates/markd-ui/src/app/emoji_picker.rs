//! 插入表情弹窗的应用层挂接。
//!
//! 表情数据、搜索、状态机、弹窗绘制与测试都集中在 `markd-ui-emoji` crate；
//! 这里只保留与 `MarkdApp` 的胶水：切换弹窗、插入文档、写回配置与归还焦点。

use super::MarkdApp;
use crate::editor;

impl MarkdApp {
    /// 工具条「表情」按钮点击：打开 / 收起弹窗。
    pub(super) fn toggle_emoji_picker(&mut self, anchor: egui::Rect, ctx: &egui::Context) {
        if self.readonly_blocks_edit() {
            return;
        }
        let now = ctx.input(|i| i.time);
        self.emoji_picker.toggle(
            anchor,
            now,
            self.config.emoji_tone,
            &self.config.emoji_recent,
        );
        ctx.request_repaint();
    }

    /// 每帧在 CentralPanel 之后绘制表情弹窗并处理插入 / 配置持久化。
    pub(super) fn emoji_picker_overlay(&mut self, ctx: &egui::Context) {
        if self.home || !self.config.show_toolbar || self.fullscreen {
            if self.emoji_picker.is_open() {
                self.emoji_picker.force_close();
            }
            return;
        }
        if !self.emoji_picker.is_open() {
            return;
        }
        let glyph = markd_ui_emoji::show(ctx, &self.theme, &mut self.emoji_picker);
        if let Some(glyph) = glyph
            && !glyph.is_empty()
        {
            if self.readonly_blocks_edit() {
                self.emoji_picker.force_close();
                return;
            }
            if editor::insert_inline_tag(&mut self.doc, &mut self.editor, &glyph) {
                self.on_changed();
                self.status = format!("已插入表情 {glyph}");
            } else {
                self.status = "当前块不支持插入表情".to_string();
            }
        }
        if self.emoji_picker.dirty {
            self.config.emoji_tone = self.emoji_picker.tone.min(5);
            self.config.emoji_recent = self.emoji_picker.recent.clone();
            self.emoji_picker.dirty = false;
            self.config.save();
        }
        if self.emoji_picker.return_focus {
            self.emoji_picker.return_focus = false;
            self.editor.focus_req = Some(self.editor.active);
        }
    }
}
