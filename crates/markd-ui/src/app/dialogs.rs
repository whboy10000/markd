//! 各功能弹窗：查找、命令面板、设置、关于、文件操作确认等。

use super::*;

/// 字体颜色色板：按钮文字同时是 hover 提示与测试定位用的名字。
const FONT_COLORS: [([u8; 3], &str); 12] = [
    ([0xD9, 0x3A, 0x3A], "红"),
    ([0xE2, 0x7A, 0x1E], "橙"),
    ([0xD9, 0xB3, 0x23], "黄"),
    ([0x3F, 0x9D, 0x5C], "绿"),
    ([0x2E, 0x9E, 0xA8], "青"),
    ([0x3A, 0x6E, 0xD0], "蓝"),
    ([0x8A, 0x54, 0xC4], "紫"),
    ([0xC9, 0x5C, 0x92], "粉"),
    ([0x6B, 0x6B, 0x6B], "灰"),
    ([0x1F, 0x1F, 0x1F], "黑"),
    ([0xEE, 0xEE, 0xEE], "白"),
    ([0x8B, 0x5E, 0x3A], "棕"),
];

/// 色板按钮上的文字按底色明暗取黑或白，浅黄/白底上不会糊成一片。
fn font_color_text(rgb: [u8; 3]) -> Color32 {
    let lum = (rgb[0] as f32 * 0.299 + rgb[1] as f32 * 0.587 + rgb[2] as f32 * 0.114) / 255.0;
    if lum < 0.55 {
        Color32::WHITE
    } else {
        Color32::from_gray(24)
    }
}

