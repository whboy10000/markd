//! PDF 排版引擎安装引导弹窗。
//!
//! 导出 PDF 前检测不到 Typst / XeLaTeX / WeasyPrint 时弹出，提供三个明确选项：
//! 「立即自动安装」「稍后再说」「查看手动安装方法」，避免把 pandoc 的原始报错
//! （如 `pdflatex not found`）直接甩给用户。安装成功后自动继续之前挂起的导出。

use super::*;

impl MarkdApp {
    pub(super) fn pdf_engine_install_dialog(&mut self, ctx: &egui::Context) {
        if !self.pdf_engine_dialog.open {
            return;
        }
        let mut open = true;
        let mut install_now = false;
        let mut later = false;
        let mut toggle_manual = false;
        let mut pick_engine = false;
        let mut retry_detect = false;
        let busy = self.pdf_engine_install.is_busy();
        let theme = self.theme.clone();
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !busy {
            open = false;
        }

        egui::Window::new("导出 PDF 需要排版引擎")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("导出 PDF 需要排版引擎 Typst，当前系统未检测到。").strong(),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Pandoc 只负责语义转换，PDF 的物理排版需要 Typst / XeLaTeX / WeasyPrint 之一。推荐 Typst：编译快、中文开箱即用。",
                    )
                    .small()
                    .color(theme.dim),
                );
                ui.add_space(8.0);

                if busy {
                    let text = if self.pdf_engine_dialog.progress_text.is_empty() {
                        "正在准备下载 Typst…".to_string()
                    } else {
                        self.pdf_engine_dialog.progress_text.clone()
                    };
                    ui.add(
                        egui::ProgressBar::new(self.pdf_engine_dialog.progress_ratio)
                            .text(text)
                            .show_percentage(),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("安装到用户目录，不会请求管理员权限，也不会改动系统 PATH。")
                            .small()
                            .color(theme.dim),
                    );
                }

                if !self.pdf_engine_dialog.error.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(self.pdf_engine_dialog.error.clone())
                            .small()
                            .color(theme.accent),
                    );
                }

                if self.pdf_engine_dialog.show_manual {
                    ui.add_space(8.0);
                    ui.group(|ui| {
                        ui.label(RichText::new("手动安装方法").strong());
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(crate::engine::manual_install_hint())
                                .small()
                                .color(theme.dim),
                        );
                        ui.add_space(4.0);
                        ui.hyperlink_to(
                            RichText::new("Typst 官方下载页").small(),
                            crate::engine::TYPST_DOWNLOAD_PAGE,
                        );
                        ui.hyperlink_to(
                            RichText::new("GitHub Releases").small(),
                            crate::engine::TYPST_RELEASES_PAGE,
                        );
                        if !busy {
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if ui.button("选择本地排版引擎…").clicked() {
                                    pick_engine = true;
                                }
                                if ui.button("重新检测并继续导出").clicked() {
                                    retry_detect = true;
                                }
                            });
                        }
                    });
                }

                ui.separator();
                ui.horizontal(|ui| {
                    if busy {
                        if ui.button("取消安装").clicked() {
                            self.pdf_engine_install.cancel();
                            self.pdf_engine_dialog.progress_text.clear();
                            self.pdf_engine_dialog.error = crate::engine::INSTALL_CANCELLED.to_string();
                        }
                    } else {
                        if ui.button("立即自动安装").clicked() {
                            install_now = true;
                        }
                        if ui.button("稍后再说").clicked() {
                            later = true;
                        }
                        if ui.button("查看手动安装方法").clicked() {
                            toggle_manual = true;
                        }
                    }
                });
                if !busy {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "自动安装会下载官方 Typst 包并校验 SHA-256，成功后记住绝对路径并自动继续导出。",
                        )
                        .small()
                        .color(theme.dim),
                    );
                }
            });

        if install_now {
            self.pdf_engine_dialog.error.clear();
            self.pdf_engine_dialog.progress_ratio = 0.0;
            self.pdf_engine_dialog.progress_text = "正在准备下载 Typst…".to_string();
            self.pdf_engine_install.start(ctx);
        }
        if later {
            open = false;
        }
        if toggle_manual {
            self.pdf_engine_dialog.show_manual = !self.pdf_engine_dialog.show_manual;
        }
        if retry_detect {
            match crate::engine::detect_engine(&self.config.pdf_engine_path) {
                Some(engine) => {
                    let path = engine.path.clone();
                    self.confirm_manual_pdf_engine(ctx, path);
                }
                None => {
                    self.pdf_engine_dialog.error =
                        "仍未检测到可用的排版引擎，请先安装 Typst / XeLaTeX / WeasyPrint，或直接选择本地可执行文件。".to_string();
                }
            }
        }
        // 原生文件对话框在 UI 闭包结束后调用，避免阻塞 egui 构建。
        if pick_engine
            && let Some(p) = rfd::FileDialog::new()
                .set_title("选择 PDF 排版引擎可执行文件")
                .pick_file()
        {
            self.confirm_manual_pdf_engine(ctx, p.to_string_lossy().to_string());
        }
        if !open {
            self.pdf_engine_dialog.open = false;
            self.pdf_engine_dialog.pending_target = None;
            if self.status.contains("需要排版引擎") {
                self.status = "已取消 PDF 导出".to_string();
            }
        }
    }
}
