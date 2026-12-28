//! PDF 排版引擎安装引导弹窗。
//!
//! 导出 PDF 前检测不到 Typst / XeLaTeX / WeasyPrint 时弹出，明确给出三个选择：
//! 「一键安装 Typst」「手动安装 / 选择本地引擎」「暂不安装」。
//! 安装或手动指定成功后自动继续之前挂起的导出，并保留所选导出属性。

use super::pdf_export_dialog::{section, themed_button_with_id};
use super::*;

const DIALOG_ID: &str = "markd_pdf_engine_dialog";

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
        let dark = matches!(theme.kind, ThemeKind::Dark);
        let frame = self.pdf_modal_frame(egui::Margin {
            left: 20,
            right: 20,
            top: 18,
            bottom: 18,
        });
        let backdrop = self.pdf_modal_backdrop();

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !busy {
            open = false;
        }

        egui::Area::new(egui::Id::unique("markd_pdf_engine_dialog_backdrop"))
            .fixed_pos(egui::Pos2::ZERO)
            .order(egui::Order::Middle)
            .interactable(true)
            .sense(egui::Sense::click())
            .show(ctx, |ui| {
                let rect = ctx.content_rect();
                ui.painter().rect_filled(rect, 0.0, backdrop);
                let resp = ui.interact(
                    rect,
                    egui::Id::unique("markd_pdf_engine_dialog_backdrop_click"),
                    egui::Sense::click(),
                );
                if resp.clicked() {
                    later = true;
                }
            });

        egui::Window::new("PDF 排版引擎")
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .default_width(540.0)
            .constrain(true)
            .frame(frame)
            .show(ctx, |ui| {
                let p = ui.painter();
                let hdr_y = ui.cursor().top();
                let icon_rect = egui::Rect::from_min_size(
                    egui::pos2(ui.min_rect().left(), hdr_y),
                    egui::vec2(30.0, 30.0),
                );
                p.rect_filled(
                    icon_rect,
                    9.0,
                    Color32::from_rgba_unmultiplied(
                        theme.accent.r(),
                        theme.accent.g(),
                        theme.accent.b(),
                        if dark { 46 } else { 28 },
                    ),
                );
                let gear = icon_rect.center();
                p.circle_stroke(
                    gear,
                    7.0,
                    egui::Stroke::new(1.5, theme.accent),
                );
                p.circle_filled(gear, 2.5, theme.accent);
                p.text(
                    egui::pos2(icon_rect.right() + 11.0, icon_rect.top() + 1.0),
                    egui::Align2::LEFT_TOP,
                    "PDF 排版引擎",
                    egui::FontId::proportional(16.0),
                    theme.text,
                );
                p.text(
                    egui::pos2(icon_rect.right() + 11.0, icon_rect.top() + 19.0),
                    egui::Align2::LEFT_TOP,
                    "安装方式由你决定，也可以先跳过",
                    egui::FontId::proportional(11.5),
                    theme.dim,
                );
                ui.add_space(40.0);

                ui.label(
                    RichText::new("当前系统未检测到可用的排版引擎")
                        .strong()
                        .color(theme.text),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Pandoc 只负责语义转换，PDF 的物理排版需要 Typst / XeLaTeX / WeasyPrint 之一。推荐 Typst：编译快、中文开箱即用，安装到用户目录、不请求管理员权限。",
                    )
                    .small()
                    .color(theme.dim),
                );
                ui.add_space(10.0);

                if busy {
                    let text = if self.pdf_engine_dialog.progress_text.is_empty() {
                        "正在准备下载 Typst…".to_string()
                    } else {
                        self.pdf_engine_dialog.progress_text.clone()
                    };
                    section(ui, &theme, dark, "安装进度", |ui| {
                        ui.add(
                            egui::ProgressBar::new(self.pdf_engine_dialog.progress_ratio)
                                .text(text)
                                .show_percentage(),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("只写入用户目录，不会改动系统 PATH。")
                                .small()
                                .color(theme.dim),
                        );
                    });
                    ui.add_space(8.0);
                }

                if !self.pdf_engine_dialog.error.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(self.pdf_engine_dialog.error.clone())
                            .small()
                            .color(theme.accent),
                    );
                }

                if self.pdf_engine_dialog.show_manual && !busy {
                    ui.add_space(4.0);
                    section(ui, &theme, dark, "手动安装 / 选择本地引擎", |ui| {
                        ui.label(
                            RichText::new(crate::engine::manual_install_hint())
                                .small()
                                .color(theme.dim),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.hyperlink_to(
                                RichText::new("Typst 官方下载页").small(),
                                crate::engine::TYPST_DOWNLOAD_PAGE,
                            );
                            ui.add_space(8.0);
                            ui.hyperlink_to(
                                RichText::new("GitHub Releases").small(),
                                crate::engine::TYPST_RELEASES_PAGE,
                            );
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if themed_button_with_id(
                                ui,
                                ctx,
                                &theme,
                                dark,
                                DIALOG_ID,
                                "选择本地引擎…",
                                true,
                            ) {
                                pick_engine = true;
                            }
                            ui.add_space(6.0);
                            if themed_button_with_id(
                                ui,
                                ctx,
                                &theme,
                                dark,
                                DIALOG_ID,
                                "重新检测并导出",
                                false,
                            ) {
                                retry_detect = true;
                            }
                        });
                    });
                    ui.add_space(8.0);
                }

                ui.separator();
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if busy {
                            if ui.button("取消安装").clicked() {
                                self.pdf_engine_install.cancel();
                                self.pdf_engine_dialog.progress_text.clear();
                                self.pdf_engine_dialog.error =
                                    crate::engine::INSTALL_CANCELLED.to_string();
                            }
                        } else {
                            if themed_button_with_id(
                                ui,
                                ctx,
                                &theme,
                                dark,
                                DIALOG_ID,
                                "一键安装 Typst",
                                true,
                            ) {
                                install_now = true;
                            }
                            ui.add_space(6.0);
                            if themed_button_with_id(
                                ui,
                                ctx,
                                &theme,
                                dark,
                                DIALOG_ID,
                                "手动安装",
                                false,
                            ) {
                                toggle_manual = true;
                            }
                            ui.add_space(6.0);
                            if themed_button_with_id(
                                ui,
                                ctx,
                                &theme,
                                dark,
                                DIALOG_ID,
                                "暂不安装",
                                false,
                            ) {
                                later = true;
                            }
                        }
                    });
                });
                if !busy {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "一键安装会下载官方 Typst 包并校验 SHA-256；选择「暂不安装」可改用工具页「PDF 导出」或先导出 HTML。",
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
            self.pdf_engine_dialog.pending_options = None;
            if self.status.contains("需要排版引擎") {
                self.status = "已取消 PDF 导出".to_string();
            }
        }
    }
}
