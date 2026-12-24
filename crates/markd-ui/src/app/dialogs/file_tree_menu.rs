//! 文件树右键菜单：新建文件/文件夹、重命名、复制路径、删除前确认等。

use super::*;

impl MarkdApp {
    pub(super) fn show_file_tree_menu(&mut self, ctx: &egui::Context) {
        // ---------------- 文件树右键菜单 ----------------
        if let Some((target, pos)) = self.ctx_menu.clone() {
            #[derive(PartialEq)]
            enum FileMenuAction {
                Open,
                CopyPath,
                CopyRelative,
                CopyFile,
                CutFile,
                Paste,
                Rename,
                Delete,
                Reveal,
                NewFile,
                NewDir,
            }
            let mut chosen: Option<FileMenuAction> = None;
            let is_dir = target.is_dir();
            let reveal_label = if cfg!(target_os = "macos") {
                "在 Finder 中显示"
            } else {
                "在文件管理器中显示"
            };
            let area = egui::Area::new(egui::Id::unique("file_ctx_menu"))
                .fixed_pos(pos)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(self.theme.panel)
                        .stroke(egui::Stroke::new(1.0, self.theme.border))
                        .corner_radius(6.0)
                        .inner_margin(6.0)
                        .show(ui, |ui| {
                            ui.set_min_width(170.0);
                            ui.style_mut().interaction.selectable_labels = false;
                            ui.style_mut().spacing.item_spacing.y = 2.0;
                            if !is_dir
                                && ui
                                    .add(
                                        egui::Button::new("打开")
                                            .frame(false)
                                            .min_size(egui::vec2(158.0, 20.0)),
                                    )
                                    .clicked()
                            {
                                chosen = Some(FileMenuAction::Open);
                            }
                            if ui
                                .add(
                                    egui::Button::new("复制路径")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::CopyPath);
                            }
                            if ui
                                .add(
                                    egui::Button::new("复制相对路径")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::CopyRelative);
                            }
                            ui.separator();
                            if ui
                                .add(
                                    egui::Button::new("复制")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::CopyFile);
                            }
                            if ui
                                .add(
                                    egui::Button::new("剪切")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::CutFile);
                            }
                            let paste_enabled = self.file_clipboard.is_some();
                            if ui
                                .add_enabled(
                                    paste_enabled,
                                    egui::Button::new("粘贴")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::Paste);
                            }
                            ui.separator();
                            if ui
                                .add(
                                    egui::Button::new("重命名")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::Rename);
                            }
                            if ui
                                .add(
                                    egui::Button::new("删除")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::Delete);
                            }
                            ui.separator();
                            if ui
                                .add(
                                    egui::Button::new("新建文件")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::NewFile);
                            }
                            if ui
                                .add(
                                    egui::Button::new("新建文件夹")
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::NewDir);
                            }
                            ui.separator();
                            if ui
                                .add(
                                    egui::Button::new(reveal_label)
                                        .frame(false)
                                        .min_size(egui::vec2(158.0, 20.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(FileMenuAction::Reveal);
                            }
                        });
                });
            // 点在菜单外面：收起菜单。
            let clicked_outside = ctx.input(|i| i.pointer.primary_clicked())
                && !area
                    .response
                    .rect
                    .contains(ctx.input(|i| i.pointer.interact_pos().unwrap_or(egui::Pos2::ZERO)));
            if chosen.is_some() || clicked_outside {
                self.ctx_menu = None;
            }
            if let Some(act) = chosen {
                match act {
                    FileMenuAction::Open => {
                        if target.is_file() {
                            self.open_file(target.clone());
                        }
                    }
                    FileMenuAction::CopyPath => self.copy_file_path(&target, false, ctx),
                    FileMenuAction::CopyRelative => self.copy_file_path(&target, true, ctx),
                    FileMenuAction::CopyFile => {
                        self.file_clipboard = Some((target.clone(), false));
                        self.status = "已复制文件".to_string();
                    }
                    FileMenuAction::CutFile => {
                        self.file_clipboard = Some((target.clone(), true));
                        self.status = "已剪切文件".to_string();
                    }
                    FileMenuAction::Paste => {
                        let dest = if is_dir {
                            target.clone()
                        } else {
                            target
                                .parent()
                                .map(|p| p.to_path_buf())
                                .unwrap_or_else(|| target.clone())
                        };
                        self.fs_paste(&dest);
                    }
                    FileMenuAction::Rename => {
                        let name = target
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        self.rename_dialog = Some((target.clone(), name));
                    }
                    FileMenuAction::Delete => {
                        self.delete_confirm = Some(target.clone());
                    }
                    FileMenuAction::Reveal => self.reveal_in_system(&target),
                    FileMenuAction::NewFile => {
                        let dir = if is_dir {
                            target.clone()
                        } else {
                            target
                                .parent()
                                .map(|p| p.to_path_buf())
                                .unwrap_or_else(|| target.clone())
                        };
                        self.new_dialog = Some((dir, false, String::new()));
                    }
                    FileMenuAction::NewDir => {
                        let dir = if is_dir {
                            target.clone()
                        } else {
                            target
                                .parent()
                                .map(|p| p.to_path_buf())
                                .unwrap_or_else(|| target.clone())
                        };
                        self.new_dialog = Some((dir, true, String::new()));
                    }
                }
            }
        }
    }
}
