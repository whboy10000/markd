//! 「插入 HTML 内嵌」弹窗：预设片段选择 + 实时预览 + 确认插入。

use super::*;

impl MarkdApp {
    pub(super) fn show_html_dialog(&mut self, ctx: &egui::Context) {
        if self.html_dialog.open {
            let mut open = true;
            let mut insert = false;
            let mut cancel = false;
            let mut preset: Option<usize> = None;
            egui::Window::new("插入 HTML 内嵌")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("点预设填模板，也可以直接在框里改");
                    ui.horizontal(|ui| {
                        for (i, (label, _)) in super::tabs::HTML_PRESETS.iter().enumerate() {
                            if ui.button(*label).clicked() {
                                preset = Some(i);
                            }
                        }
                    });
                    ui.add_space(4.0);
                    let text_resp = ui.add(
                        egui::TextEdit::multiline(&mut self.html_dialog.text)
                            .desired_rows(4)
                            .desired_width(460.0)
                            .hint_text("<span style=\"color:red; font-size:18px;\">文字</span>"),
                    );
                    if self.html_dialog.focus_text {
                        text_resp.request_focus();
                        self.html_dialog.focus_text = false;
                    }
                    // 多行框里回车是换行，所以「插入」另给一个 Cmd/Ctrl+Enter。
                    let submit =
                        ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            "支持 <span> 文字颜色/字号、<div> 背景提示框、<br> 强制换行、\
                             <hr> 分割线（等价于 ---）；可写单行行内片段，也可写整块。\
                             文档里存的就是原生 HTML，其它 Markdown 渲染器照常识别。",
                        )
                        .size(12.0)
                        .color(self.theme.dim),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("插入").clicked() {
                            insert = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                    if submit {
                        insert = true;
                    }
                });
            if let Some(i) = preset {
                self.html_dialog.text = super::tabs::HTML_PRESETS[i].1.to_string();
            }
            if insert {
                self.confirm_html_dialog();
            }
            if cancel || !open {
                self.html_dialog.open = false;
            }
        }
    }
}