impl MarkdApp {
    pub(super) fn windows(&mut self, ctx: &egui::Context) {
        // 只有快速打开面板真的打开时才扫盘。之前每帧都算一次，
        // 工作区在桌面上时要遍历整个目录，CPU 直接被这一个调用吃满。
        let files = if self.palette.open {
            self.quick_open_files()
        } else {
            Vec::new()
        };
        if let Some(cmd) = self.palette.show(ctx, &files) {
            self.execute(cmd, ctx);
        }
        if let Some((path, line)) = self.search.show(ctx, self.root.as_deref()) {
            self.open_file(path);
            self.editor.active = line.min(self.doc.blocks.len().saturating_sub(1));
        }
        if let Some(name) = self.graph.show(ctx, &self.link_docs, &self.theme) {
            if let Some(p) = self.files().into_iter().find(|p| {
                p.file_stem()
                    .map(|s| s.to_string_lossy() == name)
                    .unwrap_or(false)
            }) {
                self.open_file(p);
            }
        }
        if let Some(content) = self.snapshots.show(ctx) {
            self.doc.record();
            self.doc.set_source(&content);
            self.on_changed();
            self.status = "已恢复到所选版本".to_string();
        }
        self.stats.show(ctx, &self.stats_cache, &self.theme);

        if let Some(kind) = self.menu {
            let title = match kind {
                MenuKind::File => "文件",
                MenuKind::Edit => "编辑",
                MenuKind::Paragraph => "段落",
                MenuKind::Format => "格式",
                MenuKind::View => "视图",
                MenuKind::Theme => "主题",
                MenuKind::Window => "窗口",
                MenuKind::Help => "帮助",
            };
            let guard = self.menu_guard;
            self.menu_guard = false;
            let mut chosen: Option<Command> = None;
            let mut dismiss = false;
            let mut open = true;
            let window_resp = egui::Window::new(title)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_pos(egui::pos2(16.0, 64.0))
                .show(ctx, |ui| {
                    if matches!(kind, MenuKind::File | MenuKind::Paragraph) {
                        // 文件 / 段落条目较多，超出高度时内部滚动。
                        egui::ScrollArea::vertical()
                            .max_height(480.0)
                            .show(ui, |ui| {
                                for c in menu_commands(kind) {
                                    if ui.button(c.label()).clicked() {
                                        chosen = Some(c);
                                    }
                                }
                            });
                    } else {
                        for c in menu_commands(kind) {
                            if ui.button(c.label()).clicked() {
                                chosen = Some(c);
                            }
                        }
                    }
                    if kind == MenuKind::Theme {
                        ui.separator();
                        for t in ThemeKind::ALL {
                            if ui.button(t.name()).clicked() {
                                self.config.set_theme(t);
                                self.rebuild_theme();
                                self.config.save();
                                dismiss = true;
                            }
                        }
                    }
                });
            if !open {
                dismiss = true;
            }
            // 打开或切换菜单的那一帧跳过，避免标题按钮的点击被当成「点击外部」。
            if !guard {
                if let Some(inner) = window_resp {
                    if inner.response.clicked_elsewhere() {
                        dismiss = true;
                    }
                }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                dismiss = true;
            }
            if let Some(c) = chosen {
                self.execute(c, ctx);
                dismiss = true;
            }
            if dismiss {
                self.menu = None;
            }
        }

        if self.about {
            egui::Window::new("关于 Markd")
                .open(&mut self.about)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(RichText::new("Markd").heading());
                    ui.label("纯 Rust + egui 从零构建的 Markdown 编辑器");
                    ui.label("自研 AST 解析、块级实时渲染、代码高亮与流程图绘制");
                    ui.separator();
                    ui.label("特色：版本快照、命令面板、全文搜索、双向链接、写作统计");
                    ui.label(RichText::new("本作品为从零实现的独立 Markdown 编辑器").small());
                });
        }

        let (settings_changed, settings_reset) =
            self.settings.show(ctx, &self.theme, &mut self.config);
        if settings_reset {
            self.config = Config::default();
            self.apply_config(ctx);
            self.config.save();
        } else if settings_changed {
            self.apply_config(ctx);
            self.config.save();
        }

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

        if self.workspace_dialog {
            let mut input = std::mem::take(&mut self.workspace_input);
            let mut open = self.workspace_dialog;
            let mut cancel = false;
            let mut confirm = false;
            let mut pick = false;
            egui::Window::new("打开工作区")
                .open(&mut open)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("工作区文件夹路径：");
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
                        if ui.button("打开").clicked() {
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

        // 文档内查找/替换：命中的块滚到视野里，并把命中的文字选中（像 Typora 那样）。
        let fr = self.find.show(ctx, &mut self.doc, &self.theme);
        if let Some(h) = fr.jump {
            self.editor.active = h.block;
            self.editor.scroll_req = Some(h.block);
            self.editor.scroll_top = false;
            if let Some((a, b)) = self.find.hit_chars(&self.doc, h) {
                self.editor.select_req = Some((h.block, a, b));
            }
        }
        if fr.changed {
            self.on_changed();
        }

        if self.exit_dialog {
            self.exit_confirm(ctx);
        }

        if self.link_dialog.open {
            let mut open = true;
            let mut insert = false;
            let mut cancel = false;
            egui::Window::new("插入链接")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("链接地址");
                    let url_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.link_dialog.url)
                            .hint_text("粘贴链接，如 https://example.com")
                            .desired_width(380.0),
                    );
                    if self.link_dialog.focus_url {
                        url_resp.request_focus();
                        self.link_dialog.focus_url = false;
                    }
                    if url_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        insert = true;
                    }
                    ui.add_space(6.0);
                    ui.label("显示文字（留空则直接显示链接地址）");
                    let text_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.link_dialog.text)
                            .hint_text("默认使用选中的文字")
                            .desired_width(380.0),
                    );
                    if text_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        insert = true;
                    }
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
                self.confirm_link_dialog();
            }
            if cancel || !open {
                self.link_dialog.open = false;
            }
        }

        if self.anchor_dialog.open {
            // 列表按需加载：打开弹窗、切目标文件时重算一次（弹窗一开就不再编辑正文）。
            if !self.anchor_dialog.loaded
                || self.anchor_dialog.loaded_file != self.anchor_dialog.file
            {
                self.load_anchor_targets();
            }
            let mut open = true;
            let mut insert = false;
            let mut cancel = false;
            let mut pick: Option<usize> = None;
            // 先把要画的行拷出来：画的时候要改 picked，不能一直借着 anchors。
            let rows: Vec<(usize, u8, String)> = self
                .anchor_dialog
                .anchors
                .iter()
                .enumerate()
                .map(|(i, a)| (i, a.level, a.label()))
                .collect();
            let current_file = self.anchor_dialog.file.clone();
            let base = self
                .doc
                .path
                .as_deref()
                .and_then(|p| p.parent())
                .map(|p| p.to_path_buf());
            // 文件列表在 `load_anchor_targets` 里扫过一次，这里直接用（别每帧扫盘）。
            let files = self.anchor_dialog.files.clone();
            egui::Window::new("插入锚点")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_max_width(460.0);
                    ui.label(
                        "跳到哪个位置：选一个标题，或自己起一个锚点名。生成的是通用的 Markdown 链接，\
                         GitHub / Typora / VS Code 都能跳。",
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("目标");
                        let cur = match &current_file {
                            None => "本文档".to_string(),
                            Some(p) => {
                                let name = match &base {
                                    Some(dir) => crate::image_insert::relative_to(dir, p),
                                    None => p.to_string_lossy().to_string(),
                                };
                                format!("其它文件：{name}")
                            }
                        };
                        egui::ComboBox::from_id_salt("anchor_target_file")
                            .selected_text(cur)
                            .width(300.0)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(current_file.is_none(), "本文档")
                                    .clicked()
                                {
                                    self.anchor_dialog.file = None;
                                }
                                for (p, name) in &files {
                                    let on = current_file.as_deref() == Some(p.as_path());
                                    if ui.selectable_label(on, name).clicked() {
                                        self.anchor_dialog.file = Some(p.clone());
                                    }
                                }
                                if files.is_empty() {
                                    ui.label(
                                        egui::RichText::new("（工作区里没有其它 Markdown 文件）")
                                            .weak(),
                                    );
                                }
                            });
                    });
                    ui.add_space(6.0);
                    ui.label("目标标题");
                    let picked = self.anchor_dialog.picked;
                    egui::Frame::new()
                        .fill(ui.visuals().extreme_bg_color)
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                        .corner_radius(4.0)
                        .inner_margin(4.0)
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(190.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    if rows.is_empty() {
                                        ui.label(
                                            egui::RichText::new(
                                                "这一份里没有标题，也没有 <a id> 锚点；\
                                                 可以直接用下面的自定义锚点名",
                                            )
                                            .weak(),
                                        );
                                    }
                                    for (i, level, label) in &rows {
                                        ui.horizontal(|ui| {
                                            ui.add_space((*level).saturating_sub(1) as f32 * 12.0);
                                            if ui.selectable_label(picked == Some(*i), label).clicked()
                                            {
                                                pick = Some(*i);
                                            }
                                        });
                                    }
                                });
                        });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("自定义锚点");
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.anchor_dialog.custom)
                                .hint_text("留空则用上面选中的标题；填了优先用它")
                                .desired_width(240.0),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            insert = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        let can_node = current_file.is_none();
                        ui.add_enabled_ui(can_node, |ui| {
                            ui.checkbox(
                                &mut self.anchor_dialog.insert_node,
                                "同时在光标处写 <a id=\"…\"></a> 节点",
                            )
                            .on_hover_text(
                                "勾上会在这篇文档光标处写一个锚点节点，别处链接就能用这个名字跳过来",
                            );
                        });
                    });
                    ui.add_space(4.0);
                    ui.label("显示文字（留空用标题原文）");
                    let text_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.anchor_dialog.text)
                            .hint_text("例如：见第三章")
                            .desired_width(380.0),
                    );
                    if self.anchor_dialog.focus_text {
                        text_resp.request_focus();
                        self.anchor_dialog.focus_text = false;
                    }
                    if text_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        insert = true;
                    }
                    ui.add_space(4.0);
                    // 预览将要写进文档的链接地址，用户一眼能看出是本文还是跨文件。
                    let preview = {
                        let custom = crate::anchor::normalize_id(&self.anchor_dialog.custom);
                        let slug = if !custom.is_empty() {
                            custom
                        } else {
                            picked
                                .and_then(|i| self.anchor_dialog.anchors.get(i))
                                .map(|a| a.slug.clone())
                                .unwrap_or_else(|| "（未选）".to_string())
                        };
                        match &current_file {
                            None => format!("#{slug}"),
                            Some(p) => format!(
                                "{}#{slug}",
                                p.file_name().unwrap_or_default().to_string_lossy()
                            ),
                        }
                    };
                    ui.label(egui::RichText::new(format!("将写入：{preview}")).weak());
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
            if let Some(i) = pick {
                self.anchor_dialog.picked = Some(i);
                // 显示文字还空着就顺手填成标题，省得每次都手打。
                if self.anchor_dialog.text.trim().is_empty()
                    && let Some(a) = self.anchor_dialog.anchors.get(i)
                    && !a.title.is_empty()
                {
                    self.anchor_dialog.text = a.title.clone();
                }
            }
            if insert {
                self.confirm_anchor_dialog();
            }
            if cancel || !open {
                self.anchor_dialog.open = false;
            }
        }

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

        // 字体颜色：色板 + 自定义颜色。点「应用」才写回文档，
        // 这样先点工具条丢掉编辑框焦点也不会丢掉选区（editor::wrap 读 last_sel）。
        if self.font_color_dialog.open {
            let mut open = true;
            let mut apply = false;
            let mut cancel = false;
            let chosen = self.font_color_dialog.rgb;
            egui::Window::new("字体颜色")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("给选中文字上色；没有选区时给整行上色")
                            .size(12.0)
                            .color(self.theme.dim),
                    );
                    ui.add_space(4.0);
                    for row in FONT_COLORS.chunks(6) {
                        ui.horizontal(|ui| {
                            for &(rgb, label) in row {
                                let fill = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                                let resp = ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(label)
                                                .color(font_color_text(rgb))
                                                .strong(),
                                        )
                                        .fill(fill)
                                        .min_size(egui::vec2(46.0, 22.0)),
                                    )
                                    .on_hover_text(format!(
                                        "#{:02X}{:02X}{:02X}",
                                        rgb[0], rgb[1], rgb[2]
                                    ));
                                if resp.clicked() {
                                    self.font_color_dialog.rgb = rgb;
                                }
                                if rgb == chosen {
                                    ui.painter().rect_stroke(
                                        resp.rect.expand(1.0),
                                        4,
                                        egui::Stroke::new(2.0, self.theme.accent),
                                        egui::StrokeKind::Outside,
                                    );
                                }
                            }
                        });
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("自定义");
                        ui.color_edit_button_srgb(&mut self.font_color_dialog.rgb);
                        let [r, g, b] = self.font_color_dialog.rgb;
                        ui.label(format!("#{r:02X}{g:02X}{b:02X}"));
                    });
                    ui.add_space(6.0);
                    let [r, g, b] = self.font_color_dialog.rgb;
                    ui.horizontal(|ui| {
                        ui.label("预览");
                        ui.label(
                            RichText::new("Aa 文字颜色")
                                .size(18.0)
                                .strong()
                                .color(Color32::from_rgb(r, g, b)),
                        );
                    });
                    ui.add_space(8.0);
                    let submit =
                        ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
                    ui.horizontal(|ui| {
                        if ui.button("应用").clicked() {
                            apply = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                    if submit {
                        apply = true;
                    }
                });
            if apply {
                self.confirm_font_color_dialog();
            }
            if cancel || !open {
                self.font_color_dialog.open = false;
            }
        }

        // 批注：标签（气泡顶部小字）+ 正文，写 <span data-note=… data-tag=…>。
        if self.comment_dialog.open {
            let mut open = true;
            let mut insert = false;
            let mut cancel = false;
            egui::Window::new("插入批注")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("给选中文字加批注，预览时鼠标悬停即可展开")
                            .size(12.0)
                            .color(self.theme.dim),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("标签");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.comment_dialog.tag)
                                .desired_width(200.0)
                                .hint_text("批注"),
                        );
                    });
                    ui.add_space(4.0);
                    let note_resp = ui.add(
                        egui::TextEdit::multiline(&mut self.comment_dialog.note)
                            .desired_rows(5)
                            .desired_width(420.0)
                            .hint_text("写下这条批注的内容…"),
                    );
                    if self.comment_dialog.focus_note {
                        note_resp.request_focus();
                        self.comment_dialog.focus_note = false;
                    }
                    ui.add_space(4.0);
                    let submit =
                        ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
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
            if insert {
                self.confirm_comment_dialog();
            }
            if cancel || !open {
                self.comment_dialog.open = false;
            }
        }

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

        // Pandoc 导出：左侧选格式、右侧定保存位置，确认后才交给后台进程。
        if self.pandoc_dialog.open {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            let mut pick_dir = false;
            let theme = self.theme.clone();
            let selected = crate::pandoc::format_by_id(&self.pandoc_dialog.format_id)
                .copied()
                .unwrap_or_else(|| *crate::pandoc::format_by_id("html5").unwrap());
            // 预览路径只用于展示；真正的路径在「导出」时按当时的输入重算。
            let preview = Self::pandoc_export_target(
                &self.pandoc_dialog.dir,
                &self.pandoc_dialog.name,
                &selected,
            )
            .display()
            .to_string();
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                cancel = true;
            }
            egui::Window::new("Pandoc 导出")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .default_width(760.0)
                .max_height(560.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        // 左栏：全部 pandoc 输出格式，按分组隔开，可滚动。
                        ui.allocate_ui_with_layout(
                            egui::vec2(230.0, 360.0),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                ui.label(RichText::new("导出格式").strong());
                                ui.add_space(4.0);
                                egui::ScrollArea::vertical()
                                    .auto_shrink([false, false])
                                    .max_height(326.0)
                                    .show(ui, |ui| {
                                        let mut last_group = None;
                                        for f in crate::pandoc::FORMATS {
                                            if last_group != Some(f.group) {
                                                if last_group.is_some() {
                                                    ui.separator();
                                                }
                                                ui.label(
                                                    RichText::new(f.group.label())
                                                        .small()
                                                        .strong()
                                                        .color(theme.dim),
                                                );
                                                last_group = Some(f.group);
                                            }
                                            if ui
                                                .selectable_label(
                                                    f.id == self.pandoc_dialog.format_id,
                                                    f.label,
                                                )
                                                .clicked()
                                            {
                                                self.pandoc_dialog.format_id = f.id.to_string();
                                            }
                                        }
                                    });
                            },
                        );
                        ui.separator();
                        // 右栏：保存位置、文件名与本次导出的预览。
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width(), 360.0),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                ui.label(RichText::new("保存位置").strong());
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.pandoc_dialog.dir)
                                            .hint_text("留空则用当前工作目录")
                                            .desired_width(340.0),
                                    );
                                    if ui.button("选择…").clicked() {
                                        pick_dir = true;
                                    }
                                });
                                ui.add_space(8.0);
                                ui.label(RichText::new("文件名称").strong());
                                ui.add_space(4.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.pandoc_dialog.name)
                                        .hint_text("不含扩展名")
                                        .desired_width(340.0),
                                );
                                ui.add_space(10.0);
                                ui.label(RichText::new("导出预览").strong());
                                ui.add_space(4.0);
                                ui.group(|ui| {
                                    ui.label(
                                        RichText::new(format!("格式：{}", selected.label)).small(),
                                    );
                                    ui.label(
                                        RichText::new(format!("文件：{preview}"))
                                            .small()
                                            .color(theme.dim),
                                    );
                                    if !selected.hint.is_empty() {
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(selected.hint)
                                                .small()
                                                .color(theme.accent),
                                        );
                                    }
                                });
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(
                                        "Pandoc 路径与额外参数可在「偏好设置 → 导出」里修改。",
                                    )
                                    .small()
                                    .color(theme.dim),
                                );
                            },
                        );
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("导出").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            // 原生目录对话框在 UI 闭包结束后调用，避免阻塞 egui 构建。
            if pick_dir {
                if let Some(p) = rfd::FileDialog::new()
                    .set_title("选择导出目录")
                    .pick_folder()
                {
                    self.pandoc_dialog.dir = p.to_string_lossy().to_string();
                }
            }
            if confirm {
                let name = self.pandoc_dialog.name.trim().to_string();
                if name.is_empty() {
                    self.status = "请填写文件名称".to_string();
                } else {
                    let target =
                        Self::pandoc_export_target(&self.pandoc_dialog.dir, &name, &selected);
                    self.pandoc_dialog.open = false;
                    self.export_with_pandoc(ctx, selected, target);
                }
            }
            if cancel || !open {
                self.pandoc_dialog.open = false;
            }
        }

        if self.table_dialog {
            let mut open = true;
            let mut confirm = false;
            let mut cancel = false;
            egui::Window::new("插入表格")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("行数");
                        ui.add(egui::DragValue::new(&mut self.table_rows).range(1..=100));
                        ui.label("列数");
                        ui.add(egui::DragValue::new(&mut self.table_cols).range(1..=20));
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("插入").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if confirm {
                let src = table_template(self.table_rows, self.table_cols);
                editor::insert_template(&mut self.doc, &mut self.editor, &src);
                self.on_changed();
            }
            if confirm || cancel || !open {
                self.table_dialog = false;
            }
        }
    }
}
