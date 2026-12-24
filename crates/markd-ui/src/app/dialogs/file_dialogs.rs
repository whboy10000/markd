//! 文件与工作区对话框：重命名、删除确认、新建、新建标签、标签管理、切换工作区。

use super::*;

impl MarkdApp {
    pub(super) fn show_file_dialogs(&mut self, ctx: &egui::Context) {
        // ---------------- 重命名 / 删除确认 / 新建 对话框 ----------------
        if let Some((target, _)) = self.rename_dialog.clone() {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            let mut input = std::mem::take(&mut self.rename_dialog)
                .map(|(_, b)| b)
                .unwrap_or_default();
            egui::Window::new("重命名")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!("原路径：{}", target.display()));
                    ui.text_edit_singleline(&mut input);
                    ui.horizontal(|ui| {
                        if ui.button("确定").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if cancel {
                open = false;
            }
            if confirm {
                self.fs_rename(&target, &input);
                self.rename_dialog = None;
            } else if open {
                self.rename_dialog = Some((target, input));
            } else {
                self.rename_dialog = None;
            }
        }

        if let Some(target) = self.delete_confirm.clone() {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            egui::Window::new("删除")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!("确定要删除 {} 吗？", target.display()));
                    ui.label(
                        RichText::new("此操作不可撤销。")
                            .small()
                            .color(self.theme.dim),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("删除").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if cancel {
                open = false;
            }
            if confirm {
                self.fs_delete(&target);
                self.delete_confirm = None;
            } else if !open {
                self.delete_confirm = None;
            }
        }

        if let Some((dir, is_dir, _)) = self.new_dialog.clone() {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            let mut input = std::mem::take(&mut self.new_dialog)
                .map(|(_, _, b)| b)
                .unwrap_or_default();
            let win_title = if is_dir {
                "新建文件夹"
            } else {
                "新建文件"
            };
            egui::Window::new(win_title)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!("位置：{}", dir.display()));
                    ui.text_edit_singleline(&mut input);
                    ui.horizontal(|ui| {
                        if ui.button("确定").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if cancel {
                open = false;
            }
            if confirm {
                self.fs_new(&dir, is_dir, &input);
                self.new_dialog = None;
            } else if open {
                self.new_dialog = Some((dir, is_dir, input));
            } else {
                self.new_dialog = None;
            }
        }

        if self.new_tag_dialog {
            let mut input = std::mem::take(&mut self.new_tag_input);
            let mut open = true;
            let mut cancel = false;
            let mut confirm = false;
            egui::Window::new("新建标签")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(260.0);
                    ui.label(
                        RichText::new("输入标签名称")
                            .size(13.0)
                            .color(self.theme.dim),
                    );
                    ui.add_space(4.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut input)
                            .hint_text("输入标签名称")
                            .desired_width(240.0),
                    );
                    if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        confirm = true;
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("创建").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            self.new_tag_input = input;
            if cancel || !open {
                self.new_tag_dialog = false;
                self.new_tag_input.clear();
            } else if confirm {
                let tag = self
                    .new_tag_input
                    .trim()
                    .trim_start_matches('#')
                    .trim()
                    .to_string();
                if tag.is_empty() {
                    self.status = "标签名称不能为空".to_string();
                } else {
                    let exists = super::home::DEFAULT_TAGS
                        .iter()
                        .any(|(name, _)| *name == tag)
                        || self.config.custom_tags.iter().any(|t| t == &tag)
                        || self.config.file_tags.values().flatten().any(|t| t == &tag);
                    if exists {
                        self.status = format!("标签「{tag}」已存在");
                    } else {
                        self.config.custom_tags.push(tag.clone());
                        self.config.save();
                        self.status = format!("已新建标签「{tag}」");
                    }
                    self.new_tag_dialog = false;
                    self.new_tag_input.clear();
                }
            }
        }

        if let Some(path) = self.tag_dialog_path.clone() {
            let mut input = std::mem::take(&mut self.tag_input);
            let mut open = true;
            let mut cancel = false;
            let mut confirm = false;
            let mut preset_clicked: Option<String> = None;
            let file_name = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| path.to_string_lossy().to_string());
            let existing = self
                .config
                .file_tags
                .get(&path.to_string_lossy().to_string())
                .cloned()
                .unwrap_or_default();
            egui::Window::new("添加标签")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(280.0);
                    ui.label(RichText::new(&file_name).size(13.0).color(self.theme.dim));
                    ui.add_space(4.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut input)
                            .hint_text("输入标签名称")
                            .desired_width(260.0),
                    );
                    if !existing.is_empty() {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("已有标签：{}", existing.join("、")))
                                .size(12.5)
                                .color(self.theme.dim),
                        );
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new("默认标签").size(12.5).color(self.theme.dim));
                    for chunk in super::home::DEFAULT_TAGS.chunks(3) {
                        ui.horizontal(|ui| {
                            for (tag, color) in chunk {
                                let selected = existing.iter().any(|x| x == tag);
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(78.0, 24.0),
                                    egui::Sense::click(),
                                );
                                if ui.is_rect_visible(rect) {
                                    if selected {
                                        ui.painter().rect_filled(
                                            rect,
                                            egui::CornerRadius::same(5),
                                            self.theme.dim.gamma_multiply(0.2),
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            egui::CornerRadius::same(5),
                                            self.theme.dim.gamma_multiply(0.12),
                                        );
                                    }
                                    ui.painter().circle_filled(
                                        rect.left_center() + egui::vec2(12.0, 0.0),
                                        5.0,
                                        *color,
                                    );
                                    ui.painter().text(
                                        rect.left_center() + egui::vec2(22.0, 0.0),
                                        egui::Align2::LEFT_CENTER,
                                        *tag,
                                        egui::FontId::proportional(13.0),
                                        self.theme.text,
                                    );
                                }
                                if resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    preset_clicked = Some((*tag).to_string());
                                }
                            }
                        });
                    }
                    if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        confirm = true;
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("添加").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            self.tag_input = input;
            if let Some(tag) = preset_clicked {
                let key = path.to_string_lossy().to_string();
                let tags = self.config.file_tags.entry(key).or_default();
                if !tags.contains(&tag) {
                    tags.push(tag.clone());
                    self.config.save();
                    self.status = format!("已添加标签「{tag}」");
                } else {
                    self.status = format!("标签「{tag}」已存在");
                }
                self.tag_dialog_path = None;
                self.tag_input.clear();
            } else if cancel || !open {
                self.tag_dialog_path = None;
                self.tag_input.clear();
            } else if confirm {
                let tag = self
                    .tag_input
                    .trim()
                    .trim_start_matches('#')
                    .trim()
                    .to_string();
                if tag.is_empty() {
                    self.status = "标签名称不能为空".to_string();
                } else {
                    let key = path.to_string_lossy().to_string();
                    let tags = self.config.file_tags.entry(key).or_default();
                    if !tags.contains(&tag) {
                        tags.push(tag.clone());
                        self.config.save();
                        self.status = format!("已添加标签「{tag}」");
                    } else {
                        self.status = format!("标签「{tag}」已存在");
                    }
                    self.tag_dialog_path = None;
                    self.tag_input.clear();
                }
            }
        }

        if self.workspace_dialog {
            let mut input = std::mem::take(&mut self.workspace_input);
            let mut open = self.workspace_dialog;
            let mut cancel = false;
            let mut confirm = false;
            let mut pick = false;
            egui::Window::new("设置工作空间")
                .open(&mut open)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("工作空间文件夹路径：");
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut input);
                        if ui
                            .button("选择…")
                            .on_hover_cursor(egui::CursorIcon::Default)
                            .clicked()
                        {
                            pick = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("确定").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            // 原生对话框在 UI 闭包结束后调用，避免阻塞 egui 的构建过程。
            if pick {
                if let Some(p) = rfd::FileDialog::new()
                    .set_title("选择工作区文件夹")
                    .pick_folder()
                {
                    input = p.to_string_lossy().to_string();
                }
            }
            if cancel {
                open = false;
            }
            self.workspace_input = input.clone();
            self.workspace_dialog = open;
            if confirm {
                self.set_workspace(PathBuf::from(input.trim()));
                self.workspace_dialog = false;
            }
        }
    }
}
