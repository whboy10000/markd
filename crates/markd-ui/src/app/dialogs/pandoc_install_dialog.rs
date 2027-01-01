//! 未检测到 Pandoc 时的安装引导弹窗。
//!
//! Markd 安装包不内置 Pandoc（GPL 许可的独立程序）。用户确认 Pandoc 导出时若
//! 检测不到可用的 Pandoc，就弹出本窗口：打开 Pandoc 官网/下载页、选择已安装的
//! 本地可执行文件，或重新检测。检测成功后自动继续之前挂起的导出。

use super::pdf_export_dialog::{section, themed_button_with_id};
use super::*;

const DIALOG_ID: &str = "markd_pandoc_install_dialog";

impl MarkdApp {
    pub(super) fn pandoc_install_dialog(&mut self, ctx: &egui::Context) {
        if !self.pandoc_install_dialog.open {
            return;
        }
        let mut open = true;
        let mut later = false;
        let mut pick = false;
        let mut retry = false;
        let mut open_download = false;
        let theme = self.theme.clone();
        let dark = matches!(theme.kind, ThemeKind::Dark);
        let frame = self.pdf_modal_frame(egui::Margin {
            left: 20,
            right: 20,
            top: 18,
            bottom: 18,
        });
        let backdrop = self.pdf_modal_backdrop();
        let detected = crate::pandoc::detect_pandoc(&self.config.pandoc_path);

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }

        egui::Area::new(egui::Id::unique("markd_pandoc_install_dialog_backdrop"))
            .fixed_pos(egui::Pos2::ZERO)
            .order(egui::Order::Middle)
            .interactable(true)
            .sense(egui::Sense::click())
            .show(ctx, |ui| {
                let rect = ctx.content_rect();
                ui.painter().rect_filled(rect, 0.0, backdrop);
                let resp = ui.interact(
                    rect,
                    egui::Id::unique("markd_pandoc_install_dialog_backdrop_click"),
                    egui::Sense::click(),
                );
                if resp.clicked() {
                    later = true;
                }
            });

        egui::Window::new("安装 Pandoc")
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
                let mark = icon_rect.center();
                p.text(
                    mark,
                    egui::Align2::CENTER_CENTER,
                    "P",
                    egui::FontId::proportional(16.0),
                    theme.accent,
                );
                p.text(
                    egui::pos2(icon_rect.right() + 11.0, icon_rect.top() + 1.0),
                    egui::Align2::LEFT_TOP,
                    "安装 Pandoc",
                    egui::FontId::proportional(16.0),
                    theme.text,
                );
                p.text(
                    egui::pos2(icon_rect.right() + 11.0, icon_rect.top() + 19.0),
                    egui::Align2::LEFT_TOP,
                    "Pandoc 导出使用外部 Pandoc 程序",
                    egui::FontId::proportional(11.5),
                    theme.dim,
                );
                ui.add_space(40.0);

