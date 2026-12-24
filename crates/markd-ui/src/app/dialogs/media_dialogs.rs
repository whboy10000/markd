//! 媒体插入类窗口：视频、附件与图片插入弹窗。

use super::*;

impl MarkdApp {
    pub(super) fn show_media_dialogs(&mut self, ctx: &egui::Context) {
        if self.video_dialog.open {
            let mut open = true;
            let mut insert = false;
            let mut cancel = false;
            egui::Window::new("插入视频")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("B 站视频链接");
                    let url_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.video_dialog.url)
                            .hint_text("https://www.bilibili.com/bangumi/play/ep406221")
                            .desired_width(420.0),
                    );
                    if self.video_dialog.focus_url {
                        url_resp.request_focus();
                        self.video_dialog.focus_url = false;
                    }
                    if url_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        insert = true;
                    }
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            "支持投稿视频（BV/av）、番剧（ep/ss）、播放器地址，也支持只粘贴 BV 号",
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
                });
            if insert {
                self.confirm_video_dialog();
            }
            if cancel || !open {
                self.video_dialog.open = false;
            }
        }

        if self.attachment_dialog.open {
            let mut open = true;
            let mut insert = false;
            let mut cancel = false;
            let mut pick = false;
            egui::Window::new("插入文件")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("文件链接或本地路径");
                    ui.horizontal(|ui| {
                        let url_resp = ui.add(
                            egui::TextEdit::singleline(&mut self.attachment_dialog.url)
                                .hint_text("https://example.com/report.pdf，或 /Users/me/报告.docx")
                                .desired_width(360.0),
                        );
                        if ui.button("选择本地文件…").clicked() {
                            pick = true;
                        }
                        if self.attachment_dialog.focus_url {
                            url_resp.request_focus();
                            self.attachment_dialog.focus_url = false;
                        }
                        if url_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            insert = true;
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("显示名");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.attachment_dialog.name)
                                .hint_text("留空则用文件名")
                                .desired_width(300.0),
                        );
                    });
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            "支持 PDF、Word、Excel、PPT、电子书、压缩包等常见文件；\
                             本地文件只写引用，不复制进文档目录，移动文档时请一并带走文件。",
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
                });
            if pick {
                self.pick_attachment_file();
            }
            if insert {
                self.confirm_attachment_dialog();
            }
            if cancel || !open {
                self.attachment_dialog.open = false;
            }
        }

        self.image_insert_dialog(ctx);
    }
}
