//! 行内代码样式弹窗的 app 接入层：只保留命令入口、键盘拦截与插入胶水。
//! 弹窗组件本体（状态机、绘制、动效与单元测试）位于 `markd-ui-code`。

use super::*;
pub use markd_ui_code::inline_code_popup::{InlineCodePopupState, show};

impl MarkdApp {
    /// 行内代码入口（工具条 / 选区快捷栏 / 快捷键 / 菜单共用）：
    /// - 代码块内：提示无需插入；
    /// - 已在行内代码里：再点一次取消包裹（不弹窗）；
    /// - 普通文字：打开样式轻弹窗。
    pub(super) fn inline_code_command(&mut self, ctx: &egui::Context) {
        match editor::inline_code_context(&self.doc, &self.editor) {
            editor::InlineCodeContext::CodeBlock => {
                self.notify(ctx, "代码块内无需再插入行内代码".to_string());
            }
            editor::InlineCodeContext::InlineCode(span) => {
                if editor::unwrap_inline_code_span(&mut self.doc, &mut self.editor, &span) {
                    self.inline_code_popup.close_now();
                    self.on_changed();
                    self.notify(ctx, "已取消行内代码样式".to_string());
                }
            }
            editor::InlineCodeContext::Unsupported => {
                self.notify(ctx, "当前块暂不支持插入带样式的行内代码".to_string());
            }
            editor::InlineCodeContext::Normal => {
                let anchor = self.editor.selbar_anchor;
                let now = ctx.input(|i| i.time);
                self.inline_code_popup
                    .open(&self.config.inline_code_prefs, anchor, now);
                ctx.request_repaint();
            }
        }
    }

    /// popup 打开时在 `handle_shortcuts` 之前拦下所有键盘 / 文本事件：
    /// - Esc 关闭、Enter 应用、方向键在预设网格里循环；
    /// - 从事件队列移除按键与文本，避免背后的 TextEdit 插入换行或字符。
    pub(super) fn inline_code_early_keys(&mut self, ctx: &egui::Context) {
        if !self.inline_code_popup.is_active() || self.inline_code_popup.closing_at.is_some() {
            return;
        }
        let mut esc = false;
        let mut enter = false;
        let mut step = 0i32;
        ctx.input_mut(|i| {
            for ev in &i.events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = ev
                {
                    if modifiers.command || modifiers.ctrl || modifiers.alt {
                        continue;
                    }
                    match key {
                        egui::Key::Escape => esc = true,
                        egui::Key::Enter => enter = true,
                        egui::Key::ArrowLeft | egui::Key::ArrowUp => step = -1,
                        egui::Key::ArrowRight | egui::Key::ArrowDown => step = 1,
                        _ => {}
                    }
                }
            }
            i.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::Key { .. }
                        | egui::Event::Text(_)
                        | egui::Event::Paste(_)
                        | egui::Event::Copy
                        | egui::Event::Cut
                        | egui::Event::Ime(_)
                )
            });
        });
        if esc {
            self.inline_code_popup.pending_escape = true;
        }
        if enter {
            self.inline_code_popup.pending_enter = true;
        }
        if step != 0 {
            self.inline_code_popup.pending_step = step;
        }
        ctx.request_repaint();
    }

    /// 每帧绘制行内代码样式轻弹窗；选好样式后插入芯片、保存偏好并冒轻提示。
    pub(super) fn inline_code_popup_overlay(&mut self, ctx: &egui::Context) {
        if !self.inline_code_popup.is_active() {
            return;
        }
        if self.home || self.fullscreen || !self.config.show_toolbar || self.toolbar_collapsed {
            self.inline_code_popup.close_now();
            return;
        }
        let mut prefs = self.config.inline_code_prefs.clone();
        let outcome = show(ctx, &self.theme, &mut self.inline_code_popup, &mut prefs);
        if self.config.inline_code_prefs != prefs {
            self.config.inline_code_prefs = prefs.clone();
            self.config.save();
        }
        if let Some(style) = outcome.style {
            if self.readonly_blocks_edit() {
                self.inline_code_popup.close_now();
                return;
            }
            let cross = self.editor.cross_sel.is_some();
            let res = editor::insert_inline_code_chip(
                &mut self.doc,
                &mut self.editor,
                &style,
                "行内代码",
            );
            if res.is_none() && !cross {
                self.notify(ctx, "当前块暂不支持插入带样式的行内代码".to_string());
                ctx.request_repaint();
                return;
            }
            self.on_changed();
            let msg = if outcome.from_custom {
                "已插入自定义行内代码，并保存为「我的样式」".to_string()
            } else {
                format!("已插入行内代码 · {}", outcome.preset_name)
            };
            if let Some(res) = res {
                let now = ctx.input(|i| i.time);
                let key = egui::Id::unique("markd_inline_code_flash");
                ctx.data_mut(|d| {
                    d.insert_temp(key, (res.block, res.inner_start, res.inner_end, now))
                });
            }
            self.notify(ctx, msg);
            ctx.request_repaint();
        }
    }
}