                ui.label(
                    RichText::new("当前系统未检测到可用的 Pandoc")
                        .strong()
                        .color(theme.text),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Markd 安装包不再内置 Pandoc（它是一个采用 GPL 许可的独立程序）。请先从 Pandoc 官网或系统包管理器安装；已经装过但不在 PATH 里的话，可以直接选择它的可执行文件。",
                    )
                    .small()
                    .color(theme.dim),
                );
                ui.add_space(8.0);

                let status = match &detected {
                    Some(found) => format!(
                        "已检测到：{}（{}）",
                        found.path,
                        found.version.as_deref().unwrap_or("pandoc")
                    ),
                    None => "当前状态：未检测到".to_string(),
                };
                ui.label(
                    RichText::new(status)
                        .small()
                        .color(if detected.is_some() {
                            theme.dim
                        } else {
                            theme.accent
                        }),
                );

                if !self.pandoc_install_dialog.error.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(self.pandoc_install_dialog.error.clone())
                            .small()
                            .color(theme.accent),
                    );
                }

                ui.add_space(6.0);
                section(ui, &theme, dark, "安装与选择", |ui| {
                    ui.label(
                        RichText::new(
                            "macOS 可执行 brew install pandoc，Windows 可用 winget install --source winget --exact JohnMacFarlane.Pandoc，Linux 可用 apt / dnf 安装；也可以直接下载官方安装包。",
                        )
                        .small()
                        .color(theme.dim),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.hyperlink_to(
                            RichText::new("Pandoc 安装说明").small(),
                            crate::pandoc::DOWNLOAD_PAGE,
                        );
                        ui.add_space(8.0);
                        ui.hyperlink_to(
                            RichText::new("GitHub Releases").small(),
                            crate::pandoc::RELEASES_PAGE,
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
                            "选择本地 Pandoc…",
                            true,
                        ) {
                            pick = true;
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
                            retry = true;
                        }
                    });
                });
                ui.add_space(8.0);

                ui.separator();
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if themed_button_with_id(
                            ui,
                            ctx,
                            &theme,
                            dark,
                            DIALOG_ID,
                            "打开下载页",
                            true,
                        ) {
                            open_download = true;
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
                    });
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "选择本地文件或重新检测成功后，会自动继续刚才挂起的 Pandoc 导出；也可以在「偏好设置 → 导出」里记住可执行文件路径。",
                    )
                    .small()
                    .color(theme.dim),
                );
            });

        if open_download {
            super::super::tabs::open_external_url(crate::pandoc::DOWNLOAD_PAGE);
        }
        // 原生文件对话框在 UI 闭包结束后调用，避免阻塞 egui 构建。
        if pick
            && let Some(p) = rfd::FileDialog::new()
                .set_title("选择 Pandoc 可执行文件")
                .pick_file()
        {
            self.confirm_pandoc_install(ctx, p);
        }
        if retry {
            match crate::pandoc::detect_pandoc(&self.config.pandoc_path) {
                Some(found) => {
                    self.confirm_pandoc_install(ctx, std::path::PathBuf::from(found.path));
                }
                None => {
                    self.pandoc_install_dialog.error =
                        "仍未检测到 Pandoc，请先安装，或直接选择本地可执行文件。".to_string();
                }
            }
        }
        if later || !open {
            self.pandoc_install_dialog.open = false;
            self.pandoc_install_dialog.pending_target = None;
            self.pandoc_install_dialog.pending_format = None;
            self.pandoc_install_dialog.pending_options = None;
            if self.status.contains("需要先安装 Pandoc") {
                self.status = "已取消 Pandoc 导出".to_string();
            }
        }
    }

    /// 确认一个可用的 Pandoc 可执行文件：记住绝对路径并自动继续挂起的导出。
    pub(crate) fn confirm_pandoc_install(&mut self, ctx: &egui::Context, path: std::path::PathBuf) {
        let raw = path.to_string_lossy().to_string();
        match crate::pandoc::probe(&raw) {
            Some(found) => {
                self.config.pandoc_path = found.path;
                self.config.save();
                let target = self.pandoc_install_dialog.pending_target.take();
                let format = self.pandoc_install_dialog.pending_format.take();
                let options = self
                    .pandoc_install_dialog
                    .pending_options
                    .take()
                    .unwrap_or_default();
                self.pandoc_install_dialog.open = false;
                self.pandoc_install_dialog.error.clear();
                if let Some(target) = target {
                    let fmt = format.unwrap_or_else(|| {
                        crate::pandoc::format_by_id(&self.config.pandoc_format)
                            .copied()
                            .unwrap_or_else(|| *crate::pandoc::format_by_id("pdf").unwrap())
                    });
                    self.export_with_pandoc_options(ctx, fmt, target, options, None);
                } else {
                    self.status = "已设置 Pandoc 可执行文件".to_string();
                }
            }
            None => {
                self.pandoc_install_dialog.error =
                    "所选文件无法作为 Pandoc 运行（--version 检测失败），请重新选择。".to_string();
            }
        }
    }
}
