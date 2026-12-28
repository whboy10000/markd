//! 主窗口壳层弹窗：快速打开、全文搜索、关系图、备份恢复、写作统计、
//! 菜单窗口、关于窗口与偏好设置。这些窗口不依赖具体编辑功能模块，
//! 统一收在 `windows()` 的第一段。

use super::*;

impl MarkdApp {
    /// 备份窗口选择版本后：只写回编辑器缓冲区并标记脏，不直接覆盖磁盘源文件；
    /// 用户随后保存时才会落盘，并由保存链路生成一个新版本。
    pub(crate) fn apply_backup_restore(
        &mut self,
        ctx: &egui::Context,
        req: crate::app::dialogs::backup::RestoreRequest,
    ) {
        self.doc.record();
        self.doc.set_source(&req.content);
        self.on_changed();
        self.notify(
            ctx,
            format!(
                "已恢复到版本 #{}（尚未写入磁盘，保存后才会生成新版本）",
                req.version_no
            ),
        );
    }

    pub(super) fn show_window_shell(&mut self, ctx: &egui::Context) {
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
        let backup_interval_before = self.config.backup_interval_mins;
        let restored = self
            .backup
            .show(ctx, &self.theme, &mut self.config.backup_interval_mins);
        if self.config.backup_interval_mins != backup_interval_before {
            self.config.backup_interval_mins = self.config.backup_interval_mins.min(719);
            self.config.save();
            self.last_backup = now_secs();
            ctx.request_repaint();
        }
        if let Some(req) = restored {
            self.apply_backup_restore(ctx, req);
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
                    ui.label("特色：本地版本备份恢复、命令面板、全文搜索、双向链接、写作统计");
                    ui.label(RichText::new("本作品为从零实现的独立 Markdown 编辑器").small());
                });
        }

        let outline_mode_before = self.config.outline_mode;
        let (settings_changed, settings_reset) =
            self.settings.show(ctx, &self.theme, &mut self.config);
        if settings_reset {
            self.config = Config::default();
            self.apply_config(ctx);
            self.apply_outline_mode(super::lifecycle::OutlineScene::Settings);
            self.config.save();
        } else if settings_changed {
            self.apply_config(ctx);
            // 仅在外观页切换了「导航窗格」三态时即时同步左侧侧栏，
            // 其它设置改动不打扰用户当前手动展开的侧栏状态。
            if self.config.outline_mode != outline_mode_before {
                self.apply_outline_mode(super::lifecycle::OutlineScene::Settings);
            }
            self.config.save();
            // 设置窗口是独立副视口：改表格样式 / 工具条等属性后，
            // 主动让主窗口重画一帧，编辑区里的真实表格立即同步新样式。
            ctx.request_repaint();
        }
    }
}
