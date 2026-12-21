//! 各功能弹窗：查找、命令面板、设置、关于、文件操作确认等。

use super::mindmap_export::MindExportKind;
use super::*;
use crate::render::{
    BasicStyle, BracketStyle, MindConnector, MindDir, MindFont, MindFontWeight, MindShape,
    MindSkeleton, MindTextAlign, MindThemeKind,
};

pub(crate) mod architecture;
pub(crate) mod git_graph;
pub(crate) mod mindmap;
use mindmap::*;

/// 思维导图画布底部两条浮层（左状态条 / 右主按钮）的统一高度，
/// 两边必须一致，否则并排看会一高一低。
const MIND_BAR_H: f32 = 32.0;

/// 思维导图统计：主题数（非空行）、字数（按空白分词 + 每个 CJK 记 1）、
/// 字符数（不计空白）。口径与主文档「写作统计」一致。
fn mindmap_stats(text: &str) -> (usize, usize, usize) {
    fn is_cjk(c: char) -> bool {
        matches!(
            c as u32,
            0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3040..=0x30FF | 0xAC00..=0xD7AF
        )
    }
    let mut topics = 0;
    let mut words = 0;
    let mut chars = 0;
    for line in text.lines() {
        if !line.trim().is_empty() {
            topics += 1;
        }
        words += line.split_whitespace().count();
        for c in line.chars() {
            if !c.is_whitespace() {
                chars += 1;
                if is_cjk(c) {
                    words += 1;
                }
            }
        }
    }
    (topics, words, chars)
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
                        || self
                            .config
                            .file_tags
                            .values()
                            .flatten()
                            .any(|t| t == &tag);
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
                    ui.label(
                        RichText::new(&file_name)
                            .size(13.0)
                            .color(self.theme.dim),
                    );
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
                    ui.label(
                        RichText::new("默认标签")
                            .size(12.5)
                            .color(self.theme.dim),
                    );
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
                                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
                                {
                                    preset_clicked = Some((*tag).to_string());
                                }
                            }
                        });
                    }
                    if resp.has_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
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

        // 架构图编辑器：当前是可拖出主窗口的独立窗口外壳，画布功能后续再接。
        self.show_architecture_dialog(ctx);

        // Git 图编辑器：独立事件列表 + 自研提交历史画布预览。
        self.show_git_graph_dialog(ctx);

        // 思维导图编辑器：画布上点选 / 双击改字，左侧大纲批量编辑，顶栏调结构、
        // 布局、配色与背景。画布与正文共用同一套 Painter + 子树缓存渲染器。
        if self.mindmap_dialog.open {
            let detached = self.mindmap_dialog.detached;
            let mut draw = |ctx: &egui::Context| {
                if detached && ctx.input(|i| i.viewport().close_requested()) {
                    self.mindmap_dialog.open = false;
                    self.mindmap_dialog.detached = false;
                    return;
                }
                let mut op: Option<&str> = None;
                let mut clicked: Option<(usize, egui::Rect)> = None;
                let mut double_clicked: Option<(usize, egui::Rect)> = None;
                let mut drag_start: Option<(usize, egui::Vec2, egui::Pos2, egui::Vec2)> = None;
                // 框选 / 平移起点跨帧保存在 dialog 里：drag_started 只在按下那帧上报，
                // 用局部变量会在松开帧重置为 None，框选完成不了。
                let mut pan_start = self.mindmap_dialog.pan_start;
                let mut box_start = self.mindmap_dialog.box_start;
                let mut pan_origin = self.mindmap_dialog.pan_origin;
                let mut scroll = self.mindmap_dialog.canvas_scroll;
                let mut nodes: Vec<(usize, egui::Rect)> = Vec::new();
                let mut content_size = egui::Vec2::ZERO;
                let mut canvas_origin = egui::Vec2::ZERO;
                let mut viewport_size = egui::Vec2::ZERO;
                let theme = self.theme.clone();
                let mut style = self.mindmap_dialog.style.clone();
                let mut tab = self.mindmap_dialog.ribbon_tab;
                let mut collapsed = self.mindmap_dialog.outline_collapsed;
                let mut settings_open = self.mindmap_dialog.settings_open;
                let mut settings_tab = self.mindmap_dialog.settings_tab;
                let mut skeleton_open = self.mindmap_dialog.skeleton_open;
                let mut zoom = self.mindmap_dialog.zoom.max(0.4);
                let mut find_open = self.mindmap_dialog.find_open;
                let find_was_open = find_open;
                let mut find = self.mindmap_dialog.find.clone();
                let mut replace = self.mindmap_dialog.replace.clone();
                let mut prompt = self.mindmap_dialog.prompt;
                let prompt_was = prompt;
                let mut prompt_text = self.mindmap_dialog.prompt_text.clone();
                let mut relation_target = self.mindmap_dialog.relation_target;
                let mut export_open = self.mindmap_dialog.export_open;
                let mut export_format = self.mindmap_dialog.export_format;
                let mut export_high = self.mindmap_dialog.export_high_quality;
                let mut export_watermark = self.mindmap_dialog.export_watermark;
                let mut export_watermark_text = self.mindmap_dialog.export_watermark_text.clone();
                let mut export_transparent = self.mindmap_dialog.export_transparent;
                let mut export_selected = self.mindmap_dialog.export_selected_only;
                let mut export_preview_zoom = self.mindmap_dialog.export_preview_zoom;
                let mut export_pdf = false;
                let mut export_kind: Option<MindExportKind> = None;
                let mut ai_expand = false;
                let mut icon_pick: Option<String> = None;
                let mut canvas_rect = egui::Rect::NOTHING;
                let mut context_edit = false;
                let mut canvas_hovered = false;
                let pan_mode = self.mindmap_dialog.pan_mode;
                let mut recenter = false;
                let seq = self.mindmap_dialog.open_seq;
                let is_edit = self.mindmap_dialog.target_block.is_some();
                let title = if is_edit {
                    "编辑思维导图"
                } else {
                    "插入思维导图"
                };
                let editing = self.mindmap_dialog.editing_line.is_some();
                let before_edit = self.mindmap_dialog.text.clone();
                if ctx.input(|i| i.key_pressed(egui::Key::Escape))
                    && !editing
                    && prompt.is_none()
                    && !find_open
                    && !export_open
                {
                    op = Some("cancel");
                }
                // 固定初始尺寸，但允许用户手动拖拽窗口边缘调整大小。
                let screen = ctx.content_rect();
                // 弹窗必须完整落在主界面里：尺寸和位置都按可视区域收一口，
                // 否则在小窗口下边框会跑到界面外，缩放把手也够不到。
                let margin = 10.0;
                let max_w = (screen.width() - margin * 2.0).max(480.0);
                let max_h = (screen.height() - margin * 2.0).max(300.0);
                // 最小尺寸要盖住功能区（样式页 14 个按钮不换行）和画布行的自然高度，
                // 否则用户一拖小，内容就把窗口顶回去，看起来像“自动扩大”。
                let min_w = 920.0_f32.min(max_w);
                let min_h = 420.0_f32.min(max_h);
                // 独立窗口时内层严格铺满原生窗口，避免四周露出深色底色形成黑边。
                let win_size = if detached {
                    screen.size().max(egui::vec2(min_w, min_h))
                } else {
                    egui::vec2(980.0, 460.0)
                        .min(egui::vec2(max_w, max_h))
                        .max(egui::vec2(min_w, min_h))
                };
                // 自绘标题栏：内置标题栏只会重复显示标题和关闭按钮，白白占一行高度。
                // 关掉内置标题栏后自己记录位置，用顶部拖动手柄移动窗口。
                let default_pos = egui::pos2(
                    (screen.center().x - win_size.x * 0.5).clamp(
                        screen.left() + margin,
                        (screen.right() - margin - win_size.x).max(screen.left() + margin),
                    ),
                    (TITLEBAR_HEIGHT + 6.0).clamp(
                        screen.top() + margin,
                        (screen.bottom() - margin - win_size.y).max(screen.top() + margin),
                    ),
                );
                let win_pos = if detached {
                    screen.min
                } else {
                    // 位置交给 egui 的 constrain 按窗口真实尺寸收进可视区域；
                    // 这里只负责给出一个合理初始位置。
                    self.mindmap_dialog.pos.unwrap_or(default_pos)
                };
                let mut drag_delta = egui::Vec2::ZERO;
                let mut window = egui::Window::new(title)
                    .id(egui::Id::NULL.with("markd_mindmap_editor").with(seq))
                    .collapsible(false)
                    .title_bar(false)
                    .movable(false)
                    // 去掉出现时的淡入动画，点开就是最终大小。
                    .fade_in(false)
                    .current_pos(win_pos);
                window = if detached {
                    // 独立窗口：去掉圆角和外投影，内层与原生窗口完全重合，不留黑边。
                    let mut frame = egui::Frame::window(&ctx.style_of(ctx.theme()))
                        .corner_radius(0.0)
                        .shadow(egui::epaint::Shadow::NONE);
                    frame.inner_margin.bottom = 0;
                    window.frame(frame).fixed_size(win_size).resizable(false)
                } else {
                    // 底部不留窗口内边距，画布滚动条可以贴住窗口最下端。
                    let mut frame = egui::Frame::window(&ctx.style_of(ctx.theme()));
                    frame.inner_margin.bottom = 0;
                    window
                        .frame(frame)
                        .resizable(true)
                        .default_size(win_size)
                        .min_width(min_w)
                        .min_height(min_h)
                        // 上限就是主界面可视区域，拖不出界面外。
                        .max_width(max_w)
                        .max_height(max_h)
                };
                let window_resp = window
                .show(ctx, |ui| {
                    // 标题行：整条空白区域都可以拖动窗口；页签和关闭按钮在它们自己的矩形里优先响应。
                    let (row, drag_bar) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 26.0),
                        egui::Sense::drag(),
                    );
                    if drag_bar.dragged() {
                        if detached {
                            // 独立窗口：交给系统拖动整个原生窗口。
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        } else {
                            drag_delta += drag_bar.drag_delta();
                        }
                    }
                    drag_bar
                        .on_hover_cursor(egui::CursorIcon::Grab)
                        .on_hover_text("按住拖动窗口");
                    let mut left = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(row)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    left.add(egui::Label::new(egui::RichText::new(title).strong()));
                    // 页签直接画在窗口这一层：之前用独立 Area 会被窗口底色盖住导致看不见。
                    // 四个页签按自身宽度整体居中，点谁切到谁。
                    let tabs = ["开始", "样式", "插入", "导出"];
                    let font = egui::TextStyle::Button.resolve(ui.style());
                    let text_color = ui.visuals().text_color();
                    let pad = 10.0;
                    let gap = 8.0;
                    let widths: Vec<f32> = tabs
                        .iter()
                        .map(|label| {
                            ui.fonts_mut(|f| {
                                f.layout_no_wrap((*label).to_owned(), font.clone(), text_color)
                                    .size()
                                    .x
                            }) + pad * 2.0
                        })
                        .collect();
                    let total =
                        widths.iter().sum::<f32>() + gap * (tabs.len() - 1) as f32;
                    let mut x = row.center().x - total / 2.0;
                    for (i, label) in tabs.iter().enumerate() {
                        let tab_rect = egui::Rect::from_min_size(
                            egui::pos2(x, row.top()),
                            egui::vec2(widths[i], row.height()),
                        );
                        let resp = ui.interact(
                            tab_rect,
                            ui.scope_id().with(("markd_mindmap_tab", i)),
                            egui::Sense::click(),
                        );
                        if resp.hovered() {
                            ui.painter().rect_filled(
                                tab_rect,
                                4.0,
                                ui.visuals().widgets.hovered.bg_fill,
                            );
                        }
                        ui.painter().text(
                            tab_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            *label,
                            font.clone(),
                            if tab == i { theme.accent } else { text_color },
                        );
                        if tab == i {
                            ui.painter().hline(
                                egui::Rangef::new(
                                    tab_rect.left() + 8.0,
                                    tab_rect.right() - 8.0,
                                ),
                                tab_rect.bottom() - 2.0,
                                egui::Stroke::new(2.0, theme.accent),
                            );
                        }
                        if resp.clicked() {
                            tab = i;
                        }
                        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        x += widths[i] + gap;
                    }
                    let mut right = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(row)
                            .layout(egui::Layout::right_to_left(egui::Align::Center)),
                    );
                    if right
                        .add(
                            egui::Button::new(egui::RichText::new("✕").size(15.0)).frame(false),
                        )
                        .on_hover_text("关闭（Esc）")
                        .clicked()
                    {
                        op = Some("cancel");
                    }
                    ui.separator();
                    let count = match tab {
                        0 => 15,
                        1 => 14,
                        2 => 10,
                        _ => 9,
                    };
                    let spacing = ui.spacing().item_spacing.x;
                    let total = count as f32 * super::TOOLBOX_WIDTH
                        + (count as f32 - 1.0) * spacing;
                    let lead = ((ui.available_width() - total) * 0.5).max(0.0);
                    // 功能栏始终单行：窗口再窄也只横向滚动，不再折行把窗口撑高。
                    egui::ScrollArea::horizontal()
                        .id_salt(("markd_mind_toolbar", tab))
                        .auto_shrink([false, true])
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                        )
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.add_space(lead);
                                match tab {
                        0 => {
                            let r = mind_tool_toggle(
                                ui,
                                "search",
                                "查找替换",
                                find_open,
                                true,
                                "在大纲里查找 / 替换文字",
                                &theme,
                            );
                            if r.clicked() {
                                find_open = !find_open;
                            }
                            let r = mind_tool_toggle(
                                ui,
                                "undo",
                                "撤销",
                                false,
                                !self.mindmap_dialog.undo.is_empty(),
                                "撤销大纲编辑",
                                &theme,
                            );
                            if r.clicked() {
                                op = Some("undo");
                            }
                            let r = mind_tool_toggle(
                                ui,
                                "redo",
                                "重做",
                                false,
                                !self.mindmap_dialog.redo.is_empty(),
                                "重做大纲编辑",
                                &theme,
                            );
                            if r.clicked() {
                                op = Some("redo");
                            }
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "topic",
                                "主题",
                                "新增子主题 / 同级主题 / 父主题",
                            );
                            let selected = self.mindmap_dialog.selected_line.unwrap_or(0);
                            egui::Popup::menu(&r).show(|ui| {
                                ui.set_min_width(160.0);
                                let mut picked = false;
                                if ui.button("＋  子主题").clicked() {
                                    op = Some("child");
                                    picked = true;
                                }
                                let can_sibling = selected != 0;
                                if ui
                                    .add_enabled(can_sibling, egui::Button::new("↔  同级主题"))
                                    .on_disabled_hover_text("中心主题没有同级主题")
                                    .clicked()
                                {
                                    op = Some("sibling");
                                    picked = true;
                                }
                                if ui
                                    .add_enabled(can_sibling, egui::Button::new("↕  父主题"))
                                    .on_disabled_hover_text("中心主题不能再加父主题")
                                    .clicked()
                                {
                                    op = Some("parent");
                                    picked = true;
                                }
                                if picked {
                                    ui.close();
                                }
                            });
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "collapse",
                                "收起",
                                "收起全部主题 / 收起子主题 / 同级子主题",
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                ui.set_min_width(200.0);
                                let nodes =
                                    crate::render::parse_mindmap(&self.mindmap_dialog.text);
                                let has_children = |idx: usize| {
                                    nodes.iter().any(|n| n.parent == Some(idx))
                                };
                                let mut picked = false;
                                if ui.button("收起全部主题").clicked() {
                                    style.collapsed = nodes
                                        .iter()
                                        .enumerate()
                                        .filter(|(i, _)| has_children(*i))
                                        .map(|(_, n)| n.line)
                                        .collect();
                                    picked = true;
                                }
                                let selected_idx =
                                    self.mindmap_dialog.selected_line.and_then(|line| {
                                        nodes.iter().position(|n| n.line == line)
                                    });
                                let can_child = selected_idx
                                    .map(has_children)
                                    .unwrap_or(false);
                                if ui
                                    .add_enabled(
                                        can_child,
                                        egui::Button::new("收起子主题"),
                                    )
                                    .on_disabled_hover_text("请选择一个带子主题的节点")
                                    .clicked()
                                {
                                    if let Some(i) = selected_idx {
                                        let line = nodes[i].line;
                                        if !style.collapsed.contains(&line) {
                                            style.collapsed.push(line);
                                        }
                                    }
                                    picked = true;
                                }
                                let can_sibling = selected_idx
                                    .and_then(|i| nodes[i].parent)
                                    .map(|p| {
                                        nodes.iter().enumerate().any(|(j, n)| {
                                            n.parent == Some(p) && has_children(j)
                                        })
                                    })
                                    .unwrap_or(false);
                                if ui
                                    .add_enabled(
                                        can_sibling,
                                        egui::Button::new("收起同级全部子主题"),
                                    )
                                    .on_disabled_hover_text("请选择一个有同级子主题的节点")
                                    .clicked()
                                {
                                    if let Some(p) =
                                        selected_idx.and_then(|i| nodes[i].parent)
                                    {
                                        let lines: Vec<usize> = nodes
                                            .iter()
                                            .enumerate()
                                            .filter(|(j, n)| {
                                                n.parent == Some(p) && has_children(*j)
                                            })
                                            .map(|(_, n)| n.line)
                                            .collect();
                                        for line in lines {
                                            if !style.collapsed.contains(&line) {
                                                style.collapsed.push(line);
                                            }
                                        }
                                    }
                                    picked = true;
                                }
                                if picked {
                                    ui.close();
                                }
                            });
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "expand",
                                "展开",
                                "展开全部主题 / 展开子主题 / 同级子主题",
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                ui.set_min_width(200.0);
                                let nodes =
                                    crate::render::parse_mindmap(&self.mindmap_dialog.text);
                                let mut picked = false;
                                if ui
                                    .add_enabled(
                                        !style.collapsed.is_empty(),
                                        egui::Button::new("展开全部主题"),
                                    )
                                    .on_disabled_hover_text("当前没有收起的主题")
                                    .clicked()
                                {
                                    style.collapsed.clear();
                                    picked = true;
                                }
                                let selected_idx =
                                    self.mindmap_dialog.selected_line.and_then(|line| {
                                        nodes.iter().position(|n| n.line == line)
                                    });
                                let can_child = selected_idx
                                    .map(|i| style.collapsed.contains(&nodes[i].line))
                                    .unwrap_or(false);
                                if ui
                                    .add_enabled(
                                        can_child,
                                        egui::Button::new("展开子主题"),
                                    )
                                    .on_disabled_hover_text("请选择一个已收起的节点")
                                    .clicked()
                                {
                                    if let Some(i) = selected_idx {
                                        let line = nodes[i].line;
                                        style.collapsed.retain(|&l| l != line);
                                    }
                                    picked = true;
                                }
                                let can_sibling = selected_idx
                                    .and_then(|i| nodes[i].parent)
                                    .map(|p| {
                                        nodes.iter().enumerate().any(|(_, n)| {
                                            n.parent == Some(p)
                                                && style.collapsed.contains(&n.line)
                                        })
                                    })
                                    .unwrap_or(false);
                                if ui
                                    .add_enabled(
                                        can_sibling,
                                        egui::Button::new("展开同级全部子主题"),
                                    )
                                    .on_disabled_hover_text("请选择一个有同级收起的节点")
                                    .clicked()
                                {
                                    if let Some(p) =
                                        selected_idx.and_then(|i| nodes[i].parent)
                                    {
                                        let lines: Vec<usize> = nodes
                                            .iter()
                                            .filter(|n| n.parent == Some(p))
                                            .map(|n| n.line)
                                            .collect();
                                        style
                                            .collapsed
                                            .retain(|l| !lines.contains(l));
                                    }
                                    picked = true;
                                }
                                if picked {
                                    ui.close();
                                }
                            });
                            let (outline_label, outline_hint) = if collapsed {
                                ("展开大纲", "显示左侧大纲，画布会相应变窄")
                            } else {
                                ("收起大纲", "隐藏左侧大纲，给画布腾出空间")
                            };
                            let r = mind_tool_toggle(
                                ui,
                                "list",
                                outline_label,
                                !collapsed,
                                true,
                                outline_hint,
                                &theme,
                            );
                            if r.clicked() {
                                collapsed = !collapsed;
                            }
                            let r = mind_tool_toggle(
                                ui,
                                "align",
                                "自动对齐",
                                false,
                                true,
                                "清除手动拖动，整棵树回到等距自动版式",
                                &theme,
                            );
                            if r.clicked() {
                                op = Some("reset_pos");
                            }
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "paragraph",
                                "字体",
                                "选择节点字体",
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                ui.set_min_width(190.0);
                                let mut picked = false;
                                egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                                    if ui
                                        .selectable_label(
                                            !style.mono
                                                && style.font_family == crate::render::MindFont::System,
                                            "系统默认",
                                        )
                                        .clicked()
                                    {
                                        style.font_family = crate::render::MindFont::System;
                                        style.mono = false;
                                        picked = true;
                                    }
                                    if ui.selectable_label(style.mono, "等宽字体").clicked() {
                                        style.mono = true;
                                        picked = true;
                                    }
                                    ui.separator();
                                    ui.label(
                                        egui::RichText::new("免费商用").small().color(theme.dim),
                                    );
                                    for font in [
                                        crate::render::MindFont::SourceHanSans,
                                        crate::render::MindFont::SourceHanSerif,
                                        crate::render::MindFont::PuhuiTi,
                                        crate::render::MindFont::CangErYuMo,
                                        crate::render::MindFont::Beau,
                                        crate::render::MindFont::Bertha,
                                        crate::render::MindFont::Brela,
                                    ] {
                                        if ui
                                            .selectable_label(
                                                !style.mono && style.font_family == font,
                                                font.label(),
                                            )
                                            .clicked()
                                        {
                                            style.font_family = font;
                                            style.mono = false;
                                            picked = true;
                                        }
                                    }
                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new("更多免费字体")
                                            .small()
                                            .color(theme.dim),
                                    );
                                    for font in [
                                        crate::render::MindFont::SmileySans,
                                        crate::render::MindFont::LxgwWenKai,
                                        crate::render::MindFont::GlowSans,
                                        crate::render::MindFont::ChillRound,
                                        crate::render::MindFont::ZcoolKuaiLe,
                                    ] {
                                        if ui
                                            .selectable_label(
                                                !style.mono && style.font_family == font,
                                                font.label(),
                                            )
                                            .clicked()
                                        {
                                            style.font_family = font;
                                            style.mono = false;
                                            picked = true;
                                        }
                                    }
                                });
                                ui.separator();
                                ui.label(
                                    egui::RichText::new("未安装的字体会自动回退到系统默认")
                                        .small()
                                        .color(theme.dim),
                                );
                                if picked {
                                    ui.close();
                                }
                            });
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "h1",
                                "字号",
                                "选择节点字号",
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                for s in [12_u16, 14, 16, 18, 20, 24, 28, 32] {
                                    if ui
                                        .selectable_value(
                                            &mut style.font_size,
                                            s,
                                            format!("{s}pt"),
                                        )
                                        .clicked()
                                    {
                                        ui.close();
                                    }
                                }
                            });
                            let all_sel = self.mindmap_dialog.select_all;
                            let bold_idx = self.mindmap_selected_index();
                            // 只有中心主题（第一个节点）默认加粗，其余节点按全局/自身覆盖判断。
                            let bold_depth = usize::from(bold_idx != 0);
                            // 全选时作用于整张图；否则只改当前选中的节点。
                            let bold_on = if all_sel {
                                style.bold
                            } else {
                                style.node_is_bold(bold_idx, bold_depth)
                            };
                            let r = mind_tool_toggle(
                                ui,
                                "bold",
                                "加粗",
                                bold_on,
                                true,
                                if all_sel { "全部节点加粗" } else { "加粗选中节点" },
                                &theme,
                            );
                            if r.clicked() {
                                if all_sel {
                                    style.bold = !style.bold;
                                    style.clear_node_bold();
                                } else {
                                    style.set_node_bold(bold_idx, !bold_on);
                                }
                            }
                            // 对齐只作用于节点里的文字，不改变导图方向或节点布局。
                            let hover = format!("当前：{}，点击切换", style.align.label());
                            let r = mind_tool_toggle(
                                ui,
                                "align",
                                "对齐",
                                style.align != MindTextAlign::Left,
                                true,
                                &hover,
                                &theme,
                            );
                            if r.clicked() {
                                style.align = match style.align {
                                    MindTextAlign::Left => MindTextAlign::Center,
                                    MindTextAlign::Center => MindTextAlign::Right,
                                    MindTextAlign::Right => MindTextAlign::Left,
                                };
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "summary",
                                "摘要",
                                "给选中主题添加一个摘要气泡",
                            );
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Summary);
                                // 已有摘要时预填原文，没有就默认「概要」。
                                prompt_text = style
                                    .summary_of(self.mindmap_selected_index())
                                    .unwrap_or("概要")
                                    .to_string();
                            }
                            let idx = self.mindmap_selected_index();
                            let hover = if style.has_frame(idx) {
                                "当前：已加外框，点击取消"
                            } else {
                                "给选中主题添加虚线外框"
                            };
                            let r = super::paint::toolbar_box(ui, "frame", "外框", hover);
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Frame);
                            }
                            let hover = if style.annotation_of(idx).is_some() {
                                "当前：已有标注，点击修改"
                            } else {
                                "给选中主题添加标注气泡"
                            };
                            let r = super::paint::toolbar_box(ui, "annotation", "标注", hover);
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Note);
                                prompt_text = style
                                    .annotation_of(idx)
                                    .unwrap_or("标注")
                                    .to_string();
                            }
                        }
                        1 => {
                            use crate::render::MindDir;
                            let dirs = [MindDir::Right, MindDir::Left, MindDir::Both];
                            // 节点样式：预置主题风格 + 自定义颜色；只作用于画布上选中的节点。
                            let node_idx = self.mindmap_selected_index();
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "fill",
                                "节点样式",
                                "给选中节点选择填充与边框组合",
                            );
                            let recent = &mut self.mindmap_dialog.recent_colors;
                            let hex = &mut self.mindmap_dialog.fill_hex;
                            let more = &mut self.mindmap_dialog.picker_more;
                            let ty = &mut self.mindmap_dialog.picker_type;
                            egui::Popup::menu(&r).show(|ui| {
                                mind_node_preset_grid(ui, &mut style, node_idx, hex, &theme);
                                ui.separator();
                                ui.menu_button("自定义颜色…", |ui| {
                                    mind_color_picker(
                                        ui,
                                        &mut style,
                                        recent,
                                        hex,
                                        more,
                                        ty,
                                        &theme,
                                    );
                                });
                            });
                            // 配色
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "palette",
                                "配色",
                                &format!("当前：{}", style.theme.label()),
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                if let Some(kind) =
                                    mind_palette_grid(ui, style.theme, &theme)
                                {
                                    style.theme = kind;
                                    style.apply_theme_background(kind);
                                    style.clear_positions();
                                    ui.close();
                                }
                            });
                            // 形状
                            let hover = format!("当前：{}", style.shape.label());
                            let r = super::paint::toolbar_dropdown_box(
                                ui, "shape", "形状", &hover,
                            );
                            egui::Popup::menu(&r)
                                .show(|ui| mind_shape_grid(ui, &mut style, &theme));
                            // 画布背景
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "canvas",
                                "画布",
                                "选择画布背景色",
                            );
                            let canvas_recent = &mut self.mindmap_dialog.canvas_recent_colors;
                            let canvas_hex = &mut self.mindmap_dialog.canvas_hex;
                            let canvas_more = &mut self.mindmap_dialog.canvas_picker_more;
                            let mut pick_bg_image = false;
                            egui::Popup::menu(&r).show(|ui| {
                                pick_bg_image = mind_canvas_picker(
                                    ui,
                                    &mut style,
                                    canvas_recent,
                                    canvas_hex,
                                    canvas_more,
                                    &theme,
                                );
                            });
                            if pick_bg_image
                                && let Some(path) = rfd::FileDialog::new()
                                    .set_title("选择画布背景图片")
                                    .add_filter("图片", &["png", "jpg", "jpeg", "gif", "webp"])
                                    .pick_file()
                            {
                                style.bg_image = Some(path.to_string_lossy().to_string());
                            }
                            // 主题间距
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "spacing",
                                "主题间距",
                                "调整分支主题与子主题的水平 / 垂直间距",
                            );
                            let branch_vertical = &mut self.mindmap_dialog.gap_branch_vertical;
                            let child_vertical = &mut self.mindmap_dialog.gap_child_vertical;
                            egui::Popup::menu(&r).show(|ui| {
                                mind_spacing_menu(
                                    ui,
                                    &mut style,
                                    branch_vertical,
                                    child_vertical,
                                    &theme,
                                );
                            });
                            // 主题宽度
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "topic_width",
                                "主题宽度",
                                "统一设置主题节点的固定宽度",
                            );
                            egui::Popup::menu(&r)
                                .show(|ui| mind_topic_width_menu(ui, &mut style, &theme));
                            // 连线方向
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "connector",
                                "连线方向",
                                &format!("当前：{}", style.dir.label()),
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                for dir in dirs {
                                    if ui
                                        .selectable_value(&mut style.dir, dir, dir.label())
                                        .clicked()
                                    {
                                        style.clear_positions();
                                        ui.close();
                                    }
                                }
                            });
                            // 连线类型
                            let connector_icon = match style.connector {
                                MindConnector::Curve => "connector_curve",
                                MindConnector::RoundElbow => "connector_round_elbow",
                                MindConnector::SharpElbow => "connector_sharp_elbow",
                                MindConnector::RoundBranch => "connector_round_branch",
                                MindConnector::CurveBranch => "connector_curve_branch",
                                MindConnector::LineBranch => "connector_line_branch",
                            };
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                connector_icon,
                                "连线类型",
                                &format!("当前：{}", style.connector.label()),
                            );
                            egui::Popup::menu(&r)
                                .show(|ui| mind_connector_grid(ui, &mut style, &theme));
                            // 连线颜色
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "line_color",
                                "连线颜色",
                                "选择连线颜色",
                            );
                            let line_recent = &mut self.mindmap_dialog.line_recent_colors;
                            let line_hex = &mut self.mindmap_dialog.line_hex;
                            let line_more = &mut self.mindmap_dialog.line_picker_more;
                            egui::Popup::menu(&r).show(|ui| {
                                mind_style_color_picker(
                                    ui,
                                    "markd_mind_line_color_system",
                                    &mut style.line,
                                    line_recent,
                                    line_hex,
                                    line_more,
                                    &theme,
                                );
                            });
                            // 边框宽度
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "border",
                                "边框宽度",
                                &format!("当前：{:.1}px", style.border_width),
                            );
                            egui::Popup::menu(&r)
                                .show(|ui| mind_border_width_menu(ui, &mut style, &theme));
                            // 边框颜色
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "border_color",
                                "边框颜色",
                                "选择边框颜色",
                            );
                            let border_recent = &mut self.mindmap_dialog.border_recent_colors;
                            let border_hex = &mut self.mindmap_dialog.border_hex;
                            let border_more = &mut self.mindmap_dialog.border_picker_more;
                            egui::Popup::menu(&r).show(|ui| {
                                mind_style_color_picker(
                                    ui,
                                    "markd_mind_border_color_system",
                                    &mut style.border,
                                    border_recent,
                                    border_hex,
                                    border_more,
                                    &theme,
                                );
                            });
                            // 边框类型
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "border_type",
                                "边框类型",
                                &format!("当前：{}", style.border_style.label()),
                            );
                            egui::Popup::menu(&r)
                                .show(|ui| mind_border_type_menu(ui, &mut style, &theme));
                            // 清除样式
                            let r = super::paint::toolbar_box(
                                ui,
                                "trash",
                                "清除样式",
                                "恢复默认布局、配色与文字样式",
                            );
                            if r.clicked() {
                                style = crate::render::default_mindmap_style();
                            }
                        }
                        2 => {
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "topic",
                                "主题",
                                "新增子主题 / 同级主题 / 父主题",
                            );
                            let selected = self.mindmap_dialog.selected_line.unwrap_or(0);
                            egui::Popup::menu(&r).show(|ui| {
                                ui.set_min_width(160.0);
                                let mut picked = false;
                                if ui.button("＋  子主题").clicked() {
                                    op = Some("child");
                                    picked = true;
                                }
                                let can_sibling = selected != 0;
                                if ui
                                    .add_enabled(can_sibling, egui::Button::new("↔  同级主题"))
                                    .on_disabled_hover_text("中心主题没有同级主题")
                                    .clicked()
                                {
                                    op = Some("sibling");
                                    picked = true;
                                }
                                if ui
                                    .add_enabled(can_sibling, egui::Button::new("↕  父主题"))
                                    .on_disabled_hover_text("中心主题不能再加父主题")
                                    .clicked()
                                {
                                    op = Some("parent");
                                    picked = true;
                                }
                                if picked {
                                    ui.close();
                                }
                            });
                            const ICONS: [(&str, &str); 9] = [
                                ("无", ""),
                                ("📌 标记", "📌"),
                                ("✅ 完成", "✅"),
                                ("⚠️ 注意", "⚠️"),
                                ("💡 想法", "💡"),
                                ("🚀 目标", "🚀"),
                                ("❤️ 重点", "❤️"),
                                ("⭐ 收藏", "⭐"),
                                ("🖼 图片", "🖼"),
                            ];
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "important",
                                "图标",
                                "给选中节点加一个标记",
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                for (label, icon) in ICONS {
                                    if ui.selectable_label(false, label).clicked() {
                                        icon_pick = Some(icon.to_string());
                                        ui.close();
                                    }
                                }
                            });
                            let r = mind_tool_toggle(
                                ui,
                                "border",
                                "外框",
                                style.border.is_some(),
                                true,
                                "显示 / 隐藏所有节点外框",
                                &theme,
                            );
                            if r.clicked() {
                                style.border = if style.border.is_some() {
                                    None
                                } else {
                                    Some(theme.border)
                                };
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "annotation",
                                "标注",
                                "给选中主题添加标注气泡",
                            );
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Note);
                                prompt_text = style
                                    .annotation_of(self.mindmap_selected_index())
                                    .unwrap_or("标注")
                                    .to_string();
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "tag",
                                "标签",
                                "给选中节点打标签，可打多个",
                            );
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Tags);
                                prompt_text = style
                                    .tags_of(self.mindmap_selected_index())
                                    .join(",");
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "link",
                                "超链接",
                                "给选中节点插入一个链接子节点",
                            );
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Link);
                                prompt_text.clear();
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "relation",
                                "关联",
                                "把选中节点与另一个节点连成虚线关联",
                            );
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Relation);
                                prompt_text.clear();
                                relation_target = None;
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "watermark",
                                "水印",
                                "设置画布水印文字，留空清除",
                            );
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Watermark);
                                prompt_text = style.watermark.clone();
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "summary",
                                "摘要",
                                "给选中主题添加一个摘要气泡",
                            );
                            if r.clicked() {
                                prompt = Some(super::MindPrompt::Summary);
                                prompt_text = style
                                    .summary_of(self.mindmap_selected_index())
                                    .unwrap_or("概要")
                                    .to_string();
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "image",
                                "图片",
                                "插入图片节点：本地转 SVG 或上传到图床",
                            );
                            if r.clicked() {
                                self.mindmap_dialog.image_menu_open = true;
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "ai",
                                "AI 伴写",
                                "离线补全三个通用子主题",
                            );
                            if r.clicked() {
                                ai_expand = true;
                            }
                        }
                        _ => {
                            let r = super::paint::toolbar_box(
                                ui,
                                "diagram",
                                "导出图片",
                                "导出为 PNG / JPG / SVG，可自定义样式",
                            );
                            if r.clicked() {
                                export_open = true;
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "pdf",
                                "导出 PDF",
                                "先写入文档，再导出整篇 PDF",
                            );
                            if r.clicked() {
                                export_pdf = true;
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "list",
                                "大纲",
                                "导出为缩进文本大纲",
                            );
                            if r.clicked() {
                                export_kind = Some(MindExportKind::Outline);
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "table",
                                "Excel",
                                "导出为 Excel 可直接打开的表格",
                            );
                            if r.clicked() {
                                export_kind = Some(MindExportKind::Excel);
                            }
                            let r = super::paint::toolbar_box(
                                ui,
                                "mindmap",
                                "FreeMind",
                                "导出为 FreeMind (.mm) 思维导图文件",
                            );
                            if r.clicked() {
                                export_kind = Some(MindExportKind::FreeMind);
                            }
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "code",
                                "Markdown",
                                "导出为 Markdown：标准节点 / 含扩展信息",
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                ui.set_min_width(168.0);
                                if ui.button("标准节点").clicked() {
                                    export_kind = Some(MindExportKind::MarkdownStandard);
                                    ui.close();
                                }
                                if ui.button("含扩展信息").clicked() {
                                    export_kind = Some(MindExportKind::MarkdownExtended);
                                    ui.close();
                                }
                            });
                            let r = super::paint::toolbar_box(
                                ui,
                                "html",
                                "OPML",
                                "导出为 OPML 2.0 大纲文件",
                            );
                            if r.clicked() {
                                export_kind = Some(MindExportKind::Opml);
                            }
                            let r = super::paint::toolbar_dropdown_box(
                                ui,
                                "file",
                                "本地文件",
                                "当前画布 (*.pos) / 全部画布 (*.posm)",
                            );
                            egui::Popup::menu(&r).show(|ui| {
                                ui.set_min_width(188.0);
                                if ui.button("当前画布 (*.pos)").clicked() {
                                    export_kind = Some(MindExportKind::Pos);
                                    ui.close();
                                }
                                if ui.button("全部画布 (*.posm)").clicked() {
                                    export_kind = Some(MindExportKind::Posm);
                                    ui.close();
                                }
                            });
                            let r = super::paint::toolbar_box(
                                ui,
                                "pandoc",
                                "PPT大纲文件",
                                "导出为可导入 PPT 的缩进大纲",
                            );
                            if r.clicked() {
                                export_kind = Some(MindExportKind::PptOutline);
                            }
                        }
                                }
                            });
                        });
                    if find_open {
                        // 查找 / 替换做成独立浮窗，不再挤在功能区里撑高弹窗。
                        let mut close = false;
                        let mut open = find_open;
                        egui::Window::new("查找 / 替换")
                            .id(egui::Id::NULL.with("markd_mindmap_find"))
                            .open(&mut open)
                            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 90.0))
                            .collapsible(false)
                            .resizable(false)
                            .fade_in(false)
                            .show(ctx, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label("查找");
                                    let resp = ui.add(
                                        egui::TextEdit::singleline(&mut find)
                                            .desired_width(190.0)
                                            .hint_text("要查找的文字"),
                                    );
                                    if !find_was_open {
                                        resp.request_focus();
                                    }
                                    if resp.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                    {
                                        op = Some("find_next");
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label("替换");
                                    let resp = ui.add(
                                        egui::TextEdit::singleline(&mut replace)
                                            .desired_width(190.0)
                                            .hint_text("替换为"),
                                    );
                                    if resp.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                    {
                                        op = Some("replace_one");
                                    }
                                });
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    if ui.button("下一个").clicked() {
                                        op = Some("find_next");
                                    }
                                    if ui.button("替换").clicked() {
                                        op = Some("replace_one");
                                    }
                                    if ui.button("全部替换").clicked() {
                                        op = Some("replace_all");
                                    }
                                    if ui.button("关闭").clicked() {
                                        close = true;
                                    }
                                });
                                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                    close = true;
                                }
                            });
                        if !open || close {
                            find_open = false;
                        }
                    }
                    if let Some(kind) = prompt {
                        match kind {
                            super::MindPrompt::Note
                            | super::MindPrompt::Summary
                            | super::MindPrompt::Frame
                            | super::MindPrompt::Watermark => {
                                // 摘要 / 标注 / 外框 / 水印都走确认浮窗，避免在功能区里直接改内容。
                                let frame_on = kind == super::MindPrompt::Frame
                                    && style.has_frame(self.mindmap_selected_index());
                                let title = match kind {
                                    super::MindPrompt::Note => "添加标注",
                                    super::MindPrompt::Summary => "添加摘要",
                                    super::MindPrompt::Watermark => "插入水印",
                                    _ if frame_on => "移除外框",
                                    _ => "添加外框",
                                };
                                let mut close = false;
                                egui::Window::new(title)
                                    .id(egui::Id::NULL.with("markd_mindmap_prompt"))
                                    .collapsible(false)
                                    .resizable(false)
                                    .fade_in(false)
                                    .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 120.0))
                                    .show(ctx, |ui| {
                                        if kind == super::MindPrompt::Frame {
                                            ui.label(if frame_on {
                                                "移除选中主题的虚线外框？"
                                            } else {
                                                "给选中主题添加虚线外框？"
                                            });
                                        } else {
                                            let resp = ui.add(
                                                egui::TextEdit::singleline(&mut prompt_text)
                                                    .desired_width(280.0)
                                                    .hint_text(match kind {
                                                        super::MindPrompt::Summary => {
                                                            "摘要文字（留空删除）"
                                                        }
                                                        super::MindPrompt::Watermark => {
                                                            "水印文字（留空清除）"
                                                        }
                                                        _ => "标注文字（留空删除）",
                                                    }),
                                            );
                                            if prompt_was.is_none() {
                                                resp.request_focus();
                                            }
                                            if resp.lost_focus()
                                                && ui.input(|i| {
                                                    i.key_pressed(egui::Key::Enter)
                                                })
                                            {
                                                close = true;
                                                op = Some(match kind {
                                                    super::MindPrompt::Summary => "summary",
                                                    super::MindPrompt::Watermark => {
                                                        "watermark"
                                                    }
                                                    _ => "note",
                                                });
                                            }
                                        }
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            if ui.button("确定").clicked() {
                                                close = true;
                                                op = Some(match kind {
                                                    super::MindPrompt::Note => "note",
                                                    super::MindPrompt::Summary => "summary",
                                                    super::MindPrompt::Watermark => {
                                                        "watermark"
                                                    }
                                                    _ => "frame",
                                                });
                                            }
                                            if ui.button("取消").clicked() {
                                                close = true;
                                            }
                                        });
                                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                            close = true;
                                        }
                                    });
                                if close {
                                    prompt = None;
                                }
                            }
                            super::MindPrompt::Relation => {
                                // 关联：先选目标节点，再可选填一段说明。
                                let nodes =
                                    crate::render::parse_mindmap(&self.mindmap_dialog.text);
                                let from = self.mindmap_selected_index();
                                let from_label = nodes
                                    .get(from)
                                    .map(|n| n.label.clone())
                                    .unwrap_or_else(|| "当前主题".to_string());
                                let candidates: Vec<usize> =
                                    (0..nodes.len()).filter(|&i| i != from).collect();
                                // 目标失效（结构变化后越界）时回到第一个候选。
                                if relation_target
                                    .map(|to| to == from || to >= nodes.len())
                                    .unwrap_or(true)
                                {
                                    relation_target = candidates.first().copied();
                                }
                                let existing = relation_target
                                    .and_then(|to| style.relation_between(from, to))
                                    .map(|r| r.label.clone());
                                let mut close = false;
                                egui::Window::new("关联节点")
                                    .id(egui::Id::NULL.with("markd_mindmap_relation"))
                                    .collapsible(false)
                                    .resizable(false)
                                    .fade_in(false)
                                    .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 120.0))
                                    .show(ctx, |ui| {
                                        ui.label(format!("从「{from_label}」关联到："));
                                        egui::ComboBox::from_id_salt(
                                            "markd_mind_relation_target",
                                        )
                                        .width(260.0)
                                        .selected_text(
                                            relation_target
                                                .and_then(|i| nodes.get(i))
                                                .map(|n| n.label.clone())
                                                .unwrap_or_else(|| "选择目标节点".to_string()),
                                        )
                                        .show_ui(ui, |ui| {
                                            for &i in &candidates {
                                                let indent = "    ".repeat(nodes[i].depth.min(6));
                                                if ui
                                                    .selectable_value(
                                                        &mut relation_target,
                                                        Some(i),
                                                        format!("{indent}{}", nodes[i].label),
                                                    )
                                                    .clicked()
                                                {
                                                    ui.close();
                                                }
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("说明");
                                            ui.add(
                                                egui::TextEdit::singleline(&mut prompt_text)
                                                    .desired_width(190.0)
                                                    .hint_text("可选，显示在关联线上"),
                                            );
                                        });
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            if ui
                                                .add_enabled(
                                                    relation_target.is_some(),
                                                    egui::Button::new("确定"),
                                                )
                                                .clicked()
                                            {
                                                if let Some(to) = relation_target {
                                                    style.set_relation(
                                                        from,
                                                        to,
                                                        &prompt_text,
                                                    );
                                                }
                                                close = true;
                                            }
                                            if existing.is_some()
                                                && ui.button("移除关联").clicked()
                                            {
                                                if let Some(to) = relation_target {
                                                    style.remove_relation(from, to);
                                                }
                                                close = true;
                                            }
                                            if ui.button("取消").clicked() {
                                                close = true;
                                            }
                                        });
                                        if ui.input(|i| {
                                            i.key_pressed(egui::Key::Escape)
                                        }) {
                                            close = true;
                                        }
                                    });
                                if close {
                                    prompt = None;
                                    relation_target = None;
                                }
                            }
                            super::MindPrompt::Tags => {
                                // 标签浮窗：标题 + 自动排序开关 + 输入区 + 已有标签 chips。
                                let target = self.mindmap_selected_index();
                                let mut close = false;
                                let mut commit = false;
                                let mut cancel = false;
                                egui::Window::new("标签")
                                    .id(egui::Id::NULL.with("markd_mindmap_tags"))
                                    .collapsible(false)
                                    .resizable(false)
                                    .fade_in(false)
                                    .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 120.0))
                                    .show(ctx, |ui| {
                                        ui.set_min_width(250.0);
                                        ui.horizontal(|ui| {
                                            ui.label(egui::RichText::new("标签").strong());
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label("自动排序");
                                                    if ui
                                                        .toggle_value(
                                                            &mut style.auto_sort_tags,
                                                            "",
                                                        )
                                                        .clicked()
                                                    {
                                                        style.resort_tags();
                                                        // 同步输入框里的顺序。
                                                        prompt_text =
                                                            style.tags_of(target).join(",");
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(3.0);
                                        let resp = ui.add(
                                            egui::TextEdit::singleline(&mut prompt_text)
                                                .desired_width(240.0)
                                                .hint_text("输入标签，多个用逗号分隔"),
                                        );
                                        if prompt_was.is_none() {
                                            resp.request_focus();
                                        }
                                        ui.add_space(6.0);
                                        // 已有标签：点击 chip 从输入区移除。
                                        let current: Vec<String> = prompt_text
                                            .split(',')
                                            .map(|t| t.trim().to_string())
                                            .filter(|t| !t.is_empty())
                                            .collect();
                                        if !current.is_empty() {
                                            ui.horizontal_wrapped(|ui| {
                                                for t in &current {
                                                    if ui.button(t).clicked() {
                                                        let remain: Vec<String> = current
                                                            .iter()
                                                            .filter(|x| *x != t)
                                                            .cloned()
                                                            .collect();
                                                        prompt_text = remain.join(",");
                                                    }
                                                }
                                            });
                                        }
                                        ui.add_space(8.0);
                                        ui.separator();
                                        ui.horizontal(|ui| {
                                            if ui.button("确定").clicked()
                                                || (resp.lost_focus()
                                                    && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                            {
                                                commit = true;
                                                close = true;
                                            }
                                            if ui.button("取消").clicked() {
                                                cancel = true;
                                                close = true;
                                            }
                                        });
                                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                            cancel = true;
                                            close = true;
                                        }
                                    });
                                if commit {
                                    let tags: Vec<String> = prompt_text
                                        .split(',')
                                        .map(|t| t.trim().to_string())
                                        .filter(|t| !t.is_empty())
                                        .collect();
                                    style.set_tags(target, tags);
                                }
                                let _ = cancel;
                                if close {
                                    prompt = None;
                                }
                            }
                            super::MindPrompt::Link => {
                                // 超链接单独弹窗：输入地址后确认，回车即插入。
                                let mut close = false;
                                let mut insert = false;
                                egui::Window::new("插入超链接")
                                    .id(egui::Id::NULL.with("markd_mindmap_link"))
                                    .collapsible(false)
                                    .resizable(false)
                                    .fade_in(false)
                                    .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 120.0))
                                    .show(ctx, |ui| {
                                        ui.label("链接地址");
                                        let resp = ui.add(
                                            egui::TextEdit::singleline(&mut prompt_text)
                                                .desired_width(320.0)
                                                .hint_text("https://example.com"),
                                        );
                                        resp.request_focus();
                                        ui.add_space(2.0);
                                        ui.label(
                                            egui::RichText::new(
                                                "将在选中主题下插入一个链接节点，按住 ⌘ / Ctrl 点击可打开",
                                            )
                                            .small()
                                            .color(theme.dim),
                                        );
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            let can_insert =
                                                !prompt_text.trim().is_empty();
                                            if ui
                                                .add_enabled(
                                                    can_insert,
                                                    egui::Button::new("插入链接"),
                                                )
                                                .clicked()
                                            {
                                                insert = true;
                                            }
                                            if ui.button("取消").clicked() {
                                                close = true;
                                            }
                                        });
                                        let enter = ui.input(|i| {
                                            i.key_pressed(egui::Key::Enter)
                                        });
                                        if enter && !prompt_text.trim().is_empty() {
                                            insert = true;
                                        }
                                        if ui.input(|i| {
                                            i.key_pressed(egui::Key::Escape)
                                        }) {
                                            close = true;
                                        }
                                    });
                                if insert {
                                    op = Some("link");
                                } else if close {
                                    prompt = None;
                                }
                            }
                        }
                    }
                    ui.separator();
                    // 画布/大纲跟着窗口高度走：窗口拉高就一起变高，拉矮则保留 180 的下限。
                    // 之前这里把高度钳在 330，拖窗口时内容不再增长，窗口会被自动缩回去。
                    // 统计和视图工具都浮在画布上，不再占底部整行，画布铺满剩余高度。
                    let panel_h = ui.available_height().max(180.0);
                    let canvas_h = panel_h.max(120.0);
                    // 横向排布里的 ui.separator() 会伸展到整个可用高度，
                    // 在自动定尺寸的窗口里会把画布行撑到屏幕底部；改用定高竖线。
                    ui.horizontal_top(|ui| {
                        if !collapsed {
                            ui.allocate_ui_with_layout(
                                egui::vec2(280.0, panel_h),
                                egui::Layout::top_down(egui::Align::LEFT),
                                |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("大纲（4 空格 = 一级）")
                                                .small()
                                                .color(theme.dim),
                                        )
                                        .on_hover_text(
                                            "双击画布节点可直接改文字；单击选中后可加子节点 / 同级。",
                                        );
                                    });
                                    let resp = ui.add_sized(
                                        [270.0, (panel_h - 42.0).max(100.0)],
                                        egui::TextEdit::multiline(
                                            &mut self.mindmap_dialog.text,
                                        )
                                        .desired_width(270.0)
                                        .hint_text("中心主题\n    子节点"),
                                    );
                                    if self.mindmap_dialog.focus_text {
                                        resp.request_focus();
                                        self.mindmap_dialog.focus_text = false;
                                    }
                                },
                            );
                        }
                        // 竖线固定为内容区高度，避免把整行撑高；大纲收起时整条画布不再留分隔线。
                        if !collapsed {
                            let (sep, _) = ui
                                .allocate_exact_size(egui::vec2(7.0, panel_h), egui::Sense::hover());
                            ui.painter().vline(
                                sep.center().x,
                                sep.y_range(),
                                egui::Stroke::new(1.0, theme.border),
                            );
                        }
                        let settings_anim = ui.ctx().animate_bool_with_time(
                            egui::Id::unique(("markd_mindmap_settings", seq)),
                            settings_open,
                            0.18,
                        );
                        const PANEL_W: f32 = 300.0;
                        let visible_w = PANEL_W * settings_anim;
                        let gap = ui.spacing().item_spacing.x;
                        let canvas_w = (ui.available_width()
                            - visible_w
                            - if visible_w > 0.0 { gap } else { 0.0 })
                            .max(140.0);
                        // 画布与样式面板各占一列：面板打开时画布真正变窄，
                        // 画布的滚动条自然停在面板左侧，节点不会被面板挡住。
                        ui.allocate_ui_with_layout(
                            egui::vec2(canvas_w, panel_h),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                            let zoom_mod = ctx.input(|i| i.modifiers.command || i.modifiers.ctrl);
                            // 画布滚动条跟随主题配色，别再用默认的近黑色滑杆。
                            let old_visuals = ui.style().visuals.clone();
                            {
                                let visuals = &mut ui.style_mut().visuals;
                                visuals.extreme_bg_color = theme.panel;
                                visuals.widgets.inactive.bg_fill =
                                    theme.dim.gamma_multiply(0.55);
                                visuals.widgets.hovered.bg_fill = theme.dim;
                                visuals.widgets.active.bg_fill = theme.accent;
                            }
                            let scroll_out = egui::ScrollArea::both()
                                .auto_shrink([false, false])
                                // 拖动交给画布里的节点 / 空白平移逻辑；Ctrl/⌘+滚轮留给缩放。
                                .scroll_source(egui::scroll_area::ScrollSource {
                                    drag: egui::scroll_area::DragScroll::Never,
                                    // 样式面板展开时滚轮归面板，画布不再滚动 / 缩放。
                                    mouse_wheel: !zoom_mod,
                                    ..Default::default()
                                })
                                .max_height(canvas_h)
                                .scroll_offset(scroll)
                                .show(ui, |ui| {
                                    if zoom_mod {
                                        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
                                        if wheel != 0.0 && ui.rect_contains_pointer(ui.clip_rect()) {
                                            zoom = (zoom * (1.0 + wheel * 0.0012)).clamp(0.4, 2.5);
                                        }
                                    }
                                    let out = crate::render::mindmap_canvas(
                                        ui,
                                        &self.mindmap_dialog.text,
                                        &theme,
                                        &style,
                                        self.mindmap_dialog.selected_line,
                                        self.mindmap_dialog.select_all,
                                        zoom,
                                        Some(canvas_h),
                                        self.mindmap_dialog.editing_line,
                                    );
                                    canvas_hovered = out.response.hovered();
                                    if let Some(line) = out.collapse_clicked {
                                        // 点「+」徽标展开：从收起列表里移除该行。
                                        style.collapsed.retain(|&l| l != line);
                                    }
                                    if let Some(hit) = out.secondary_clicked {
                                        self.mindmap_dialog.selected_line = Some(hit.line);
                                    }
                                    let menu_on_root =
                                        self.mindmap_dialog.selected_line == Some(0);
                                    if out.secondary_clicked.is_some()
                                        || out.response.context_menu_opened()
                                    {
                                        out.response.context_menu(|ui| {
                                            if ui.button("✎ 编辑主题").clicked() {
                                                context_edit = true;
                                                ui.close();
                                            }
                                            if ui.button("＋ 新增子主题").clicked() {
                                                op = Some("child");
                                                ui.close();
                                            }
                                            if !menu_on_root
                                                && ui.button("↔ 新增同级主题").clicked()
                                            {
                                                op = Some("sibling");
                                                ui.close();
                                            }
                                            if !menu_on_root
                                                && ui.button("🗑 删除主题").clicked()
                                            {
                                                op = Some("remove");
                                                ui.close();
                                            }
                                        });
                                    }
                                    clicked = out.clicked.map(|h| (h.line, h.rect));
                                    double_clicked =
                                        out.double_clicked.map(|h| (h.line, h.rect));
                                    nodes = out.nodes.iter().map(|h| (h.line, h.rect)).collect();
                                    content_size = out.content_size;
                                    canvas_origin = out.rect.min.to_vec2();
                                    if pan_mode {
                                        ui.ctx().set_cursor_icon(if out.response.dragged() {
                                            egui::CursorIcon::Grabbing
                                        } else {
                                            egui::CursorIcon::Grab
                                        });
                                    } else if out.hovered.is_some() {
                                        // 关闭自由布局后普通分支不能再拖，光标也不应提示可抓取；
                                        // 中心主题仍可拖动来平移整张画布。
                                        let draggable = style.free_layout
                                            || out.hovered.is_some_and(|h| h.line == 0);
                                        ui.ctx().set_cursor_icon(if !draggable {
                                            egui::CursorIcon::Default
                                        } else if out.response.dragged() {
                                            egui::CursorIcon::Grabbing
                                        } else {
                                            egui::CursorIcon::Grab
                                        });
                                    }
                                    if !pan_mode {
                                        if let Some(hit) = out.drag_started {
                                            // 自由布局关闭时普通节点不进入拖动；中心主题例外，
                                            // 它承担画布平移，不受这个开关影响。
                                            if hit.line == 0 || style.free_layout {
                                                let origin = (hit.rect.center()
                                                    - out.rect.min.to_vec2())
                                                .to_vec2();
                                                let pointer = ui
                                                    .input(|i| i.pointer.press_origin())
                                                    .unwrap_or_default();
                                                if hit.line == 0 {
                                                    self.mindmap_dialog.drag_scroll0 = scroll;
                                                }
                                                drag_start = Some((
                                                    hit.line,
                                                    origin,
                                                    pointer,
                                                    hit.rect.size() / 2.0,
                                                ));
                                            }
                                        } else {
                                            // 空白画布：drag_started 只在按下那帧上报，
                                            // 之后靠跨帧保存的起点延续，直到松开。
                                            let pointer_down = ui.input(|i| {
                                                i.pointer.button_down(egui::PointerButton::Primary)
                                            });
                                            let begun = out.response.drag_started()
                                                || ((box_start.is_some()
                                                    || pan_start.is_some())
                                                    && pointer_down);
                                            if begun {
                                                if pan_mode
                                                    || ui.input(|i| i.modifiers.shift)
                                                {
                                                    if pan_start.is_none() {
                                                        pan_start =
                                                            ui.input(|i| i.pointer.press_origin());
                                                        pan_origin = scroll;
                                                    }
                                                } else if box_start.is_none() {
                                                    box_start =
                                                        ui.input(|i| i.pointer.press_origin());
                                                }
                                            }
                                        }
                                    }
                                });
                            // 画布画完恢复原样式，避免影响后面的设置面板控件。
                            ui.style_mut().visuals = old_visuals;
                            // 已框选的节点描边高亮。
                            for &(line, r) in &nodes {
                                if self.mindmap_dialog.selected_lines.contains(&line) {
                                    ui.painter().rect_stroke(
                                        r.expand(3.0),
                                        6.0,
                                        egui::Stroke::new(2.5, egui::Color32::from_rgb(0x00, 0x6A, 0xB1)),
                                        egui::StrokeKind::Outside,
                                    );
                                }
                            }
                            // 框选矩形：松开鼠标时把相交的节点全部记入多选。
                            if let Some(start) = box_start
                                && let Some(cur) = ctx.pointer_latest_pos()
                            {
                                let rect = egui::Rect::from_two_pos(start, cur);
                                let box_color = egui::Color32::from_rgb(0x00, 0x6A, 0xB1);
                                ui.painter().rect_stroke(
                                    rect,
                                    3.0,
                                    egui::Stroke::new(1.5, box_color),
                                    egui::StrokeKind::Outside,
                                );
                                ui.painter().rect_filled(
                                    rect,
                                    3.0,
                                    box_color.gamma_multiply(0.12),
                                );
                                if ctx.input(|i| i.pointer.primary_released()) {
                                    let mut picked: Vec<usize> = nodes
                                        .iter()
                                        .filter(|(_, r)| r.intersects(rect))
                                        .map(|(l, _)| *l)
                                        .filter(|&l| l != 0)
                                        .collect();
                                    picked.sort_unstable();
                                    picked.dedup();
                                    self.mindmap_dialog.selected_line = picked.first().copied();
                                    self.mindmap_dialog.selected_lines = picked;
                                    self.mindmap_dialog.select_all = false;
                                    box_start = None;
                                }
                            }
                            scroll = scroll_out.state.clamped_offset();
                            viewport_size = scroll_out.inner_rect.size();
                            canvas_rect = scroll_out.inner_rect;
                            // 打开后的第一帧按真实内容尺寸居中，之后把滚动权完全交给用户。
                            if !self.mindmap_dialog.canvas_centered && content_size.x > 0.0 {
                                let view = viewport_size;
                                scroll =
                                    (content_size - view).max(egui::Vec2::ZERO) * 0.5;
                                self.mindmap_dialog.canvas_scroll = scroll;
                                self.mindmap_dialog.canvas_centered = true;
                            }
                        });
                        if settings_anim > 0.001 && canvas_rect.width() > 80.0 {
                            // 右侧样式面板真正占位：先分出一列，再在列内绘制面板。
                            let (col, _) = ui.allocate_exact_size(
                                egui::vec2(visible_w, panel_h),
                                egui::Sense::hover(),
                            );
                            let top = col.top() + 2.0;
                            let height = (col.height() - 10.0).max(140.0);
                            let slot = egui::Rect::from_min_max(
                                egui::pos2(col.left(), top),
                                egui::pos2(col.right(), top + height),
                            );
                            let content_rect = egui::Rect::from_min_size(
                                egui::pos2(col.right() - PANEL_W, slot.top()),
                                egui::vec2(PANEL_W, height),
                            )
                            // 参考图里的观感：四周留白更宽，别贴边。
                            .shrink2(egui::vec2(16.0, 14.0));
                            let mut panel = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(content_rect)
                                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
                            );
                            let ui = &mut panel;
                            ui.set_clip_rect(slot.intersect(ui.clip_rect()));
                            ui.set_opacity(settings_anim);
                            // 统一把行距、按钮内边距放大，避免之前那种挤在一起的观感。
                            ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
                            ui.spacing_mut().button_padding = egui::vec2(12.0, 6.0);
                            ui.spacing_mut().interact_size.y = 30.0;
                            ui.painter().rect_filled(
                                slot,
                                egui::CornerRadius::same(6),
                                theme.panel,
                            );
                            ui.painter().rect_stroke(
                                slot,
                                egui::CornerRadius::same(6),
                                egui::Stroke::new(1.0, theme.border),
                                egui::StrokeKind::Inside,
                            );
                                    ui.horizontal(|ui| {
                                        for (i, label) in
                                            ["画布样式", "主题样式", "标记"].into_iter().enumerate()
                                        {
                                            let active = settings_tab as usize == i;
                                            let resp = ui.add(
                                                egui::Button::new(
                                                    egui::RichText::new(label)
                                                        .size(15.0)
                                                        .color(if active {
                                                            theme.accent
                                                        } else {
                                                            theme.text
                                                        })
                                                        .strong(),
                                                )
                                                .frame(false),
                                            );
                                            if active {
                                                ui.painter().line_segment(
                                                    [
                                                        egui::pos2(
                                                            resp.rect.left(),
                                                            resp.rect.bottom() + 4.0,
                                                        ),
                                                        egui::pos2(
                                                            resp.rect.right(),
                                                            resp.rect.bottom() + 4.0,
                                                        ),
                                                    ],
                                                    egui::Stroke::new(2.0, theme.accent),
                                                );
                                            }
                                            if resp.clicked() {
                                                settings_tab = i as u8;
                                            }
                                            ui.add_space(14.0);
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            egui::RichText::new("×").size(18.0),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .clicked()
                                                {
                                                    settings_open = false;
                                                }
                                            },
                                        );
                                    });
                                    ui.separator();
                                    egui::ScrollArea::vertical()
                                        .id_salt(("mindmap_settings_scroll", settings_tab))
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                    if settings_tab == 0 {
                                        ui.add_space(2.0);
                                        // 骨架入口改成一整个盒子：图标 + 「思维导图」+ 箭头，
                                        // 不再有独立的「骨架」折叠标题。
                                        ui.add_space(2.0);
                                        let box_w = ui.available_width();
                                        let (rect, resp) = ui.allocate_exact_size(
                                            egui::vec2(box_w, 66.0),
                                            egui::Sense::click(),
                                        );
                                        for (dy, alpha) in [(1.0, 10), (3.0, 7), (5.0, 4)] {
                                            ui.painter().rect_filled(
                                                rect.translate(egui::vec2(0.0, dy)).expand(0.5),
                                                11.0,
                                                egui::Color32::from_black_alpha(alpha),
                                            );
                                        }
                                        ui.painter().rect_filled(
                                            rect,
                                            11.0,
                                            egui::Color32::WHITE,
                                        );
                                        ui.painter().rect_stroke(
                                            rect,
                                            11.0,
                                            egui::Stroke::new(1.0, theme.border),
                                            egui::StrokeKind::Inside,
                                        );
                                        let icon_rect = egui::Rect::from_min_max(
                                            rect.min + egui::vec2(28.0, 15.0),
                                            rect.min + egui::vec2(80.0, 51.0),
                                        );
                                        paint_mind_skeleton_glyph(
                                            ui.painter(),
                                            icon_rect,
                                            style.skeleton,
                                            style.dir,
                                            &theme,
                                        );
                                        ui.painter().text(
                                            egui::pos2(rect.left() + 94.0, rect.center().y),
                                            egui::Align2::LEFT_CENTER,
                                            "思维导图",
                                            egui::FontId::proportional(14.0),
                                            theme.text,
                                        );
                                        let cx = rect.right() - 20.0;
                                        let cy = rect.center().y;
                                        let stroke = egui::Stroke::new(1.5, theme.dim);
                                        ui.painter().line_segment(
                                            [egui::pos2(cx - 4.0, cy - 2.0), egui::pos2(cx, cy + 2.5)],
                                            stroke,
                                        );
                                        ui.painter().line_segment(
                                            [egui::pos2(cx, cy + 2.5), egui::pos2(cx + 4.0, cy - 2.0)],
                                            stroke,
                                        );
                                        if resp.clicked() {
                                            skeleton_open = !skeleton_open;
                                        }
                                        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                        // 背景颜色：紧跟骨架盒子，点击右侧色块打开完整色板。
                                        ui.add_space(12.0);
                                        ui.separator();
                                        ui.add_space(12.0);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new("背景颜色").size(13.0),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    let current = style
                                                        .bg
                                                        .unwrap_or(egui::Color32::WHITE);
                                                    let (rect, resp) = ui.allocate_exact_size(
                                                        egui::vec2(90.0, 26.0),
                                                        egui::Sense::click(),
                                                    );
                                                    ui.painter().rect_filled(
                                                        rect,
                                                        5.0,
                                                        current,
                                                    );
                                                    ui.painter().rect_stroke(
                                                        rect,
                                                        5.0,
                                                        egui::Stroke::new(1.0, theme.border),
                                                        egui::StrokeKind::Inside,
                                                    );
                                                    let recent = &mut self
                                                        .mindmap_dialog
                                                        .canvas_recent_colors;
                                                    let hex = &mut self.mindmap_dialog.canvas_hex;
                                                    let more =
                                                        &mut self.mindmap_dialog.canvas_picker_more;
                                                    egui::Popup::menu(&resp).show(|ui| {
                                                        mind_background_picker(
                                                            ui, &mut style, recent, hex, more,
                                                            &theme,
                                                        );
                                                    });
                                                    resp.on_hover_cursor(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                },
                                            );
                                        });
                                        ui.add_space(12.0);
                                        ui.separator();
                                        ui.add_space(12.0);
                                        let _ = mind_fold_header(
                                            ui,
                                            &mut self.mindmap_dialog.layout_open,
                                            "布局",
                                        );
                                        if self.mindmap_dialog.layout_open {
                                            ui.add_space(8.0);
                                            let mut layout_changed = false;
                                            layout_changed |= ui
                                                .checkbox(
                                                    &mut style.hide_root,
                                                    "隐藏中心主题",
                                                )
                                                .changed();
                                            layout_changed |= ui
                                                .checkbox(
                                                    &mut style.free_layout,
                                                    "分支自由布局",
                                                )
                                                .changed();
                                            layout_changed |= ui
                                                .checkbox(
                                                    &mut style.auto_balance_layout,
                                                    "自动平衡布局",
                                                )
                                                .changed();
                                            layout_changed |= ui
                                                .checkbox(
                                                    &mut style.compact,
                                                    "紧凑型布局",
                                                )
                                                .changed();
                                            layout_changed |= ui
                                                .checkbox(
                                                    &mut style.align_siblings,
                                                    "同级主题对齐",
                                                )
                                                .changed();
                                            if layout_changed {
                                                // 布局模式变化后旧的手动坐标不再适用。
                                                style.clear_positions();
                                            }
                                        }
                                        ui.add_space(16.0);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new("主题间距")
                                                    .size(15.0)
                                                    .strong(),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(
                                                    egui::Align::Center,
                                                ),
                                                |ui| {
                                                    let preset = spacing_preset_name(&style);
                                                    let resp = ui.add(
                                                        egui::Button::new(format!(
                                                            "{preset} ⌄"
                                                        ))
                                                        .min_size(egui::vec2(112.0, 26.0)),
                                                    );
                                                    // 自定义详情用弹窗悬浮在上方，不再挤占面板高度。
                                                    let _ = egui::Popup::from_toggle_button_response(&resp)
                                                        .align(egui::RectAlign::TOP_START)
                                                        .gap(6.0)
                                                        .width(272.0)
                                                        .show(|ui| {
                                                            ui.horizontal_wrapped(|ui| {
                                                                for (name, gaps) in SPACING_PRESETS {
                                                                    if ui
                                                                        .selectable_label(
                                                                            preset == name,
                                                                            name,
                                                                        )
                                                                        .clicked()
                                                                    {
                                                                        style.branch_gap_h = gaps[0];
                                                                        style.branch_gap_v = gaps[1];
                                                                        style.child_gap_h = gaps[2];
                                                                        style.child_gap_v = gaps[3];
                                                                        style.compact = false;
                                                                        style.clear_positions();
                                                                    }
                                                                }
                                                                let _ = ui.selectable_label(
                                                                    preset == "自定义",
                                                                    "自定义",
                                                                );
                                                            });
                                                            ui.separator();
                                                            ui.add_space(4.0);
                                                            let mut spacing_changed = false;
                                            // 分支主题间距：水平/垂直切换 + 滑块与数值。
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new("分支主题")
                                                        .size(13.0),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.spacing_mut()
                                                            .item_spacing
                                                            .x = 2.0;
                                                        let vertical = self
                                                            .mindmap_dialog
                                                            .spacing_branch_vertical;
                                                        if ui
                                                            .selectable_label(
                                                                vertical, "垂直",
                                                            )
                                                            .clicked()
                                                        {
                                                            self.mindmap_dialog
                                                                .spacing_branch_vertical =
                                                                true;
                                                        }
                                                        if ui
                                                            .selectable_label(
                                                                !vertical, "水平",
                                                            )
                                                            .clicked()
                                                        {
                                                            self.mindmap_dialog
                                                                .spacing_branch_vertical =
                                                                false;
                                                        }
                                                    },
                                                );
                                            });
                                            ui.add_space(4.0);
                                            {
                                                let vertical = self
                                                    .mindmap_dialog
                                                    .spacing_branch_vertical;
                                                let mut value = if vertical {
                                                    style.branch_gap_v
                                                } else {
                                                    style.branch_gap_h
                                                };
                                                ui.horizontal(|ui| {
                                                    let slider_w = (ui
                                                        .available_width()
                                                        - 76.0)
                                                        .max(80.0);
                                                    if ui
                                                        .add_sized(
                                                            egui::vec2(slider_w, 18.0),
                                                            egui::Slider::new(
                                                                &mut value,
                                                                0.0..=160.0,
                                                            )
                                                            .show_value(false),
                                                        )
                                                        .changed()
                                                    {
                                                        spacing_changed = true;
                                                    }
                                                    if ui
                                                        .add(
                                                            egui::DragValue::new(
                                                                &mut value,
                                                            )
                                                            .range(0.0..=160.0)
                                                            .speed(1.0)
                                                            .max_decimals(0)
                                                            .suffix("px"),
                                                        )
                                                        .changed()
                                                    {
                                                        spacing_changed = true;
                                                    }
                                                });
                                                let value = value.max(0.0).round();
                                                if vertical {
                                                    style.branch_gap_v = value;
                                                } else {
                                                    style.branch_gap_h = value;
                                                }
                                            }
                                            ui.add_space(10.0);
                                            // 子主题间距。
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new("子主题")
                                                        .size(13.0),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.spacing_mut()
                                                            .item_spacing
                                                            .x = 2.0;
                                                        let vertical = self
                                                            .mindmap_dialog
                                                            .spacing_child_vertical;
                                                        if ui
                                                            .selectable_label(
                                                                vertical, "垂直",
                                                            )
                                                            .clicked()
                                                        {
                                                            self.mindmap_dialog
                                                                .spacing_child_vertical =
                                                                true;
                                                        }
                                                        if ui
                                                            .selectable_label(
                                                                !vertical, "水平",
                                                            )
                                                            .clicked()
                                                        {
                                                            self.mindmap_dialog
                                                                .spacing_child_vertical =
                                                                false;
                                                        }
                                                    },
                                                );
                                            });
                                            ui.add_space(4.0);
                                            {
                                                let vertical = self
                                                    .mindmap_dialog
                                                    .spacing_child_vertical;
                                                let mut value = if vertical {
                                                    style.child_gap_v
                                                } else {
                                                    style.child_gap_h
                                                };
                                                ui.horizontal(|ui| {
                                                    let slider_w = (ui
                                                        .available_width()
                                                        - 76.0)
                                                        .max(80.0);
                                                    if ui
                                                        .add_sized(
                                                            egui::vec2(slider_w, 18.0),
                                                            egui::Slider::new(
                                                                &mut value,
                                                                0.0..=200.0,
                                                            )
                                                            .show_value(false),
                                                        )
                                                        .changed()
                                                    {
                                                        spacing_changed = true;
                                                    }
                                                    if ui
                                                        .add(
                                                            egui::DragValue::new(
                                                                &mut value,
                                                            )
                                                            .range(0.0..=200.0)
                                                            .speed(1.0)
                                                            .max_decimals(0)
                                                            .suffix("px"),
                                                        )
                                                        .changed()
                                                    {
                                                        spacing_changed = true;
                                                    }
                                                });
                                                let value = value.max(0.0).round();
                                                if vertical {
                                                    style.child_gap_v = value;
                                                } else {
                                                    style.child_gap_h = value;
                                                }
                                            }
                                            ui.add_space(10.0);
                                            if ui
                                                .checkbox(
                                                    &mut style.compact,
                                                    "一键紧凑布局",
                                                )
                                                .changed()
                                            {
                                                spacing_changed = true;
                                            }
                                            ui.add_space(8.0);
                                            if ui
                                                .add_sized(
                                                    egui::vec2(
                                                        ui.available_width(),
                                                        28.0,
                                                    ),
                                                    egui::Button::new("恢复默认 ↺"),
                                                )
                                                .clicked()
                                            {
                                                style.branch_gap_h = 56.0;
                                                style.branch_gap_v = 26.0;
                                                style.child_gap_h = 96.0;
                                                style.child_gap_v = 36.0;
                                                style.compact = false;
                                                style.clear_positions();
                                            }
                                            if spacing_changed {
                                                style.clear_positions();
                                            }
                                                        });
                                                },
                                            );
                                        });
                                        ui.add_space(14.0);
                                        ui.separator();
                                        ui.add_space(14.0);
                                        ui.label(
                                            egui::RichText::new("配色方案").size(15.0).strong(),
                                        );
                                        ui.add_space(8.0);
                                        ui.horizontal(|ui| {
                                            let gap = 8.0;
                                            let plus_w = 40.0;
                                            ui.spacing_mut().item_spacing.x = gap;
                                            let picker_w =
                                                (ui.available_width() - plus_w - gap).max(120.0);
                                            let (picker, picker_resp) =
                                                ui.allocate_exact_size(
                                                    egui::vec2(picker_w, 30.0),
                                                    egui::Sense::click(),
                                                );
                                            let visuals = if picker_resp.hovered() {
                                                ui.visuals().widgets.hovered
                                            } else {
                                                ui.visuals().widgets.inactive
                                            };
                                            ui.painter().rect(
                                                picker,
                                                6.0,
                                                visuals.weak_bg_fill,
                                                visuals.bg_stroke,
                                                egui::StrokeKind::Inside,
                                            );
                                            let strip_w =
                                                (picker_w * 0.42).clamp(72.0, 112.0);
                                            let strip = egui::Rect::from_min_size(
                                                egui::pos2(
                                                    picker.left() + 8.0,
                                                    picker.center().y - 7.0,
                                                ),
                                                egui::vec2(strip_w, 14.0),
                                            );
                                            paint_mind_palette(
                                                ui.painter(),
                                                strip,
                                                style.theme,
                                            );
                                            ui.painter().text(
                                                egui::pos2(
                                                    strip.right() + 10.0,
                                                    picker.center().y,
                                                ),
                                                egui::Align2::LEFT_CENTER,
                                                style.theme.label(),
                                                egui::FontId::proportional(13.0),
                                                ui.visuals().text_color(),
                                            );
                                            ui.painter().text(
                                                egui::pos2(
                                                    picker.right() - 12.0,
                                                    picker.center().y,
                                                ),
                                                egui::Align2::CENTER_CENTER,
                                                "⌄",
                                                egui::FontId::proportional(15.0),
                                                theme.dim,
                                            );
                                            let picker_resp = picker_resp.on_hover_cursor(
                                                egui::CursorIcon::PointingHand,
                                            );
                                            egui::Popup::menu(&picker_resp).show(|ui| {
                                                if let Some(kind) =
                                                    mind_palette_grid(ui, style.theme, &theme)
                                                {
                                                    style.theme = kind;
                                                    style.apply_theme_background(kind);
                                                    style.clear_positions();
                                                    ui.close();
                                                }
                                            });
                                            // 自定义配色：先占位，后续再接入调色面板。
                                            let (plus, plus_resp) =
                                                ui.allocate_exact_size(
                                                    egui::vec2(plus_w, 30.0),
                                                    egui::Sense::click(),
                                                );
                                            let pv = if plus_resp.hovered() {
                                                ui.visuals().widgets.hovered
                                            } else {
                                                ui.visuals().widgets.inactive
                                            };
                                            ui.painter().rect(
                                                plus,
                                                6.0,
                                                pv.weak_bg_fill,
                                                pv.bg_stroke,
                                                egui::StrokeKind::Inside,
                                            );
                                            ui.painter().text(
                                                plus.center(),
                                                egui::Align2::CENTER_CENTER,
                                                "＋",
                                                egui::FontId::proportional(17.0),
                                                ui.visuals().text_color(),
                                            );
                                            plus_resp
                                                .on_hover_text("自定义配色（即将支持）")
                                                .on_hover_cursor(
                                                    egui::CursorIcon::PointingHand,
                                                );
                                        });
                                        ui.add_space(10.0);
                                        if let Some(kind) =
                                            mind_palette_preview_grid(ui, style.theme, &theme, style.skeleton)
                                        {
                                            style.theme = kind;
                                            style.apply_theme_background(kind);
                                            style.clear_positions();
                                        }
                                    } else if settings_tab == 1 {
                                        let _ = mind_fold_header(
                                            ui,
                                            &mut self.mindmap_dialog.text_open,
                                            "文本",
                                        );
                                        if self.mindmap_dialog.text_open {
                                        ui.add_space(8.0);
                                        let row_gap = 8.0;
                                        let row_w = ui.available_width();
                                        let font_w = (row_w * 0.62).max(120.0);
                                        let size_w = (row_w - font_w - row_gap).max(56.0);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = row_gap;
                                            egui::ComboBox::from_id_salt("mindmap_text_font")
                                                .width(font_w)
                                                .selected_text(style.font_family.label())
                                                .show_ui(ui, |ui| {
                                                    for font in MindFont::ALL {
                                                        ui.selectable_value(
                                                            &mut style.font_family,
                                                            font,
                                                            font.label(),
                                                        );
                                                    }
                                                });
                                            egui::ComboBox::from_id_salt("mindmap_text_size")
                                                .width(size_w)
                                                .selected_text(style.font_size.to_string())
                                                .show_ui(ui, |ui| {
                                                    for s in [
                                                        10u16, 12, 14, 16, 18, 20, 22, 24, 28,
                                                        32, 36,
                                                    ] {
                                                        ui.selectable_value(
                                                            &mut style.font_size,
                                                            s,
                                                            s.to_string(),
                                                        );
                                                    }
                                                });
                                        });
                                        ui.add_space(8.0);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = row_gap;
                                            egui::ComboBox::from_id_salt("mindmap_text_weight")
                                                .width(font_w)
                                                .selected_text(style.font_weight.label())
                                                .show_ui(ui, |ui| {
                                                    for weight in MindFontWeight::ALL {
                                                        ui.selectable_value(
                                                            &mut style.font_weight,
                                                            weight,
                                                            weight.label(),
                                                        );
                                                    }
                                                });
                                            let mut hex = std::mem::take(
                                                &mut self.mindmap_dialog.text_hex,
                                            );
                                            ui.allocate_ui_with_layout(
                                                egui::vec2(size_w, 26.0),
                                                egui::Layout::left_to_right(
                                                    egui::Align::Center,
                                                ),
                                                |ui| {
                                                    ui.set_width(size_w);
                                                    mind_text_color_button(
                                                        ui,
                                                        &mut style,
                                                        &mut hex,
                                                        &theme,
                                                    );
                                                },
                                            );
                                            self.mindmap_dialog.text_hex = hex;
                                        });
                                        ui.add_space(10.0);
                                        mind_text_style_bar(ui, &mut style, &theme);
                                        ui.add_space(10.0);
                                        mind_text_align_bar(ui, &mut style, &theme);
                                        }
                                        ui.add_space(10.0);
                                        mind_numbering_row(ui, &mut style, &theme);
                                        ui.add_space(8.0);
                                        ui.separator();
                                        ui.horizontal(|ui| {
                                            let _ = mind_fold_header(
                                                ui,
                                                &mut self.mindmap_dialog.shape_open,
                                                "形状",
                                            );
                                            if self.mindmap_dialog.shape_open {
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        let r = mind_shape_dropdown(
                                                            ui,
                                                            style.shape,
                                                            &theme,
                                                        );
                                                        egui::Popup::menu(&r).show(|ui| {
                                                            mind_shape_grid(
                                                                ui,
                                                                &mut style,
                                                                &theme,
                                                            );
                                                        });
                                                    },
                                                );
                                            }
                                        });
                                        if self.mindmap_dialog.shape_open {
                                            ui.add_space(8.0);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new("填充").size(14.0),
                                                );
                                                egui::ComboBox::from_id_salt(
                                                    "mindmap_fill_mode",
                                                )
                                                .width(92.0)
                                                .selected_text(if style.fill.is_some() {
                                                    "纯色"
                                                } else {
                                                    "无"
                                                })
                                                .show_ui(ui, |ui| {
                                                    if ui
                                                        .selectable_label(
                                                            style.fill.is_none(),
                                                            "无",
                                                        )
                                                        .clicked()
                                                    {
                                                        style.fill = None;
                                                    }
                                                    if ui
                                                        .selectable_label(
                                                            style.fill.is_some(),
                                                            "纯色",
                                                        )
                                                        .clicked()
                                                        && style.fill.is_none()
                                                    {
                                                        style.fill = Some(
                                                            egui::Color32::from_rgb(
                                                                0x4A, 0x90, 0xE2,
                                                            ),
                                                        );
                                                    }
                                                });
                                                let sw = ui.available_width().max(40.0);
                                                let r = mind_swatch_button(
                                                    ui,
                                                    style.fill,
                                                    sw,
                                                    &theme,
                                                );
                                                let recent =
                                                    &mut self.mindmap_dialog.recent_colors;
                                                let hex =
                                                    &mut self.mindmap_dialog.fill_hex;
                                                let more =
                                                    &mut self.mindmap_dialog.picker_more;
                                                let ty =
                                                    &mut self.mindmap_dialog.picker_type;
                                                egui::Popup::menu(&r).show(|ui| {
                                                    mind_color_picker(
                                                        ui,
                                                        &mut style,
                                                        recent,
                                                        hex,
                                                        more,
                                                        ty,
                                                        &theme,
                                                    );
                                                });
                                            });
                                            ui.add_space(8.0);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new("边框").size(14.0),
                                                );
                                                let r = mind_border_style_dropdown(
                                                    ui,
                                                    style.border_style,
                                                    &theme,
                                                );
                                                egui::Popup::menu(&r).show(|ui| {
                                                    mind_border_type_menu(
                                                        ui,
                                                        &mut style,
                                                        &theme,
                                                    );
                                                });
                                                let sw = ui.available_width().max(40.0);
                                                let shown = style.border.unwrap_or_else(
                                                    || {
                                                        egui::Color32::from_rgb(
                                                            0x80, 0x80, 0x80,
                                                        )
                                                    },
                                                );
                                                let r = mind_swatch_button(
                                                    ui,
                                                    Some(shown),
                                                    sw,
                                                    &theme,
                                                );
                                                let recent = &mut self
                                                    .mindmap_dialog
                                                    .border_recent_colors;
                                                let hex =
                                                    &mut self.mindmap_dialog.border_hex;
                                                let more =
                                                    &mut self.mindmap_dialog.border_picker_more;
                                                egui::Popup::menu(&r).show(|ui| {
                                                    mind_style_color_picker(
                                                        ui,
                                                        "markd_mind_border_color_system",
                                                        &mut style.border,
                                                        recent,
                                                        hex,
                                                        more,
                                                        &theme,
                                                    );
                                                });
                                            });
                                            ui.add_space(8.0);
                                            let width_label = if style.border_width <= 0.0 {
                                                "无"
                                            } else if style.border_width < 1.5 {
                                                "细"
                                            } else if style.border_width < 2.5 {
                                                "中等"
                                            } else if style.border_width < 3.5 {
                                                "粗"
                                            } else {
                                                "特粗"
                                            };
                                            egui::ComboBox::from_id_salt(
                                                "mindmap_border_width",
                                            )
                                            .width(ui.available_width())
                                            .selected_text(width_label)
                                            .show_ui(ui, |ui| {
                                                for (w, label) in [
                                                    (0.0_f32, "无"),
                                                    (1.0, "细"),
                                                    (2.0, "中等"),
                                                    (3.0, "粗"),
                                                    (4.0, "特粗"),
                                                ] {
                                                    ui.selectable_value(
                                                        &mut style.border_width,
                                                        w,
                                                        label,
                                                    );
                                                }
                                            });
                                        }
                                        ui.add_space(8.0);
                                        ui.separator();
                                        ui.horizontal(|ui| {
                                            let _ = mind_fold_header(
                                                ui,
                                                &mut self.mindmap_dialog.branch_open,
                                                "分支",
                                            );
                                            if self.mindmap_dialog.branch_open {
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        mind_connector_button(
                                                            ui,
                                                            104.0,
                                                            &mut style,
                                                            &theme,
                                                        );
                                                    },
                                                );
                                            }
                                        });
                                        if self.mindmap_dialog.branch_open {
                                            ui.add_space(8.0);
                                            // 线条粗细独占一行，和参考图一样整行一个选择框。
                                            let width_w = ui.available_width();
                                            let r = mind_line_width_button(
                                                ui, width_w, &style, &theme,
                                            );
                                            egui::Popup::menu(&r).show(|ui| {
                                                mind_line_width_menu(
                                                    ui, &mut style, &theme,
                                                );
                                            });
                                            ui.add_space(8.0);
                                            let gap = 8.0;
                                            let w = ((ui.available_width() - gap * 2.0) / 3.0)
                                                .max(56.0);
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = gap;
                                                mind_line_style_button(
                                                    ui, w, &mut style, &theme,
                                                );
                                                mind_endpoint_button(
                                                    ui, w, &mut style, &theme,
                                                );
                                                let recent = &mut self
                                                    .mindmap_dialog
                                                    .line_recent_colors;
                                                let hex =
                                                    &mut self.mindmap_dialog.line_hex;
                                                let more = &mut self
                                                    .mindmap_dialog
                                                    .line_picker_more;
                                                mind_line_color_button(
                                                    ui,
                                                    w,
                                                    &mut style,
                                                    recent,
                                                    hex,
                                                    more,
                                                    &theme,
                                                );
                                            });
                                            ui.add_space(8.0);
                                            mind_rainbow_row(ui, &mut style, &theme);
                                        }
                                        ui.add_space(12.0);
                                        ui.separator();
                                        ui.add_space(4.0);
                                        let reset = ui.add_sized(
                                            egui::vec2(ui.available_width(), 30.0),
                                            egui::Button::new(
                                                egui::RichText::new("重设样式").size(14.0),
                                            ),
                                        );
                                        if reset
                                            .on_hover_text(
                                                "恢复系统默认的结构、文字、形状和分支样式",
                                            )
                                            .clicked()
                                        {
                                            style = crate::render::default_mindmap_style();
                                        }
                                        ui.add_space(4.0);
                                        let is_default = self.config.mindmap_default_style.is_some();
                                        let set_default = ui.add_sized(
                                            egui::vec2(ui.available_width(), 30.0),
                                            egui::Button::new(
                                                egui::RichText::new(if is_default {
                                                    "更新默认样式"
                                                } else {
                                                    "设置默认样式"
                                                })
                                                .size(14.0),
                                            ),
                                        );
                                        if set_default
                                            .on_hover_text(
                                                "把当前样式保存为新思维导图的默认值，重启后依然生效",
                                            )
                                            .clicked()
                                        {
                                            // 用 codec 生成完整的 @style 行，只存样式不存大纲。
                                            let line = crate::render::with_mind_style("", &style)
                                                .lines()
                                                .next()
                                                .unwrap_or("")
                                                .to_string();
                                            self.config.mindmap_default_style = Some(line);
                                            self.config.save();
                                            self.status = "已将当前样式设为新建思维导图的默认值".to_string();
                                        }
                                    } else {
                                        // 标记：点一下就给选中节点加上前缀图标。
                                        if let Some(symbol) = mind_mark_groups(ui, &theme) {
                                            icon_pick = Some(symbol);
                                        }
                                    }
                                    });
                        }
                    });
                    // 骨架下拉：浮层向左侧展开，不挤占样式面板和画布。
                    if settings_open && skeleton_open && !export_open {
                        let pop_w = 372.0;
                        let pop_h = (canvas_rect.height() - 8.0).clamp(180.0, 560.0);
                        let panel_left = canvas_rect.right() + 8.0;
                        // Frame 自带 12px 内边距，按外框宽度让开面板。
                        let x = (panel_left - pop_w - 24.0 - 12.0)
                            .max(canvas_rect.left() + 8.0);
                        let y = canvas_rect.top() + 8.0;
                        let area = egui::Area::new(
                            egui::Id::unique(("markd_mindmap_skeleton_menu", seq)),
                        )
                        .fixed_pos(egui::pos2(x, y))
                        .order(egui::Order::Foreground)
                        .show(ui.ctx(), |ui| {
                            egui::Frame::popup(ui.style())
                                .inner_margin(egui::Margin::same(12))
                                .corner_radius(8)
                                .show(ui, |ui| {
                                    ui.set_width(pop_w);
                                    egui::ScrollArea::vertical()
                                        .id_salt("mindmap_skeleton_menu_scroll")
                                        .max_height(pop_h)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            let gap = 8.0;
                                            let card_w =
                                                (pop_w - gap * 2.0) / 3.0;
                                            for (group, cards) in SKELETON_GROUPS {
                                                ui.label(
                                                    egui::RichText::new(group)
                                                        .size(13.0)
                                                        .strong(),
                                                );
                                                ui.add_space(6.0);
                                                ui.horizontal_wrapped(|ui| {
                                                    for &(sk, dir, name) in cards {
                                                        let selected =
                                                            style.skeleton == sk
                                                                && (!matches!(
                                                                    sk,
                                                                    MindSkeleton::Logic
                                                                        | MindSkeleton::ArcFan
                                                                ) || style.dir
                                                                    == dir);
                                                        let (rect, resp) =
                                                            ui.allocate_exact_size(
                                                                egui::vec2(card_w, 74.0),
                                                                egui::Sense::click(),
                                                            );
                                                        paint_mind_skeleton_card(
                                                            ui.painter(),
                                                            rect,
                                                            sk,
                                                            dir,
                                                            selected,
                                                            &theme,
                                                        );
                                                        if resp.clicked() {
                                                            style.skeleton = sk;
                                                            if matches!(
                                                                sk,
                                                                MindSkeleton::Logic
                                                                    | MindSkeleton::ArcFan
                                                            ) {
                                                                style.dir = dir;
                                                            }
                                                            // 括号图基本样式是一整套预设：
                                                            // 同时套用参考图配色与间距。
                                                            if sk.is_bracket_style() {
                                                                style.theme =
                                                                    MindThemeKind::Terracotta;
                                                                style.branch_gap_h = 64.0;
                                                                style.branch_gap_v = 34.0;
                                                                style.child_gap_h = 64.0;
                                                                style.child_gap_v = 32.0;
                                                            }
                                                            // 基础思维导图 12 种预设：
                                                            // 自动选择方向并套用参考图间距。
                                                            if let Some(kind) = sk.basic_style() {
                                                                apply_basic_style_defaults(
                                                                    &mut style, kind,
                                                                );
                                                            }
                                                            style.clear_positions();
                                                            skeleton_open = false;
                                                        }
                                                        resp.on_hover_text(name)
                                                            .on_hover_cursor(
                                                                egui::CursorIcon::PointingHand,
                                                            );
                                                    }
                                                });
                                                ui.add_space(12.0);
                                            }
                                        });
                                });
                        });
                        // 点画布空白处收起下拉；点选择器本身或面板其它控件不收起。
                        if ui.ctx().input(|i| i.pointer.any_click())
                            && let Some(pos) = ui.ctx().pointer_latest_pos()
                            && !area.response.rect.contains(pos)
                        {
                            let panel_rect = egui::Rect::from_min_max(
                                egui::pos2(panel_left, canvas_rect.top() + 2.0),
                                egui::pos2(panel_left + 300.0, canvas_rect.bottom() - 8.0),
                            );
                            if !panel_rect.contains(pos) {
                                skeleton_open = false;
                            }
                        }
                    }
                    if !settings_open {
                        skeleton_open = false;
                    }
                    // 主操作浮在画布右下角、横向滚动条上方，不再单独占用一行。
                    // 导出设置弹窗打开时隐藏这些浮层，避免盖住预览。
                    if canvas_rect.width() > 80.0 && !export_open {
                        let primary = if is_edit { "完成" } else { "插入" };
                        // 面板已占独立一列，按钮贴着画布右下角即可。
                        let right = canvas_rect.right() - 8.0;
                        // 底部横向滚动条会占用画布下沿，主按钮再抬高一点避免压住它。
                        let bottom = canvas_rect.bottom() - 14.0;
                        egui::Area::new(egui::Id::NULL.with("markd_mindmap_actions"))
                            .fixed_pos(egui::pos2(right, bottom))
                            .pivot(egui::Align2::RIGHT_BOTTOM)
                            .order(egui::Order::Foreground)
                            .show(ctx, |ui| {
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(
                                            egui::Button::new("取消")
                                                .fill(theme.panel)
                                                .min_size(egui::vec2(68.0, MIND_BAR_H))
                                                .corner_radius(6.0),
                                        )
                                        .on_hover_text("放弃本次修改（Esc）")
                                        .clicked()
                                    {
                                        op = Some("cancel");
                                    }
                                    ui.add_space(6.0);
                                    let btn = egui::Button::new(
                                        egui::RichText::new(primary)
                                            .strong()
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(theme.accent)
                                    .min_size(egui::vec2(84.0, MIND_BAR_H))
                                    .corner_radius(6.0);
                                    if ui
                                        .add(btn)
                                        .on_hover_text("确认并写入文档")
                                        .clicked()
                                    {
                                        op = Some("insert");
                                    }
                                });
                            });
                    }
                    // 统计与视图工具浮在画布左下角、横向滚动条上方，省出底部一整行高度。
                    if canvas_rect.width() > 80.0 && !export_open {
                        let (topics, words, chars) =
                            mindmap_stats(&self.mindmap_dialog.text);
                        egui::Area::new(egui::Id::NULL.with("markd_mindmap_status"))
                            .fixed_pos(egui::pos2(
                                canvas_rect.left() + 8.0,
                                canvas_rect.bottom() - 14.0,
                            ))
                            .pivot(egui::Align2::LEFT_BOTTOM)
                            .order(egui::Order::Foreground)
                            .show(ctx, |ui| {
                                egui::Frame::new()
                                    .fill(theme.panel)
                                    .stroke(egui::Stroke::new(1.0, theme.border))
                                    .corner_radius(6.0)
                                    .inner_margin(egui::Margin::symmetric(8, 4))
                                    .show(ui, |ui| {
                                        // 弹窗内默认 interact_size.y = 30，会把滑块撑高，
                                        // 让状态条比右侧「取消 / 插入」按钮高一截。
                                        // 内容高度 = 总高 - 上下内边距 4×2 - 描边 1×2，
                                        // 这样外框总高与右侧按钮完全一致。
                                        ui.spacing_mut().interact_size.y =
                                            MIND_BAR_H - 8.0 - 2.0;
                                        // 按钮默认上下留白 2，会让 16px 的「◎」比滑块高，
                                        // 收窄到 1 保证所有控件都不超过行高。
                                        ui.spacing_mut().button_padding.y = 1.0;
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            // 主题数做成可点的胶囊，点击在状态栏上方弹出
                                            // 主题 / 字数 / 字符数的统计气泡。
                                            let pill_id = ui
                                                .make_persistent_id(
                                                    "markd_mindmap_stats_pill",
                                                );
                                            let popup_id = pill_id.with("popup");
                                            let open = egui::Popup::is_id_open(
                                                ui.ctx(),
                                                popup_id,
                                            );
                                            let galley = ui.painter().layout_no_wrap(
                                                format!("主题：{topics}"),
                                                egui::FontId::proportional(13.0),
                                                theme.text,
                                            );
                                            // 胶囊高度跟随行高，避免文字行高把状态条撑高。
                                            let (rect, _) = ui.allocate_exact_size(
                                                egui::vec2(
                                                    galley.size().x + 14.0,
                                                    MIND_BAR_H - 8.0 - 2.0,
                                                ),
                                                egui::Sense::hover(),
                                            );
                                            if open {
                                                ui.painter().rect_filled(
                                                    rect,
                                                    egui::CornerRadius::same(5),
                                                    theme.accent.gamma_multiply(0.14),
                                                );
                                            } else if ui.rect_contains_pointer(rect) {
                                                ui.painter().rect_filled(
                                                    rect,
                                                    egui::CornerRadius::same(5),
                                                    ui.visuals().widgets.hovered.weak_bg_fill,
                                                );
                                            }
                                            ui.painter().galley(
                                                rect.center() - galley.size() * 0.5,
                                                galley,
                                                theme.text,
                                            );
                                            let pill = ui
                                                .interact(
                                                    rect,
                                                    pill_id,
                                                    egui::Sense::click(),
                                                )
                                                .on_hover_text(
                                                    "查看主题数 / 字数 / 字符数",
                                                )
                                                .on_hover_cursor(
                                                    egui::CursorIcon::PointingHand,
                                                );
                                            egui::Popup::from_toggle_button_response(
                                                &pill,
                                            )
                                            .align(egui::RectAlign::TOP_START)
                                            .gap(6.0)
                                            .frame(
                                                egui::Frame::new()
                                                    .fill(theme.panel)
                                                    .stroke(egui::Stroke::new(
                                                        1.0,
                                                        theme.border,
                                                    ))
                                                    .corner_radius(8.0)
                                                    .inner_margin(
                                                        egui::Margin::symmetric(14, 10),
                                                    )
                                                    .shadow(egui::epaint::Shadow {
                                                        offset: [0, 4],
                                                        blur: 12,
                                                        spread: 0,
                                                        color: egui::Color32::from_black_alpha(28),
                                                    }),
                                            )
                                            .show(|ui| {
                                                ui.spacing_mut().item_spacing.y = 6.0;
                                                for (name, value) in [
                                                    ("主题", topics),
                                                    ("字数", words),
                                                    ("字符数", chars),
                                                ] {
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            egui::RichText::new(
                                                                format!("{name}："),
                                                            )
                                                            .color(theme.dim),
                                                        );
                                                        ui.label(
                                                            egui::RichText::new(
                                                                value.to_string(),
                                                            )
                                                            .strong()
                                                            .color(theme.text),
                                                        );
                                                    });
                                                }
                                            });
                                            ui.separator();
                                            if ui
                                                .button(egui::RichText::new("◎").size(16.0))
                                                .on_hover_text("画布回到中心")
                                                .clicked()
                                            {
                                                recenter = true;
                                            }
                                            ui.separator();
                                            if ui
                                                .button(egui::RichText::new("－").size(15.0))
                                                .on_hover_text("缩小画布")
                                                .clicked()
                                            {
                                                zoom = (zoom - 0.1).max(0.4);
                                            }
                                            ui.spacing_mut().slider_width = 110.0;
                                            ui.add(
                                                egui::Slider::new(&mut zoom, 0.4..=2.5)
                                                    .show_value(false)
                                                    .step_by(0.05),
                                            );
                                            if ui
                                                .button(egui::RichText::new("＋").size(15.0))
                                                .on_hover_text("放大画布")
                                                .clicked()
                                            {
                                                zoom = (zoom + 0.1).min(2.5);
                                            }
                                            ui.label(format!("{:.0}%", zoom * 100.0));
                                        });
                                    });
                            });
                    }
                    // 选中节点后显示两个圆形「+」：右侧居中加子主题，底部居中加同级主题。
                    });
                if let Some(inner) = window_resp
                    && !detached
                {
                    // 内置标题栏关掉后由这里记住位置：拖动增量与左上角缩放都算进去。
                    self.mindmap_dialog.pos = Some(inner.response.rect.min + drag_delta);
                }
                // 导出图片设置弹窗：左侧实时预览，右侧格式 / 品质 / 水印 / 背景 / 内容。
                if export_open {
                    let mut open = true;
                    let mut do_export = false;
                    let mut do_copy = false;
                    let mut export_payload: Option<String> = None;
                    egui::Window::new(format!("导出为{}图片", export_format.label()))
                        .id(egui::Id::NULL.with("markd_mindmap_export"))
                        .open(&mut open)
                        .collapsible(false)
                        .resizable(false)
                        .fade_in(false)
                        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                        .default_width(720.0)
                        .show(ctx, |ui| {
                            let (code, mut export_style) = self.mindmap_export_doc(export_selected);
                            export_style.watermark = match export_watermark {
                                super::MindExportWatermark::None => String::new(),
                                super::MindExportWatermark::Custom => {
                                    export_watermark_text.trim().to_string()
                                }
                                super::MindExportWatermark::Default => {
                                    export_style.watermark.clone()
                                }
                            };
                            let transparent =
                                export_transparent && export_format != super::MindExportFormat::Jpg;
                            let svg = crate::render::mindmap_svg_with(
                                ui,
                                &code,
                                &theme,
                                &export_style,
                                zoom,
                                transparent,
                            );
                            const PANEL_H: f32 = 404.0;
                            ui.horizontal_top(|ui| {
                                egui::Frame::new()
                                    .stroke(egui::Stroke::new(1.0, theme.border))
                                    .corner_radius(10.0)
                                    .inner_margin(10.0)
                                    .show(ui, |ui| {
                                        ui.set_width(344.0);
                                        ui.set_height(PANEL_H);
                                        let preview_viewport = egui::vec2(344.0, PANEL_H - 28.0);
                                        ui.allocate_ui(preview_viewport, |ui| {
                                            mind_export_preview(
                                                ui,
                                                &svg,
                                                preview_viewport,
                                                export_preview_zoom,
                                                transparent,
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new("预览效果")
                                                    .small()
                                                    .color(theme.dim),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    egui::Frame::new()
                                                        .fill(theme.panel)
                                                        .stroke(egui::Stroke::new(
                                                            1.0,
                                                            theme.border,
                                                        ))
                                                        .corner_radius(6.0)
                                                        .inner_margin(2.0)
                                                        .show(ui, |ui| {
                                                            ui.horizontal(|ui| {
                                                                if mind_export_icon_button(
                                                                    ui,
                                                                    "zoom_in",
                                                                    "放大预览",
                                                                    &theme,
                                                                ) {
                                                                    export_preview_zoom =
                                                                        (export_preview_zoom
                                                                            + 0.15)
                                                                            .min(2.5);
                                                                }
                                                                if mind_export_icon_button(
                                                                    ui,
                                                                    "zoom_out",
                                                                    "缩小预览",
                                                                    &theme,
                                                                ) {
                                                                    export_preview_zoom =
                                                                        (export_preview_zoom
                                                                            - 0.15)
                                                                            .max(0.25);
                                                                }
                                                                if mind_export_icon_button(
                                                                    ui,
                                                                    "fit",
                                                                    "适配窗口",
                                                                    &theme,
                                                                ) {
                                                                    export_preview_zoom = 1.0;
                                                                }
                                                            });
                                                        });
                                                },
                                            );
                                        });
                                    });
                                ui.add_space(14.0);
                                ui.allocate_ui_with_layout(
                                    egui::vec2(292.0, PANEL_H),
                                    egui::Layout::top_down(egui::Align::LEFT),
                                    |ui| {
                                        ui.label(egui::RichText::new("导出格式").strong());
                                        ui.horizontal(|ui| {
                                            for format in [
                                                super::MindExportFormat::Png,
                                                super::MindExportFormat::Jpg,
                                                super::MindExportFormat::Svg,
                                            ] {
                                                if mind_export_format_card(
                                                    ui,
                                                    format.label(),
                                                    export_format == format,
                                                    true,
                                                    &theme,
                                                )
                                                .clicked()
                                                {
                                                    export_format = format;
                                                }
                                            }
                                        });
                                        ui.add_space(10.0);
                                        ui.label(egui::RichText::new("导出品质").strong());
                                        ui.horizontal(|ui| {
                                            ui.radio_value(&mut export_high, true, "高清图片");
                                            ui.label(
                                                egui::RichText::new("普通品质的1.5-3倍")
                                                    .small()
                                                    .color(theme.dim),
                                            );
                                        });
                                        ui.radio_value(&mut export_high, false, "普通图片");
                                        ui.add_space(10.0);
                                        ui.label(egui::RichText::new("水印设置").strong());
                                        ui.horizontal(|ui| {
                                            ui.radio_value(
                                                &mut export_watermark,
                                                super::MindExportWatermark::None,
                                                "无水印",
                                            );
                                            ui.radio_value(
                                                &mut export_watermark,
                                                super::MindExportWatermark::Custom,
                                                "自定义",
                                            );
                                            let has_default = !self
                                                .mindmap_dialog
                                                .style
                                                .watermark
                                                .trim()
                                                .is_empty();
                                            ui.add_enabled_ui(has_default, |ui| {
                                                ui.radio_value(
                                                    &mut export_watermark,
                                                    super::MindExportWatermark::Default,
                                                    "默认水印",
                                                );
                                            });
                                        });
                                        if export_watermark == super::MindExportWatermark::Custom {
                                            ui.add(
                                                egui::TextEdit::singleline(
                                                    &mut export_watermark_text,
                                                )
                                                .desired_width(220.0)
                                                .hint_text("输入水印文字"),
                                            );
                                        } else if export_watermark
                                            == super::MindExportWatermark::Default
                                            && self.mindmap_dialog.style.watermark.trim().is_empty()
                                        {
                                            export_watermark = super::MindExportWatermark::None;
                                        }
                                        ui.add_space(10.0);
                                        ui.label(egui::RichText::new("背景设置").strong());
                                        ui.horizontal(|ui| {
                                            ui.radio_value(
                                                &mut export_transparent,
                                                false,
                                                "默认背景",
                                            );
                                            ui.add_enabled_ui(
                                                export_format != super::MindExportFormat::Jpg,
                                                |ui| {
                                                    ui.radio_value(
                                                        &mut export_transparent,
                                                        true,
                                                        "透明背景",
                                                    );
                                                },
                                            );
                                        });
                                        if export_format == super::MindExportFormat::Jpg
                                            && export_transparent
                                        {
                                            export_transparent = false;
                                        }
                                        ui.add_space(10.0);
                                        ui.label(egui::RichText::new("选择内容").strong());
                                        ui.horizontal(|ui| {
                                            ui.radio_value(&mut export_selected, false, "当前画布");
                                            ui.radio_value(
                                                &mut export_selected,
                                                true,
                                                "当前选中内容",
                                            );
                                        });
                                        ui.add_space((ui.available_height() - 42.0).max(0.0));
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                let primary = egui::Button::new(
                                                    egui::RichText::new("导出")
                                                        .strong()
                                                        .color(egui::Color32::WHITE),
                                                )
                                                .fill(theme.accent)
                                                .min_size(egui::vec2(92.0, 32.0))
                                                .corner_radius(6.0);
                                                if ui.add(primary).clicked() {
                                                    do_export = true;
                                                    export_payload = Some(svg.clone());
                                                }
                                                if ui
                                                    .add(
                                                        egui::Button::new("复制为图片")
                                                            .min_size(egui::vec2(96.0, 32.0))
                                                            .corner_radius(6.0),
                                                    )
                                                    .clicked()
                                                {
                                                    do_copy = true;
                                                    export_payload = Some(svg.clone());
                                                }
                                            },
                                        );
                                    },
                                );
                            });
                        });
                    export_open = open;
                    if do_copy && let Some(svg) = export_payload.as_deref() {
                        self.mindmap_copy_export(svg);
                    }
                    if do_export && let Some(svg) = export_payload.as_deref() {
                        self.mindmap_save_export(svg, export_format, export_high);
                        export_open = false;
                    }
                }
                // 画布右上角的快捷样式按钮：白色圆角浮钮，点击展开右侧样式面板。
                // 面板已占独立一列，按钮始终贴在画布右上角，正好落在面板左侧。
                if canvas_rect.width() > 80.0 && !export_open {
                    let btn_size = 34.0;
                    let btn_pos = egui::pos2(
                        canvas_rect.right() - btn_size - 8.0,
                        canvas_rect.top() + 2.0,
                    );
                    egui::Area::new(egui::Id::unique(("markd_mindmap_style_btn", seq)))
                        .fixed_pos(btn_pos)
                        .order(egui::Order::Foreground)
                        .show(ctx, |ui| {
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(btn_size, btn_size),
                                egui::Sense::click(),
                            );
                            let painter = ui.painter();
                            painter.rect_filled(
                                rect.translate(egui::vec2(0.0, 1.5)).expand(1.0),
                                egui::CornerRadius::same(9),
                                egui::Color32::from_black_alpha(18),
                            );
                            painter.rect_filled(rect, egui::CornerRadius::same(8), theme.panel);
                            painter.rect_stroke(
                                rect,
                                egui::CornerRadius::same(8),
                                egui::Stroke::new(
                                    1.0,
                                    if settings_open {
                                        theme.accent
                                    } else {
                                        theme.border
                                    },
                                ),
                                egui::StrokeKind::Inside,
                            );
                            let c = rect.center();
                            for (i, dy) in [-5.5f32, 0.0, 5.5].into_iter().enumerate() {
                                let y = c.y + dy;
                                painter.line_segment(
                                    [egui::pos2(c.x - 8.0, y), egui::pos2(c.x + 8.0, y)],
                                    egui::Stroke::new(1.4, theme.text),
                                );
                                let knob = match i {
                                    0 => c.x + 4.5,
                                    1 => c.x - 3.5,
                                    _ => c.x + 1.0,
                                };
                                painter.circle_filled(egui::pos2(knob, y), 2.0, theme.accent);
                            }
                            if resp.clicked() {
                                settings_open = !settings_open;
                                if settings_open {
                                    // 进入只读预览：结束正在进行的节点编辑 / 拖动。
                                    self.mindmap_dialog.editing_line = None;
                                    self.mindmap_dialog.edit_rect = None;
                                    self.mindmap_dialog.drag = None;
                                }
                            }
                            resp.on_hover_text("样式 / 主题样式");
                        });
                }
                self.mindmap_dialog.style = style;
                self.mindmap_dialog.ribbon_tab = tab;
                self.mindmap_dialog.outline_collapsed = collapsed;
                self.mindmap_dialog.settings_open = settings_open;
                self.mindmap_dialog.settings_tab = settings_tab;
                self.mindmap_dialog.skeleton_open = skeleton_open;
                self.mindmap_dialog.zoom = zoom;
                self.mindmap_dialog.pan_mode = pan_mode;
                if recenter {
                    self.mindmap_dialog.canvas_scroll = egui::Vec2::ZERO;
                    self.mindmap_dialog.canvas_centered = false;
                }
                self.mindmap_dialog.find_open = find_open;
                self.mindmap_dialog.find = find.clone();
                self.mindmap_dialog.replace = replace.clone();
                self.mindmap_dialog.prompt = prompt;
                self.mindmap_dialog.prompt_text = prompt_text.clone();
                self.mindmap_dialog.relation_target = relation_target;
                self.mindmap_dialog.export_open = export_open;
                self.mindmap_dialog.export_format = export_format;
                self.mindmap_dialog.export_high_quality = export_high;
                self.mindmap_dialog.export_watermark = export_watermark;
                self.mindmap_dialog.export_watermark_text = export_watermark_text.clone();
                self.mindmap_dialog.export_transparent = export_transparent;
                self.mindmap_dialog.export_selected_only = export_selected;
                self.mindmap_dialog.export_preview_zoom = export_preview_zoom;
                // 大纲输入框是直接改 text 的，这里按帧粒度补一份撤销快照。
                if self.mindmap_dialog.text != before_edit {
                    self.mindmap_record_undo(&before_edit);
                    // 增删节点会改变行号，旧的手动坐标可能落到别的节点上造成重叠。
                    self.mindmap_dialog.style.clear_positions();
                    // 摘要按节点文字重新锚定行号，结构变化后仍挂在原来的主题上。
                    self.mindmap_remap_summaries(&before_edit);
                    self.mindmap_remap_frames(&before_edit);
                    self.mindmap_remap_annotations(&before_edit);
                    self.mindmap_remap_tags(&before_edit);
                    self.mindmap_remap_relations(&before_edit);
                }
                if let Some((_line, _, _, _)) = drag_start {
                    // 先冻结所有节点，拖动过程中只改被拖的那一个。
                    self.mindmap_freeze_positions(&nodes, canvas_origin);
                }
                // Ctrl/Cmd + 点击节点：追加 / 取消多选，不进入拖动。
                // egui 对可拖拽节点在按下那一帧就报 drag_started、不报 clicked，
                // 所以多选必须在这里处理，否则 Ctrl+点击永远不会 toggle。
                let additive_drag = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
                if let Some((line, origin, pointer, half)) = drag_start {
                    if additive_drag {
                        self.mindmap_toggle_selected_line(line);
                    } else {
                        self.mindmap_dialog.selected_line = Some(line);
                        self.mindmap_dialog.select_all = false;
                        self.mindmap_dialog.selected_lines.clear();
                        self.mindmap_dialog.editing_line = None;
                        self.mindmap_dialog.drag = Some((line, origin, pointer, half));
                    }
                }
                if let Some((line, origin, pointer, half)) = self.mindmap_dialog.drag {
                    let released = ctx.input(|i| {
                        i.pointer.button_released(egui::PointerButton::Primary)
                            || !i.pointer.button_down(egui::PointerButton::Primary)
                    });
                    if released {
                        if line == 0 {
                            // 中心主题上下拖动只平移画布，不改变树的结构。
                            self.mindmap_dialog.drag = None;
                        } else if let Some(pos) = ctx.pointer_latest_pos() {
                            // 松手吸附：只移动被拖的节点，其它节点保持原位。
                            self.mindmap_drop_snap(line, pos, half, &nodes, canvas_origin);
                        } else {
                            self.mindmap_dialog.style.clear_positions();
                            self.mindmap_dialog.drag = None;
                        }
                    } else if let Some(pos) = ctx.pointer_latest_pos() {
                        if line == 0 {
                            // 按住中心主题拖动：整个画布上下左右平移，和桌面思维导图一致。
                            let target = self.mindmap_dialog.drag_scroll0 - (pos - pointer);
                            let max = (content_size - viewport_size).max(egui::Vec2::ZERO);
                            scroll =
                                egui::vec2(target.x.clamp(0.0, max.x), target.y.clamp(0.0, max.y));
                        } else {
                            // 拖动时实时吸附：接近同层节点就对齐列，接近兄弟就对齐行。
                            let free = origin + (pos - pointer);
                            let center =
                                self.mindmap_snap_node_center(line, free, &nodes, canvas_origin);
                            let root_x = nodes
                                .iter()
                                .find(|(l, _)| *l == 0)
                                .map(|(_, r)| r.center().x - canvas_origin.x)
                                .unwrap_or(0.0);
                            self.mindmap_move_node(line, center, half, root_x);
                        }
                    }
                }
                self.mindmap_dialog.canvas_scroll = scroll;
                if let Some(start) = pan_start {
                    let released = ctx.input(|i| {
                        i.pointer.button_released(egui::PointerButton::Primary)
                            || !i.pointer.button_down(egui::PointerButton::Primary)
                    });
                    if !released && let Some(pos) = ctx.pointer_latest_pos() {
                        // 往右/下拖内容时，滚动偏移反向减小。
                        self.mindmap_dialog.canvas_scroll = pan_origin - (pos - start);
                    }
                }
                // 跨帧状态回写：鼠标松开时清空起点，否则保留供下一帧延续框选 / 平移。
                let pointer_down =
                    ctx.input(|i| i.pointer.button_down(egui::PointerButton::Primary));
                if pointer_down {
                    self.mindmap_dialog.box_start = box_start;
                    self.mindmap_dialog.pan_start = pan_start;
                    self.mindmap_dialog.pan_origin = pan_origin;
                } else {
                    self.mindmap_dialog.box_start = None;
                    self.mindmap_dialog.pan_start = None;
                }
                // 单击只选中：不清空结构、不进入编辑；双击才进入节点内编辑。
                if let Some((line, _)) = clicked {
                    let additive = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
                    if additive {
                        self.mindmap_toggle_selected_line(line);
                    } else {
                        self.mindmap_dialog.selected_line = Some(line);
                        self.mindmap_dialog.select_all = false;
                        self.mindmap_dialog.selected_lines.clear();
                        self.mindmap_dialog.editing_line = None;
                        self.mindmap_dialog.edit_rect = None;
                    }
                }
                if let Some((line, rect)) = double_clicked {
                    self.mindmap_begin_edit(line, rect);
                }
                if context_edit
                    && let Some(line) = self.mindmap_dialog.selected_line
                    && let Some((_, rect)) = nodes.iter().find(|(l, _)| *l == line)
                {
                    self.mindmap_begin_edit(line, *rect);
                }
                if !export_open
                    && let (Some(_), Some(rect)) = (
                        self.mindmap_dialog.editing_line,
                        self.mindmap_dialog.edit_rect,
                    )
                {
                    let mut commit = false;
                    let mut cancel_edit = false;
                    let editing_line = self.mindmap_dialog.editing_line.unwrap_or(0);
                    let font_size = (self.mindmap_dialog.style.font_size as f32
                        * if editing_line == 0 { 1.18 } else { 1.0 }
                        * self.mindmap_dialog.zoom)
                        .max(10.0);
                    let text_color = if editing_line == 0 {
                        self.mindmap_dialog
                            .style
                            .fill
                            .map(|c| {
                                let lum =
                                    (c.r() as u32 * 299 + c.g() as u32 * 587 + c.b() as u32 * 114)
                                        / 1000;
                                if lum < 130 {
                                    egui::Color32::WHITE
                                } else {
                                    theme.text
                                }
                            })
                            .unwrap_or(theme.text)
                    } else {
                        theme.text
                    };
                    let editor_pos =
                        egui::pos2(rect.left() + 4.0, rect.center().y - font_size * 0.62);
                    egui::Area::new(egui::Id::NULL.with("markd_mindmap_inline_edit"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(editor_pos)
                        .show(ctx, |ui| {
                            let visuals = &mut ui.style_mut().visuals;
                            visuals.widgets.inactive.bg_fill = egui::Color32::TRANSPARENT;
                            visuals.widgets.hovered.bg_fill = egui::Color32::TRANSPARENT;
                            visuals.widgets.active.bg_fill = egui::Color32::TRANSPARENT;
                            visuals.widgets.inactive.fg_stroke.color = text_color;
                            visuals.widgets.hovered.fg_stroke.color = text_color;
                            visuals.widgets.active.fg_stroke.color = text_color;
                            let response = ui.add(
                                egui::TextEdit::singleline(&mut self.mindmap_dialog.edit_buffer)
                                    .frame(egui::Frame::NONE)
                                    .desired_width((rect.width() - 8.0).max(60.0))
                                    .font(egui::FontId::new(
                                        font_size,
                                        egui::FontFamily::Proportional,
                                    ))
                                    .text_color(text_color),
                            );
                            // 只在第一次打开时请求焦点；每帧强制抢焦点会让输入法
                            // 反复重置组合串，中文/日文输入时会出现“打字没反应”。
                            if !response.has_focus() && !response.lost_focus() {
                                response.request_focus();
                            }
                            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                cancel_edit = true;
                            }
                            // 单行输入框按 Enter 会主动失焦，用 lost_focus 判断提交；
                            // 输入法确认候选词的 Enter 不会让输入框失焦，因此不会误提交。
                            let ime_event = ui.input(|i| {
                                i.events.iter().any(|e| matches!(e, egui::Event::Ime(_)))
                            });
                            if response.lost_focus() && !ime_event {
                                commit = true;
                            }
                        });
                    if cancel_edit {
                        self.mindmap_dialog.editing_line = None;
                        self.mindmap_dialog.edit_buffer.clear();
                        self.mindmap_dialog.edit_rect = None;
                    } else if commit {
                        self.mindmap_commit_edit();
                    }
                }
                // Tab 必须单独处理：单击节点后画布本身会拿到焦点，
                // egui_wants_keyboard_input() 会把 Tab 当成普通焦点切换吞掉。
                if op.is_none()
                    && canvas_hovered
                    && self.mindmap_dialog.editing_line.is_none()
                    && self.mindmap_dialog.prompt.is_none()
                    && !find_open
                    && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
                {
                    op = Some("child");
                }
                // MindMaster 常用快捷键：Enter 同级、Delete 删除、F2 编辑。
                if canvas_hovered
                    && !ctx.egui_wants_keyboard_input()
                    && self.mindmap_dialog.editing_line.is_none()
                    && self.mindmap_dialog.prompt.is_none()
                    && !find_open
                    && op.is_none()
                {
                    let none = egui::Modifiers::NONE;
                    let selected = self.mindmap_dialog.selected_line;
                    if ctx.input_mut(|i| {
                        i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)
                            || i.consume_key(egui::Modifiers::CTRL, egui::Key::Z)
                    }) {
                        // Ctrl/Cmd+Z：撤销上一次结构 / 文字改动。
                        self.mindmap_undo();
                    } else if ctx.input_mut(|i| {
                        let cmd_shift = egui::Modifiers {
                            command: true,
                            shift: true,
                            ..Default::default()
                        };
                        let ctrl_shift = egui::Modifiers {
                            ctrl: true,
                            shift: true,
                            ..Default::default()
                        };
                        i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
                            || i.consume_key(egui::Modifiers::CTRL, egui::Key::Y)
                            || i.consume_key(cmd_shift, egui::Key::Z)
                            || i.consume_key(ctrl_shift, egui::Key::Z)
                    }) {
                        // Ctrl/Cmd+Y 或 Ctrl/Cmd+Shift+Z：重做。
                        self.mindmap_redo();
                    } else if ctx.input_mut(|i| {
                        i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)
                            || i.consume_key(egui::Modifiers::CTRL, egui::Key::A)
                    }) {
                        // Ctrl/Cmd+A：全选所有节点，此时快捷加粗等按钮作用于整张图。
                        self.mindmap_dialog.select_all = true;
                    } else if ctx.input_mut(|i| i.consume_key(none, egui::Key::Enter)) {
                        // 中心主题没有同级，Enter 直接加子主题。
                        op = Some(if selected == Some(0) {
                            "child"
                        } else {
                            "sibling"
                        });
                    } else if ctx.input_mut(|i| i.consume_key(none, egui::Key::F2)) {
                        if let Some(line) = selected
                            && let Some((_, rect)) = nodes.iter().find(|(l, _)| *l == line)
                        {
                            self.mindmap_begin_edit(line, *rect);
                        }
                    } else if (!self.mindmap_dialog.selected_lines.is_empty()
                        || selected != Some(0))
                        && (ctx.input_mut(|i| i.consume_key(none, egui::Key::Delete))
                            || ctx.input_mut(|i| i.consume_key(none, egui::Key::Backspace)))
                    {
                        op = Some("remove");
                    }
                }
                let pre_op_text = self.mindmap_dialog.text.clone();
                // 图片双来源菜单：与架构图同款交互（网络图片推荐在前）。
                let mut pick_local = false;
                let mut pick_network = false;
                if self.mindmap_dialog.image_menu_open {
                    let mut open = self.mindmap_dialog.image_menu_open;
                    egui::Window::new("插入图片")
                        .id(egui::Id::NULL.with("mindmap_image_menu"))
                        .open(&mut open)
                        .collapsible(false)
                        .resizable(false)
                        .default_size(egui::vec2(360.0, 160.0))
                        .show(ctx, |ui| {
                            ui.label(
                                egui::RichText::new("推荐：上传到图床，画质不失真、单文件分享更轻")
                                    .size(theme.body * 0.9)
                                    .color(theme.dim),
                            );
                            ui.add_space(6.0);
                            if ui
                                .add_sized(
                                    egui::vec2(340.0, 30.0),
                                    egui::Button::new(
                                        egui::RichText::new("上传网络图片（推荐）")
                                            .size(theme.body),
                                    ),
                                )
                                .clicked()
                            {
                                pick_network = true;
                            }
                            ui.add_space(4.0);
                            if ui
                                .add_sized(
                                    egui::vec2(340.0, 30.0),
                                    egui::Button::new(
                                        egui::RichText::new("上传本地图片").size(theme.body * 0.9),
                                    ),
                                )
                                .clicked()
                            {
                                pick_local = true;
                            }
                            ui.label(
                                egui::RichText::new("本地图片会转成 SVG，照片类可能失真、体积变大")
                                    .size(theme.body * 0.82)
                                    .color(theme.dim),
                            );
                        });
                    self.mindmap_dialog.image_menu_open = open;
                }
                if pick_local {
                    self.mindmap_dialog.image_menu_open = false;
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("选择本地图片")
                        .add_filter("图片", &["png", "jpg", "jpeg", "gif", "webp"])
                        .pick_file()
                    {
                        match std::fs::read(&path) {
                            Ok(bytes) => {
                                self.mindmap_dialog.image_task =
                                    Some(markd_ui_architecture::start_svg_convert(bytes));
                                self.mindmap_dialog.image_notice = None;
                            }
                            Err(e) => {
                                self.mindmap_dialog.image_notice =
                                    Some(format!("读取图片失败：{e}"));
                            }
                        }
                    }
                }
                if pick_network {
                    self.mindmap_dialog.image_menu_open = false;
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("选择要上传到图床的图片")
                        .add_filter("图片", &["png", "jpg", "jpeg", "gif", "webp"])
                        .pick_file()
                    {
                        // 与架构图同款：校验图床配置 → 后台上传 → 轮询结果。
                        match architecture::validate_network_host(&self.config) {
                            Ok(host_cfg) => {
                                let name = path
                                    .file_name()
                                    .map(|s| s.to_string_lossy().to_string())
                                    .unwrap_or_else(|| "image.png".to_string());
                                match std::fs::read(&path) {
                                    Ok(bytes) => {
                                        let job = architecture::ImageUploadJob {
                                            busy: std::sync::Arc::new(
                                                std::sync::atomic::AtomicBool::new(true),
                                            ),
                                            result: std::sync::Arc::new(std::sync::Mutex::new(
                                                None,
                                            )),
                                        };
                                        let busy = job.busy.clone();
                                        let result = job.result.clone();
                                        std::thread::spawn(move || {
                                            let outcome =
                                                crate::image_host::upload(&host_cfg, &name, &bytes);
                                            if let Ok(mut slot) = result.lock() {
                                                *slot = Some(outcome);
                                            }
                                            busy.store(false, std::sync::atomic::Ordering::Relaxed);
                                        });
                                        self.mindmap_dialog.image_upload_task = Some(job);
                                        self.mindmap_dialog.image_notice = None;
                                    }
                                    Err(e) => {
                                        self.mindmap_dialog.image_notice =
                                            Some(format!("读取图片失败：{e}"));
                                    }
                                }
                            }
                            Err(msg) => self.mindmap_dialog.image_notice = Some(msg),
                        }
                    }
                }

                // 后台任务轮询：本地矢量化 / 网络上传完成即插入图片节点。
                let task = self.mindmap_dialog.image_task.take();
                if let Some(task) = task {
                    match task.take_result() {
                        Some(Ok((svg, _aspect))) => {
                            let uri = markd_ui_architecture::svg_to_data_uri(&svg);
                            self.mindmap_insert_image_node(&uri, "本地图片");
                            self.mindmap_dialog.image_notice = None;
                        }
                        Some(Err(err)) => self.mindmap_dialog.image_notice = Some(err),
                        None => {
                            let pct = (task.progress() * 100.0) as u32;
                            self.status = format!("图片矢量化中… {pct}%");
                            ctx.request_repaint();
                            self.mindmap_dialog.image_task = Some(task);
                        }
                    }
                }
                let upload = self.mindmap_dialog.image_upload_task.take();
                if let Some(upload) = upload {
                    match upload.take_result() {
                        Some(Ok(url)) => {
                            self.mindmap_insert_image_node(&url, "网络图片");
                            self.mindmap_dialog.image_notice = None;
                        }
                        Some(Err(err)) => self.mindmap_dialog.image_notice = Some(err),
                        None => {
                            self.status = "正在上传图片到图床…".to_string();
                            ctx.request_repaint();
                            self.mindmap_dialog.image_upload_task = Some(upload);
                        }
                    }
                }
                if let Some(notice) = &self.mindmap_dialog.image_notice {
                    self.status = notice.clone();
                }

                if op.is_some() || icon_pick.is_some() || ai_expand {
                    self.mindmap_dialog.select_all = false;
                }
                if let Some(icon) = icon_pick {
                    self.mindmap_apply_icon(&icon);
                }
                if ai_expand {
                    self.mindmap_ai_expand();
                }
                match op {
                    Some("child") => self.mindmap_add_child(),
                    Some("sibling") => self.mindmap_add_sibling(),
                    Some("parent") => self.mindmap_add_parent(),
                    Some("remove") => self.mindmap_remove(),
                    Some("indent") => self.mindmap_shift(1),
                    Some("outdent") => self.mindmap_shift(-1),
                    Some("reset") => {
                        self.mindmap_dialog.text = super::tabs::MINDMAP_OUTLINE.to_string();
                        self.mindmap_dialog.selected_line = Some(0);
                    }
                    Some("reset_pos") => self.mindmap_reset_positions(),
                    Some("undo") => self.mindmap_undo(),
                    Some("redo") => self.mindmap_redo(),
                    Some("find_next") => self.mindmap_find_next(),
                    Some("replace_one") => self.mindmap_replace_one(),
                    Some("replace_all") => self.mindmap_replace_all(),
                    Some("note") => {
                        let text = self.mindmap_dialog.prompt_text.clone();
                        self.mindmap_add_annotation(&text);
                        self.mindmap_dialog.prompt = None;
                    }
                    Some("frame") => {
                        let idx = self.mindmap_selected_index();
                        self.mindmap_dialog.style.toggle_frame(idx);
                        self.mindmap_dialog.prompt = None;
                    }
                    Some("link") => {
                        let url = self.mindmap_dialog.prompt_text.trim().to_string();
                        if !url.is_empty() {
                            self.mindmap_insert_child_label("🔗 ", &url);
                        }
                        self.mindmap_dialog.prompt = None;
                    }
                    Some("summary") => {
                        let text = self.mindmap_dialog.prompt_text.clone();
                        self.mindmap_add_summary(&text);
                        self.mindmap_dialog.prompt = None;
                    }
                    Some("watermark") => {
                        self.mindmap_dialog.style.watermark =
                            self.mindmap_dialog.prompt_text.trim().to_string();
                        self.mindmap_dialog.prompt = None;
                    }
                    Some("insert") => self.confirm_mindmap_dialog(),
                    _ => {}
                }
                if self.mindmap_dialog.text != pre_op_text
                    && !matches!(op, Some("undo" | "redo" | "insert" | "cancel"))
                {
                    self.mindmap_record_undo(&pre_op_text);
                }
                if export_pdf {
                    self.confirm_mindmap_dialog();
                    if !self.mindmap_dialog.open {
                        self.export_pdf(ctx);
                    }
                }
                if let Some(kind) = export_kind {
                    self.mindmap_export_file(kind);
                }
                if op == Some("cancel") {
                    self.mindmap_dialog.style.clear_positions();
                    self.mindmap_dialog.drag = None;
                    self.mindmap_dialog.detached = false;
                    self.mindmap_dialog.open = false;
                }
            };
            if detached {
                let viewport_id = egui::ViewportId::from_hash_of("markd_mindmap_viewport");
                let builder = egui::ViewportBuilder::default()
                    .with_title("思维导图")
                    .with_inner_size([1100.0, 600.0])
                    .with_min_inner_size([820.0, 420.0])
                    .with_resizable(true);
                ctx.show_viewport_immediate(viewport_id, builder, |vctx, _| {
                    // 原生窗口的默认清屏色是黑的；先铺一层与对话框一致的底色，
                    // 缩放或 DPI 取整时也不会在边缘露出黑边。
                    let bg = vctx.style().visuals.window_fill;
                    vctx.layer_painter(egui::LayerId::background()).rect_filled(
                        vctx.content_rect(),
                        0.0,
                        bg,
                    );
                    draw(vctx);
                });
            } else {
                draw(ctx);
            }
        }

        // Pandoc 导出：左侧选格式，右侧定保存位置，确认后才交给后台进程。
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
