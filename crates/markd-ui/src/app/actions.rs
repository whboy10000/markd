//! 命令执行、快捷键与拖放文件处理。

use super::*;

/// 会直接改写文档内容的命令：阅读视图下统一拦截，非编辑命令（保存/查找/复制等）不受影响。
fn command_edits_document(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::Undo
            | Command::Redo
            | Command::Paragraph
            | Command::H1
            | Command::H2
            | Command::H3
            | Command::H4
            | Command::H5
            | Command::H6
            | Command::Bold
            | Command::Italic
            | Command::Strike
            | Command::Underline
            | Command::Highlight
            | Command::FontColor
            | Command::Comment
            | Command::Code
            | Command::LineBreak
            | Command::CodeBlock
            | Command::CodeGroup
            | Command::Link
            | Command::Anchor
            | Command::Bookmark
            | Command::Image
            | Command::CloudImage
            | Command::Video
            | Command::Attachment
            | Command::UploadImages
            | Command::SlimImages
            | Command::ToggleInlineImages
            | Command::ClearFormat
            | Command::Quote
            | Command::Bullet
            | Command::Ordered
            | Command::Task
            | Command::Rule
            | Command::NoteBox
            | Command::TipBox
            | Command::ImportantBox
            | Command::CautionBox
            | Command::WarningBox
            | Command::Table
            | Command::Math
            | Command::InlineMath
            | Command::Mermaid
            | Command::Flowchart
            | Command::ArchitectureDiagram
            | Command::MindMap
            | Command::GitGraph
            | Command::Toc
            | Command::Footnote
            | Command::FrontMatter
    )
}

impl MarkdApp {
    /// 「打开 Markdown 文件」对话框的起始目录：优先上次选文件所在目录，
    /// 其次是命令面板/工作区路径，最后回落到当前工作区根目录。
    pub(super) fn open_dialog_start_dir(&self) -> Option<PathBuf> {
        if let Some(dir) = self.config.last_open_dir_path() {
            return Some(dir);
        }
        let palette = self.palette.dir.trim();
        if !palette.is_empty() {
            let p = PathBuf::from(palette);
            if p.is_dir() {
                return Some(p);
            }
        }
        self.root.clone().filter(|p| p.is_dir())
    }

    /// 打开对话框选中文件后记住其所在目录并立即落盘，下次打开直接从这里开始。
    pub(super) fn remember_open_dialog_file(&mut self, path: &Path) {
        if self.config.remember_open_dir(path) {
            self.config.save();
        }
    }

    /// 五种提示框共用同一插入口径：标记行 + 一条空正文行，光标停在 `> ` 后。
    fn insert_callout(&mut self, kind: crate::ast::CalloutKind) {
        if self.readonly_blocks_edit() {
            return;
        }
        let template = format!("> {}\n> ", kind.marker());
        editor::insert_template(&mut self.doc, &mut self.editor, &template);
    }

    /// 弹窗插入：把自定义标题（首行 `**标题**`）与正文写进提示块，并在后面补一个
    /// 空段落保持块间留白；光标留在提示框正文末尾，插入后可直接继续输入。
    pub(super) fn insert_custom_callout(
        &mut self,
        kind: crate::ast::CalloutKind,
        title: &str,
        body: &str,
    ) {
        if self.readonly_blocks_edit() {
            return;
        }
        let title = title.replace(['\n', '\r'], " ").trim().to_string();
        let mut md = format!("> {}\n> **{}**", kind.marker(), title);
        let lines: Vec<&str> = body.lines().collect();
        if !lines.is_empty() {
            md.push('\n');
            md.push_str(
                &lines
                    .iter()
                    .map(|l| format!("> {l}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        }
        let insert_at = self.editor.active;
        editor::insert_rendered_block(&mut self.doc, &mut self.editor, &md);
        // 弹窗插入后把焦点收回提示框正文末尾（`insert_rendered_block` 默认把光标
        // 放到尾部空段落）。提示框编辑缓冲隐藏了 `> [!KIND]` 头部与每行 `> ` 前缀，
        // 光标位置要按可编辑缓冲的长度算，才能落在正文最后、继续打字时接在正文后。
        let callout_idx = insert_at + 1;
        if let Some(block) = self.doc.blocks.get(callout_idx)
            && matches!(block, crate::ast::Block::Div { tag, .. } if crate::ast::callout_kind(tag).is_some())
        {
            let cursor = editor::block_buffer(block).chars().count();
            self.editor.active = callout_idx;
            self.editor.focus_req = Some(callout_idx);
            self.editor.caret_req = Some((callout_idx, cursor));
            self.editor.scroll_req = Some(callout_idx);
            self.editor.scroll_top = false;
            self.editor.last_cursor = cursor;
            self.editor.sel = None;
            self.editor.last_sel = None;
        }
        self.on_changed();
    }

    /// 选一张本地图片，按指定模式落文档：本地图片写本地路径，云端图片上传后写公网 URL。
    fn pick_image(&mut self, ctx: &egui::Context, mode: crate::workspace::ImageInsertMode) {
        let base = crate::image_insert::doc_dir(self.doc.path.as_deref());
        let mut dialog = rfd::FileDialog::new()
            .set_title("插入图片")
            .add_filter("图片", &["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"]);
        if base.is_dir() {
            dialog = dialog.set_directory(&base);
        }
        if let Some(p) = dialog.pick_file() {
            self.insert_image_path_with_mode(&p, ctx, mode);
        }
    }

    /// 表格齿轮设置里的「导出 CSV」：把当前表格（含表头）导出成本地 CSV 文件。
    pub(super) fn export_table_csv(&mut self, idx: usize, ctx: &egui::Context) {
        let grid = match self.editor.table_draft.as_ref() {
            Some((b, grid, _)) if *b == idx => editor::table_draft_plain_grid(grid),
            _ => match self
                .doc
                .blocks
                .get(idx)
                .and_then(editor::table_block_plain_grid)
            {
                Some(g) => g,
                None => {
                    self.notify(ctx, "当前块不是表格，无法导出 CSV".to_string());
                    return;
                }
            },
        };
        let default_name = self
            .doc
            .path
            .as_deref()
            .and_then(|p| p.file_stem())
            .map(|s| format!("{}.csv", s.to_string_lossy()))
            .unwrap_or_else(|| "表格.csv".to_string());
        let mut dialog = rfd::FileDialog::new()
            .set_title("导出 CSV")
            .add_filter("CSV 文件", &["csv"])
            .set_file_name(&default_name);
        if let Some(dir) = self.doc.path.as_deref().and_then(|p| p.parent())
            && dir.is_dir()
        {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = dialog.save_file() else {
            return;
        };
        let mut content = String::from("\u{feff}"); // BOM：Excel 直接打开中文不乱码
        content.push_str(&editor::table_to_csv(&grid));
        content.push('\n');
        match std::fs::write(&path, content) {
            Ok(()) => self.notify(ctx, format!("已导出 CSV：{}", path.display())),
            Err(e) => self.notify(ctx, format!("导出 CSV 失败：{e}")),
        }
    }

    /// 表格齿轮设置里的「导入 CSV」：选本地 CSV 文件解析并替换当前表格。
    pub(super) fn import_table_csv(&mut self, idx: usize, ctx: &egui::Context) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("导入 CSV")
            .add_filter("CSV / TSV 文件", &["csv", "tsv", "txt"]);
        if let Some(dir) = self.doc.path.as_deref().and_then(|p| p.parent())
            && dir.is_dir()
        {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = dialog.pick_file() else {
            return;
        };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.notify(ctx, format!("读取 CSV 失败：{e}"));
                return;
            }
        };
        let text = String::from_utf8_lossy(&bytes);
        let sep_tsv = path
            .extension()
            .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("tsv"));
        let src = if sep_tsv {
            editor::tsv_to_markdown_table(&text)
        } else {
            editor::csv_to_markdown_table(&text)
        };
        let Some(src) = src else {
            self.notify(ctx, "CSV 文件为空或没有可用数据".to_string());
            return;
        };
        if !matches!(
            self.doc.blocks.get(idx),
            Some(crate::ast::Block::Table { .. })
        ) {
            self.notify(ctx, "目标位置不是表格，无法导入 CSV".to_string());
            return;
        }
        self.doc.record();
        self.doc.edit_block(idx, &src);
        // 重建活动表格草稿并聚焦表头首格；也顺便把活动块切到这张表。
        self.editor.active = idx;
        self.editor.table_draft = None;
        self.editor.table_draft_dirty = false;
        self.editor.table_text_sel = None;
        self.editor.table_focus = Some((0, 0));
        self.editor.table_focus_select_all = true;
        self.editor.table_focus_range = None;
        self.editor.table_focus_caret = None;
        self.editor.table_cell = Some((idx, 0, 0, 0));
        self.on_changed();
        self.notify(ctx, format!("已从 CSV 导入表格：{}", path.display()));
    }

    /// 当前处在哪一种视图模式：源码 / 专注 / 打字机 / 阅读互斥，全关即即时渲染。
    pub(super) fn current_view_mode(&self) -> ViewMode {
        if self.config.source_mode {
            ViewMode::Source
        } else if self.config.focus_mode {
            ViewMode::Focus
        } else if self.config.typewriter {
            ViewMode::Typewriter
        } else if self.config.reading_view {
            ViewMode::Reading
        } else {
            ViewMode::Render
        }
    }

    /// 阅读视图为只读：拦住会改文档的操作并给出状态提示。
    pub(super) fn readonly_blocks_edit(&mut self) -> bool {
        if self.config.reading_view {
            self.status = "阅读视图为只读模式，退出阅读视图后可编辑".to_string();
            true
        } else if self.acp.is_streaming() {
            self.status = "AI 正在写入文档，请稍候或点击「停止写入」".to_string();
            true
        } else {
            false
        }
    }

    /// 直接切到某个视图模式（工具条的五种视图按钮用）。
    /// 与菜单/状态栏的 Toggle 命令不同：点当前已激活的视图不会把它关掉。
    pub(super) fn set_view_mode(&mut self, mode: ViewMode) {
        let (source, focus, typewriter, reading) = match mode {
            ViewMode::Render => (false, false, false, false),
            ViewMode::Source => (true, false, false, false),
            ViewMode::Focus => (false, true, false, false),
            ViewMode::Typewriter => (false, false, true, false),
            ViewMode::Reading => (false, false, false, true),
        };
        let was_reading = self.config.reading_view;
        let changed = self.config.source_mode != source
            || self.config.focus_mode != focus
            || self.config.typewriter != typewriter
            || was_reading != reading;
        self.config.source_mode = source;
        self.config.focus_mode = focus;
        self.config.typewriter = typewriter;
        self.config.reading_view = reading;
        if changed {
            self.config.save();
            self.status = format!("已切换到{}", mode.label());
            if reading {
                // 进入阅读视图：收掉所有编辑态的焦点、选区与悬浮编辑菜单，
                // 避免下一帧还有残留的编辑控件/弹层能改文档。
                self.editor.context_menu = None;
                self.editor.context_menu_block = None;
                self.editor.table_focus = None;
                self.editor.table_cell = None;
                self.editor.cross_sel = None;
                self.editor.sel = None;
                self.editor.last_sel = None;
                self.editor.table_sel = None;
                self.editor.table_text_sel = None;
                self.editor.focus_req = None;
                self.image_ctx_menu = None;
                self.table_ctx_menu = None;
                self.bookmark_ctx_menu = None;
                self.toc_ctx_menu = None;
                self.list_picker.open = false;
                self.font_color_dialog.open = false;
                self.highlight_dialog.open = false;
            } else if was_reading {
                // 退出阅读视图：把焦点还给编辑区，马上可以继续输入。
                let max = self.doc.blocks.len().saturating_sub(1);
                self.editor.active = self.editor.active.min(max);
                self.editor.focus_req = Some(self.editor.active);
            }
        }
    }

    /// 进入 / 退出全屏显示（WPS 式）：只发窗口全屏命令，界面外壳由 `App::ui`
    /// 按 `self.fullscreen` 隐藏；真正的窗口状态以 viewport 回报为准并双向同步。
    pub(super) fn set_fullscreen(&mut self, on: bool, ctx: &egui::Context) {
        if self.fullscreen == on {
            return;
        }
        self.fullscreen = on;
        self.fullscreen_pending = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
        self.status = if on {
            "已进入全屏显示（按 Esc 退出）".to_string()
        } else {
            "已退出全屏显示".to_string()
        };
        ctx.request_repaint();
    }

    pub(super) fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        let on = !self.fullscreen;
        self.set_fullscreen(on, ctx);
    }

    /// 把窗口后端的全屏回报同步到 `self.fullscreen`。
    /// 刚发过切换命令的那几帧，viewport 里可能还是旧值，等它追上再解除 pending，
    /// 否则命令发出的下一帧就会被旧状态翻回来。
    pub(super) fn sync_fullscreen(&mut self, ctx: &egui::Context) {
        let reported = ctx.input(|i| i.viewport().fullscreen);
        if self.fullscreen_pending {
            if reported == Some(self.fullscreen) {
                self.fullscreen_pending = false;
            }
        } else if let Some(actual) = reported
            && actual != self.fullscreen
        {
            // 用户通过系统按钮（如 macOS 绿灯 / F11 系统快捷键）进出全屏，
            // 也套用同一套隐藏外壳逻辑，避免界面停在错的形态。
            self.fullscreen = actual;
        }
    }

    pub(super) fn execute(&mut self, cmd: Command, ctx: &egui::Context) {
        // PDF 导出进度 / 缺少浏览器提示显示期间，主窗口处于阻塞态，不接受任何命令。
        if self.pdf_modal_active() || self.self_pdf_modal_active() {
            return;
        }
        if self.config.reading_view && command_edits_document(&cmd) {
            self.readonly_blocks_edit();
            return;
        }
        match cmd {
            // 直接新建，不弹窗；命名留到保存时
            Command::New => self.new_document(),
            Command::QuickOpen => self.open_quick_palette(),
            Command::CommandPalette => self.palette.open_with(PaletteMode::Commands),
            Command::OpenWorkspace => {
                self.config.show_sidebar = true;
                self.side_tab = SideTab::Files;
                self.open_workspace_settings();
                self.status = "输入工作空间文件夹路径".to_string();
            }
            Command::Save => self.save(),
            Command::SaveAs => self.save_as(),
            Command::ExportHtml => self.export_html(),
            Command::ExportWithPandoc => self.open_pandoc_export_dialog(),
            Command::ExportPdf => self.export_pdf(ctx),
            Command::Undo => {
                if self.doc.undo() {
                    self.on_changed();
                }
            }
            Command::Redo => {
                if self.doc.redo() {
                    self.on_changed();
                }
            }
            // 源码 / 专注 / 打字机三种模式互斥：打开一个会关掉另外两个；
            // 再点当前激活项则全部关闭，回到即时渲染视图。
            Command::ToggleSource => {
                let mode = if self.config.source_mode {
                    ViewMode::Render
                } else {
                    ViewMode::Source
                };
                self.set_view_mode(mode);
            }
            Command::ToggleFocus => {
                let mode = if self.config.focus_mode {
                    ViewMode::Render
                } else {
                    ViewMode::Focus
                };
                self.set_view_mode(mode);
            }
            Command::ToggleTypewriter => {
                let mode = if self.config.typewriter {
                    ViewMode::Render
                } else {
                    ViewMode::Typewriter
                };
                self.set_view_mode(mode);
            }
            Command::ToggleLineNumbers => {
                self.config.show_line_numbers = !self.config.show_line_numbers;
                self.config.save();
            }
            Command::ToggleMinimap => {
                self.config.show_minimap = !self.config.show_minimap;
                self.config.save();
                self.status = if self.config.show_minimap {
                    "文档缩略图已开启：点击或拖动右侧缩略图可快速跳转".to_string()
                } else {
                    "文档缩略图已关闭".to_string()
                };
            }
            Command::ToggleStatusbar => {
                self.config.show_statusbar = !self.config.show_statusbar;
                self.config.save();
                self.status = if self.config.show_statusbar {
                    "状态栏已显示".to_string()
                } else {
                    "状态栏已隐藏".to_string()
                };
            }
            Command::ScrollSyncOn | Command::ScrollSyncOff => {
                let on = matches!(cmd, Command::ScrollSyncOn);
                self.config.scroll_sync = on;
                self.config.save();
                self.scroll_sync_popup = None;
                self.status = if on {
                    "滚动同步：保持同步（分屏预览左右两侧一起滚动）".to_string()
                } else {
                    "滚动同步：保持不同步（分屏预览左右两侧各自滚动）".to_string()
                };
            }
            Command::ToggleSidebar => {
                let show = !self.config.show_sidebar;
                self.config.show_sidebar = show;
                if self.side_tab == SideTab::Outline {
                    self.config.show_outline = show;
                    self.persist_outline_mode_for_visibility(show);
                }
                self.config.save();
            }
            Command::ToggleOutline => self.toggle_outline(),
            Command::ToggleAutoSave => {
                self.config.auto_save = !self.config.auto_save;
                self.config.save();
            }
            Command::ToggleSidebarHeader => {
                self.config.show_sidebar_header = !self.config.show_sidebar_header;
                self.config.save();
                self.status = if self.config.show_sidebar_header {
                    "侧栏标签栏已显示".to_string()
                } else {
                    "侧栏标签栏已隐藏".to_string()
                };
            }
            Command::ToggleWorkspaceBar => {
                self.config.show_workspace_bar = !self.config.show_workspace_bar;
                self.config.save();
            }
            Command::ToggleTerminal => self.terminal.toggle(),
            Command::ToggleFullscreen => self.toggle_fullscreen(ctx),
            Command::OpenFileDialog => {
                let mut dialog = rfd::FileDialog::new()
                    .set_title("打开 Markdown 文件")
                    .add_filter("Markdown", &["md", "markdown"]);
                if let Some(d) = self.open_dialog_start_dir() {
                    dialog = dialog.set_directory(d);
                }
                if let Some(p) = dialog.pick_file() {
                    self.remember_open_dialog_file(&p);
                    self.open_file(p);
                }
            }
            Command::ThemeNext => self.next_theme(),
            Command::Paragraph => editor::make_paragraph(&mut self.doc, &mut self.editor),
            Command::H1 => editor::apply_prefix(&mut self.doc, &mut self.editor, "# "),
            Command::H2 => editor::apply_prefix(&mut self.doc, &mut self.editor, "## "),
            Command::H3 => editor::apply_prefix(&mut self.doc, &mut self.editor, "### "),
            Command::H4 => editor::apply_prefix(&mut self.doc, &mut self.editor, "#### "),
            Command::H5 => editor::apply_prefix(&mut self.doc, &mut self.editor, "##### "),
            Command::H6 => editor::apply_prefix(&mut self.doc, &mut self.editor, "###### "),
            // 加粗用标准 Markdown 的 **：即时渲染态由 inline_job 隐藏标记、显示粗体，
            // 源码态则原样显示 **加粗的部分**（WYSIWYG 与源码两态一致）。
            Command::Bold => editor::wrap(&mut self.doc, &mut self.editor, "**", "**", true),
            Command::Italic => editor::wrap(&mut self.doc, &mut self.editor, "<em>", "</em>", true),
            Command::Strike => editor::wrap(&mut self.doc, &mut self.editor, "~~", "~~", true),
            Command::Underline => {
                // 按设置里的下划线颜色写出 `<u style="text-decoration-color:…">`。
                let color = self.config.underline_color_hex();
                editor::wrap_underline(&mut self.doc, &mut self.editor, &color, true);
            }
            Command::Highlight => self.apply_default_highlight(),
            Command::FontColor => self.open_font_color_dialog(),
            Command::Comment => self.open_comment_manager(),
            Command::Code => self.inline_code_command(ctx),
            // 换行按钮：段落插真实换行（编辑态立刻断行），其余块插 `<br>` 标签。
            // 表格走单元格草稿，普通块直接改块源码；两种写法导出 HTML 都是 `<br/>`。
            Command::LineBreak => {
                if editor::insert_line_break(&mut self.doc, &mut self.editor) {
                    self.on_changed();
                } else {
                    self.status =
                        "换行要插在有文字的地方：先点进段落、列表或表格单元格".to_string();
                }
            }
            Command::Link => self.open_link_dialog(),
            Command::Anchor => self.open_anchor_dialog(),
            Command::Bookmark => {
                if let Some(id) = editor::insert_bookmark(&mut self.doc, &mut self.editor) {
                    self.on_changed();
                    crate::render::trigger_bookmark_flash(ctx, &id);
                    self.bookmark_dialog.selected = Some(id);
                    // 状态栏已不再常驻显示，成功也要有看得见的轻提示，否则用户会以为没反应。
                    self.notify(ctx, "已插入书签".to_string());
                } else {
                    self.notify(
                        ctx,
                        "书签要插在文字段落里：先点进段落、标题或列表".to_string(),
                    );
                }
            }
            // 工具条「图片 → 本地图片」：明确写本地路径，不上传。
            Command::Image => self.pick_image(ctx, crate::workspace::ImageInsertMode::Local),
            // 工具条「图片 → 云端图片」：选本地图片后上传到图床，文档写公网 URL。
            Command::CloudImage => self.pick_image(ctx, crate::workspace::ImageInsertMode::Cloud),
            // 视频链接要先认得出是 B 站才插，所以走弹窗而不是直接插模板。
            Command::Video => self.open_video_dialog(),
            // 附件同理：要么选本地文件、要么粘远程链接，都要先确认才落文档。
            Command::Attachment => self.open_attachment_dialog(),
            Command::UploadImages => self.upload_local_images(ctx),
            Command::SlimImages => self.slim_local_images(ctx),
            Command::ToggleInlineImages => self.toggle_all_images_inline(ctx),
            Command::CheckImageLinks => self.check_image_links_now(ctx),
            Command::ClearFormat => {
                // 与工具条橡皮擦同一动作：当前块去掉块级/行内标记变回普通段落。
                if editor::clear_format(&mut self.doc, &mut self.editor) {
                    self.on_changed();
                    self.status = "已清除格式".to_string();
                } else {
                    self.status = "这一块不是文本段落，没有可清除的格式".to_string();
                }
            }
            Command::Quote => editor::apply_prefix(&mut self.doc, &mut self.editor, "> "),
            Command::CodeBlock => editor::insert_code_block(&mut self.doc, &mut self.editor),
            Command::CodeGroup => editor::insert_code_group(&mut self.doc, &mut self.editor),
            Command::Bullet => editor::apply_prefix(&mut self.doc, &mut self.editor, "- "),
            Command::Ordered => editor::apply_prefix(&mut self.doc, &mut self.editor, "1. "),
            // 任务列表：把当前块/选中文字转成任务项（保留正文、不新增块），
            // 与标题/列表按钮一致走 apply_prefix；这样回车继承逻辑才能衔接。
            Command::Task => editor::apply_prefix(&mut self.doc, &mut self.editor, "- [ ] "),
            Command::Rule => editor::insert_template(&mut self.doc, &mut self.editor, "---"),
            // 光标落在 `> ` 之后，直接打字就是框内正文；失焦后渲染成对应语义色。
            Command::NoteBox => self.insert_callout(crate::ast::CalloutKind::Note),
            Command::TipBox => self.insert_callout(crate::ast::CalloutKind::Tip),
            Command::ImportantBox => self.insert_callout(crate::ast::CalloutKind::Important),
            Command::CautionBox => self.insert_callout(crate::ast::CalloutKind::Caution),
            Command::WarningBox => self.insert_callout(crate::ast::CalloutKind::Warning),
            // 和 Typora 一样：先问几行几列，再插入
            Command::Table => self.open_table_dialog(),
            // 公式模板统一由 `markd-core-math` crate 提供，高级选项卡 / 右键菜单 / 快捷键共用。
            Command::Math => {
                self.formula_studio
                    .open(super::formula_studio::StudioKind::Block);
            }
            Command::InlineMath => {
                self.formula_studio
                    .open(super::formula_studio::StudioKind::Inline);
            }
            // 原生菜单的「插入流程图 / Mermaid 图」复用下拉里的标准模板，
            // 两处入口插入的示例保持一致。
            Command::Flowchart => editor::insert_template(
                &mut self.doc,
                &mut self.editor,
                crate::mermaid::template_or_default("流程图"),
            ),
            // 插入选项卡的「架构图」按钮：先打开独立窗口外壳，功能后续再接。
            Command::ArchitectureDiagram => self.open_architecture_dialog(),
            Command::Mermaid => editor::insert_template(
                &mut self.doc,
                &mut self.editor,
                crate::mermaid::template_or_default("饼图"),
            ),
            // 思维导图不是固定模板：打开大纲 + 实时预览的专用弹窗，确认后才写围栏。
            Command::MindMap => self.open_mindmap_dialog(),
            // Git 图与思维导图同款：打开独立编辑弹窗，确认后才写围栏。
            Command::GitGraph => self.open_git_graph_dialog(),
            Command::Toc => {
                // 对齐参考页 toc()：至少两个标题才生成目录，目录只收录 1–2 级标题。
                let headings = self.doc.outline().iter().filter(|it| it.level <= 2).count();
                if headings < 2 {
                    self.notify(ctx, "至少需要两个标题才能生成目录".to_string());
                } else {
                    // 用「插在下方 + 空段落」：光标落到目录下方的空段落里，
                    // 目录块保持渲染态，插入后立刻能看到与参考页一致的卡片。
                    editor::insert_rendered_block(&mut self.doc, &mut self.editor, "[TOC]");
                    self.notify(ctx, "目录".to_string());
                }
            }
            Command::Footnote => {
                editor::insert_template(&mut self.doc, &mut self.editor, "[^1]: 脚注内容")
            }
            // 元数据按钮：像参考页一样先打开「编辑文档元数据」弹窗，确认后再写回文档开头。
            Command::FrontMatter => self.open_yfm_modal(ctx),
            Command::Snapshot => {
                self.backup.open_for_doc(&self.doc);
            }
            Command::Search => self.search.open = true,
            Command::Find => self.find.open_for(false),
            Command::Graph => {
                self.spawn_link_graph(ctx);
                self.graph.open = true;
            }
            Command::Stats => self.stats.open = true,
            Command::Shortcuts => self.settings.open_shortcuts(ctx),
            Command::Settings => self.settings.open(ctx),
            Command::CloudOpenPage => self.open_cloud_page(ctx),
            Command::CloudSyncNow => {
                self.cloud.sync_now();
                self.pending_notice = Some("正在同步云盘…".into());
            }
            Command::CloudSaveVersion => {
                let Some(path) = self.doc.path.clone() else {
                    self.pending_notice = Some("当前文档还没有保存路径，先保存到云盘目录".into());
                    return;
                };
                if self.cloud.cloud_file_of_path(&path).is_some() {
                    self.save();
                    self.cloud.sync_now();
                } else {
                    self.pending_notice = Some("当前文档不在云盘目录中".into());
                }
            }
            Command::CloudShowVersions => self.open_cloud_page(ctx),
            Command::About => self.about = true,
            Command::Minimize => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            Command::ToggleMaximize => {
                let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
            }
            Command::Quit => {
                // 终端聚焦时不退出应用：在终端里跑交互式程序（opencode / vim / top…）
                // 时，Cmd+Q 或 TUI 自己的退出键本意是退出那个程序，不是关掉 Markd。
                // 用户要真正退出应用，用窗口红绿灯 / 标题栏关闭按钮（走 close_requested）。
                if self.terminal.has_focus() {
                    self.status = "终端有焦点：Cmd+Q 不退出应用（用窗口红绿灯退出）".into();
                    return;
                }
                // 不再静默保存：由 close_requested 的统一拦截决定要不要弹确认框。
                self.config.save();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Command::OpenFile(p) => self.open_file(p),
        }
        self.on_changed();
    }

    /// 把这一档撤销/重做按键从本帧输入里抹掉。
    ///
    /// 活动块（以及表格单元格、源码模式）的 `TextEdit` 内部各自带一份 egui 的
    /// `Undoer`。文档级撤销刚把文字恢复回来，它紧跟着又按自己那份**已经过期**的
    /// 快照撤一次，缓冲区被改回旧文本，再由本帧的写回逻辑覆盖掉文档——现象正是
    /// 「按了 Ctrl+Z 什么也不动」。撤销历史只认 `Document` 那一份，所以这档按键
    /// 不许再往下传。
    ///
    /// 只在焦点确实落在编辑区时拦：查找条、命令面板、各类对话框都是 `Window`
    /// （悬浮层），里面的输入框保留它们自己的撤销。
    fn take_undo_key(&self, ctx: &egui::Context, key: egui::Key) {
        if self.home {
            return;
        }
        let Some(focused) = ctx.memory(|m| m.focused()) else {
            return;
        };
        let in_doc = ctx
            .read_response(focused)
            .is_some_and(|r| r.layer_id.order == egui::Order::Background);
        if !in_doc {
            return;
        }
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::Key {
                        key: k,
                        pressed: true,
                        ..
                    } if *k == key
                )
            });
        });
    }

    /// 快捷键尽量与 Typora 保持一致，方便无损切换。
    /// 开始选项卡「导航窗格」按钮与 Cmd/Ctrl+Shift+N 共用：点一下展开大纲侧栏，
    /// 再点收起（与工具条点击走同一套 `sidebar_click` 逻辑）。
    pub(super) fn toggle_nav_pane(&mut self) {
        let (show, tab, show_outline) =
            sidebar_click(self.config.show_sidebar, self.side_tab, SideTab::Outline);
        self.config.show_sidebar = show;
        self.side_tab = tab;
        self.config.show_outline = show_outline;
        self.persist_outline_mode_for_visibility(show);
        self.config.save();
    }

    /// 开始选项卡「折叠正文 / 展开正文」按钮与 Cmd/Ctrl+Shift+T 共用：
    /// 整篇只显示标题 / 恢复全部正文（不改文档源码）。
    pub(super) fn toggle_body_fold_global(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        self.editor.body_fold.toggle_global(&self.doc.blocks, now);
        self.editor.cross_sel = None;
        self.editor.table_sel = None;
        ctx.request_repaint();
    }

    pub(super) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        // PDF 导出进度 / 缺少浏览器提示显示期间，所有快捷键让位给阻塞弹窗。
        if self.pdf_modal_active() || self.self_pdf_modal_active() {
            return;
        }
        // 自研 PDF 设置弹窗打开时：快捷键让位给弹窗输入框，仅补上复制/剪切/粘贴。
        if self.self_pdf.dialog_open() {
            formula_studio_clipboard_shortcuts(ctx);
            return;
        }
        // 超链接轻弹窗打开时：输入框自己接收键盘，其余快捷键全部让位，
        // 避免在地址/文字框里敲字触发正文格式或改写主编辑区。
        if self.link_dialog.open {
            formula_studio_clipboard_shortcuts(ctx);
            return;
        }
        // 插入表格光标轻弹窗打开时：键盘交给弹窗（标题输入 / Enter / Esc），
        // 其余快捷键全部让位，避免在背后改文档。
        if self.table_dialog {
            formula_studio_clipboard_shortcuts(ctx);
            return;
        }
        // 行内代码样式轻弹窗打开时：拦下按键交给弹窗（Esc / Enter / 方向键），
        // 其余快捷键与文本事件全部屏蔽，避免在弹窗背后改动文档。
        if self.inline_code_popup.is_active() {
            self.inline_code_early_keys(ctx);
            return;
        }
        // 公式工作室弹窗打开时，键盘输入全部交给弹窗里的输入框 / Esc / Enter。
        // 注意：主窗口关闭了 eframe 的 `clipboard_shortcuts`（见 main.rs），系统不会
        // 自动把 ⌘/Ctrl+C/X/V 变成 `Event::Copy/Cut/Paste`；这里必须单独补上，
        // 否则弹窗里的 TextEdit 收不到剪贴板虚拟事件，复制/粘贴/剪切全部失效。
        if self.formula_studio.is_open() {
            formula_studio_clipboard_shortcuts(ctx);
            return;
        }
        // 公式识别弹窗打开时，快捷键（Ctrl/Cmd+V、Esc 等）全部交给弹窗处理。
        if self.formula_ocr.is_open() {
            return;
        }
        // MarkdAI 模型配置弹窗打开时：键盘交给弹窗里的输入框（API 地址 / 模型 / API Key 等），
        // 其它快捷键全部让位。与其它弹窗一样必须补上剪贴板标准化：主窗口关闭了 eframe 的
        // `clipboard_shortcuts`（见 main.rs），不补的话弹窗里的 TextEdit 收不到
        // ⌘/Ctrl+C/X/V，复制粘贴剪切全部失效。
        if self.markd_ai_settings_draft.is_some() {
            formula_studio_clipboard_shortcuts(ctx);
            return;
        }
        let mac = cfg!(target_os = "macos");
        let (cmd, shift, alt, ctrl) = ctx.input(|i| {
            (
                i.modifiers.command,
                i.modifiers.shift,
                i.modifiers.alt,
                i.modifiers.ctrl,
            )
        });
        let key = |k: egui::Key| ctx.input(|i| i.key_pressed(k));
        // 全屏显示时 Esc 先退出全屏（WPS / 浏览器同款）；F11 切换全屏。
        if key(egui::Key::Escape) && self.fullscreen {
            self.set_fullscreen(false, ctx);
            return;
        }
        if key(egui::Key::F11) {
            self.execute(Command::ToggleFullscreen, ctx);
            return;
        }
        // 个人中心 / MarkdAI 是内置页面而不是文档编辑区：除全屏外不放行任何编辑类快捷键，
        // 避免对占位空文档执行保存 / 格式化 / 撤销等操作。
        if self.profile_page_active() || self.markd_ai_page_active() {
            return;
        }
        // 智能体自动补全的幽灵文字：Tab 接受（一步撤销写入）、Esc 取消。
        // 必须在编辑器处理输入前消费这两个按键，避免 Tab 被当缩进 / 焦点切换、
        // Esc 被其它浮层关掉。
        let block_ghost_visible = self.editor.editor_focused
            && self.editor.ghost_completion.as_ref().is_some_and(|g| {
                !g.text.is_empty()
                    && g.doc_rev == self.doc.rev
                    && g.block == self.editor.active
                    && g.cursor == self.editor.last_cursor
            });
        let table_ghost_visible = self.editor.table_keyboard_focus
            && self
                .editor
                .table_ghost_completion
                .as_ref()
                .is_some_and(|g| {
                    !g.text.is_empty()
                        && g.doc_rev == self.doc.rev
                        && g.block == self.editor.active
                        && self.editor.table_cell == Some((g.block, g.row, g.col, g.cursor))
                        && !self.editor.table_text_sel.is_some_and(|(b, r, c, a, z)| {
                            (b, r, c) == (g.block, g.row, g.col) && a != z
                        })
                });
        let ghost_visible = !self.home
            && !self.terminal.has_focus()
            && (block_ghost_visible || table_ghost_visible);
        if ghost_visible {
            if key(egui::Key::Escape) {
                ctx.input_mut(|i| {
                    i.events.retain(|e| {
                        !matches!(
                            e,
                            egui::Event::Key {
                                key: egui::Key::Escape,
                                pressed: true,
                                ..
                            }
                        )
                    });
                });
                let now = ctx.input(|i| i.time);
                self.completion.on_dismissed(now, &mut self.editor);
                ctx.request_repaint();
                return;
            }
            if key(egui::Key::Tab) && !ctrl && !alt && !shift && !cmd {
                ctx.input_mut(|i| {
                    i.events.retain(|e| {
                        !matches!(
                            e,
                            egui::Event::Key {
                                key: egui::Key::Tab,
                                pressed: true,
                                ..
                            }
                        )
                    });
                });
                if editor::accept_ghost_completion(&mut self.doc, &mut self.editor) {
                    let now = ctx.input(|i| i.time);
                    self.completion.on_accepted(now, &self.doc, &self.editor);
                    self.on_changed();
                    self.status = "已接受智能体补全".to_string();
                    ctx.request_repaint();
                }
                return;
            }
        }
        #[cfg(test)]
        eprintln!(
            "[shortcuts] cmd={cmd} ctrl={ctrl} alt={alt} shift={shift} C_pressed={} terminal_focus={}",
            key(egui::Key::C),
            self.terminal.has_focus()
        );

        // ---- 剪贴板快捷键标准化 ----
        // 主窗口关闭了 eframe 的 `clipboard_shortcuts`（见 main.rs）：egui-winit 默认会把
        // Cmd/Ctrl+C/X/V 提前转成 Event::Copy/Cut/Paste；但剪贴板里只有 file URL
        // （Finder / 桌面复制图片文件）时它两路都读不到，会把这次 ⌘V 直接吞掉，
        // 应用层收不到任何事件。现在把原始按键统一还原成虚拟事件；粘贴键在这里
        // 先尝试读图片，不是图片再读文本补发 Event::Paste，行为与原生完全一致。
        let (mut key_copy, mut key_cut, mut key_paste) = (false, false, false);
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.command_only() => match key {
                    egui::Key::C => {
                        key_copy = true;
                        false
                    }
                    egui::Key::X => {
                        key_cut = true;
                        false
                    }
                    egui::Key::V => {
                        key_paste = true;
                        false
                    }
                    _ => true,
                },
                _ => true,
            });
            if key_copy {
                i.events.push(egui::Event::Copy);
            }
            if key_cut {
                i.events.push(egui::Event::Cut);
            }
        });
        let mut paste_key_handled = false;
        if key_paste {
            paste_key_handled = true;
            // 主编辑区（非弹窗 / 非终端 / 非首页）优先按图片处理：找到图片就直接插入，
            // 后台异步把副本写进文档旁的 images/ 目录。
            if !self.image_dialog.open && !self.terminal.has_focus() && !self.home {
                if let Some(img) = super::dialogs::image_insert::read_clipboard_color_image() {
                    self.insert_clipboard_image_async(&img, ctx);
                    return;
                }
            }
            // 不是图片：按文本粘贴补发 Event::Paste（弹窗输入框、终端、首页都照常工作）。
            if let Some(text) = super::dialogs::image_insert::read_clipboard_text_for_paste() {
                let text = text.replace("\r\n", "\n");
                if !text.is_empty() {
                    ctx.input_mut(|i| i.events.push(egui::Event::Paste(text)));
                }
            }
        }

        // ---- 剪贴板图片 ----
        // 在桌面 / 浏览器复制一张图片后回到编辑器直接 Ctrl/Cmd+V：
        // - winit 可能只发 `Event::PasteImage`；
        // - 更多时候只发 `Event::Paste(文本)`（剪贴板同时带文件路径/HTML），
        //   或只留下 Cmd/Ctrl+V 按键事件，根本走不到图片分支。
        // 所以这里在粘贴事件或 Cmd/Ctrl+V 按下时主动读一次系统剪贴板图片：
        // 找到就把图片引用插入文档，并交给后台线程把副本写进 `images/`。
        // 弹窗打开时粘贴图片交给弹窗的「截图粘贴」页预览，不越过弹窗插进文档；
        // 终端或首页同理不拦截。
        if !paste_key_handled && !self.image_dialog.open && !self.terminal.has_focus() && !self.home
        {
            let (event_image, has_paste_or_v) = ctx.input(|i| {
                let event_image = i.events.iter().find_map(|e| match e {
                    egui::Event::PasteImage(img) => Some(img.as_ref().clone()),
                    _ => None,
                });
                let has_paste = i
                    .events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Paste(_) | egui::Event::PasteImage(_)));
                let has_v = i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key {
                            key: egui::Key::V,
                            pressed: true,
                            modifiers,
                            ..
                        } if modifiers.command || modifiers.ctrl
                    )
                });
                (event_image, has_paste || has_v)
            });
            if event_image.is_some() || has_paste_or_v {
                let img =
                    event_image.or_else(super::dialogs::image_insert::read_clipboard_color_image);
                if let Some(img) = img {
                    // 消费文本粘贴 / 按键，避免编辑器再把剪贴板文字粘进正文。
                    super::dialogs::image_insert::consume_paste_events(ctx);
                    self.insert_clipboard_image_async(&img, ctx);
                    return;
                }
            }
        }

        // ---- 跨块选区的复制 / 剪切 ----
        // egui-winit 会把 Cmd/Ctrl+C、Cmd/Ctrl+X 直接转成虚拟事件
        // `Event::Copy` / `Event::Cut`，不再产生 Key 事件——只按 Key 判断
        // 永远收不到（这正是之前拖选后复制/剪切没反应的原因）。
        // 终端有焦点时让给终端（它有自己的一套复制粘贴）。
        if !self.terminal.has_focus() {
            let (copy, cut) = ctx.input(|i| {
                (
                    i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
                    i.events.iter().any(|e| matches!(e, egui::Event::Cut)),
                )
            });
            if copy && self.copy_cross_sel(ctx) {
                return;
            }
            if cut && self.cut_cross_sel(ctx) {
                return;
            }
            // 没有跨块选区时，活动块内的文本选区也走带格式复制/剪切。
            // 成功后会从输入里移除对应 Event，阻止 TextEdit 用纯文本覆盖剪贴板。
            if copy && self.copy_single_sel_rich(ctx) {
                return;
            }
            if cut && self.cut_single_sel_rich(ctx) {
                return;
            }
        }

        // ---- 无修饰键：Typora 的 F8 专注 / F9 打字机 / F1 快捷键速查 ----
        if key(egui::Key::F8) {
            self.execute(Command::ToggleFocus, ctx);
            return;
        }
        if key(egui::Key::F9) {
            self.execute(Command::ToggleTypewriter, ctx);
            return;
        }
        if key(egui::Key::F1) {
            self.execute(Command::Shortcuts, ctx);
            return;
        }
        // Typora: Ctrl+Shift+` 删除线（macOS 上 Ctrl 与 Cmd 是分开的）
        if mac && ctrl && shift && key(egui::Key::Backtick) {
            self.execute(Command::Strike, ctx);
            return;
        }
        // macOS 上 Ctrl 与 Cmd 是分开的两个键，用户习惯按 Ctrl+S，这里额外认一下。
        if mac && ctrl && !shift && key(egui::Key::S) {
            self.execute(Command::Save, ctx);
            return;
        }
        // Ctrl+C / Ctrl+X 也认（与 Ctrl+S 同理）。终端有焦点时不抢：
        // Ctrl+C 在终端里是「中断正在运行的程序」，抢走会打断命令。
        if mac && ctrl && !shift && !alt && !self.terminal.has_focus() {
            if key(egui::Key::C) && self.copy_cross_sel(ctx) {
                return;
            }
            if key(egui::Key::X) && self.cut_cross_sel(ctx) {
                return;
            }
        }
        // 文档内查找 / 替换：Ctrl+F、Ctrl+H（macOS 上 Cmd+H 是系统「隐藏」，只能用 Ctrl+H）。
        if mac && ctrl && !shift && !alt && key(egui::Key::F) {
            self.find.open_for(false);
            return;
        }
        if mac && ctrl && !shift && !alt && key(egui::Key::H) {
            self.find.open_for(true);
            return;
        }

        if !cmd {
            return;
        }
        // Cmd/Ctrl+J 始终用于显隐终端；终端获得焦点后其余快捷键交给 PTY，
        // 避免 Ctrl+P / Ctrl+B 之类的按键被应用抢走而打断交互式命令输入。
        if key(egui::Key::J) {
            self.execute(Command::ToggleTerminal, ctx);
            return;
        }
        if self.terminal.has_focus() {
            return;
        }

        // ---- 导航窗格 / 折叠正文（与开始选项卡第 1 组两个按钮同动作） ----
        if shift && !alt && key(egui::Key::N) {
            self.toggle_nav_pane();
            return;
        }
        if shift && !alt && key(egui::Key::T) {
            self.toggle_body_fold_global(ctx);
            return;
        }

        // ---- Typora 的 Command+Option 组合 ----
        if alt {
            if key(egui::Key::Q) {
                self.execute(Command::Quote, ctx);
            } else if key(egui::Key::C) {
                self.execute(Command::CodeBlock, ctx);
            } else if key(egui::Key::B) {
                self.execute(Command::Math, ctx);
            } else if key(egui::Key::T) {
                self.execute(Command::Table, ctx);
            } else if key(egui::Key::O) {
                self.execute(Command::Ordered, ctx);
            } else if key(egui::Key::U) {
                self.execute(Command::Bullet, ctx);
            } else if key(egui::Key::F) {
                // macOS 上 Cmd+H 被系统占用来隐藏窗口，替换用 Cmd+Option+F。
                self.find.open_for(true);
            } else if key(egui::Key::X) {
                self.execute(Command::Task, ctx);
            } else if key(egui::Key::Minus) {
                self.execute(Command::Rule, ctx);
            }
            return;
        }

        // ---- Typora 的 Command+Control 组合（仅 macOS，其它平台 Cmd==Ctrl） ----
        if mac && ctrl {
            if key(egui::Key::I) {
                self.execute(Command::Image, ctx);
            } else if key(egui::Key::Num1) {
                self.config.show_sidebar = true;
                self.config.show_outline = true;
                self.side_tab = SideTab::Outline;
                self.persist_outline_mode_for_visibility(true);
                self.config.save();
            }
            return;
        }

        // ---- 纯 Command 组合 ----
        if key(egui::Key::C) && cmd {
            // 跨块选区（渲染态拖选）的复制：无编辑态焦点，不会与 TextEdit 冲突。
            // 没有跨块选区时不拦截，单块选区交给 TextEdit 原生复制。
            if self.copy_cross_sel(ctx) {
                return;
            }
        } else if key(egui::Key::X) && cmd {
            // 剪切跨块选区：复制到剪贴板后删除选中内容。
            if self.cut_cross_sel(ctx) {
                return;
            }
        } else if key(egui::Key::S) && shift {
            self.execute(Command::SaveAs, ctx);
        } else if key(egui::Key::S) {
            self.execute(Command::Save, ctx);
        } else if key(egui::Key::O) && shift {
            self.open_quick_palette();
        } else if key(egui::Key::O) {
            self.execute(Command::OpenFileDialog, ctx);
        } else if key(egui::Key::P) && shift {
            self.open_quick_palette();
        } else if key(egui::Key::P) {
            self.palette.open_with(PaletteMode::Commands);
        } else if key(egui::Key::N) {
            self.execute(Command::New, ctx);
        } else if key(egui::Key::B) {
            self.execute(Command::Bold, ctx);
        } else if key(egui::Key::I) {
            self.execute(Command::Italic, ctx);
        } else if key(egui::Key::U) {
            self.execute(Command::Underline, ctx);
        } else if key(egui::Key::K) {
            self.execute(Command::Link, ctx);
        } else if key(egui::Key::Backslash) {
            self.execute(Command::ClearFormat, ctx);
        } else if key(egui::Key::C) {
            // 带格式复制：跨块选区优先，其次是活动块内的单块选区。
            if self.copy_cross_sel(ctx) || self.copy_single_sel_rich(ctx) {
                return;
            }
        } else if key(egui::Key::Backtick) && shift {
            self.execute(Command::Code, ctx);
        } else if key(egui::Key::Slash) {
            // Typora: Cmd+/ 切换源码模式
            self.execute(Command::ToggleSource, ctx);
        } else if key(egui::Key::E) && shift {
            self.execute(Command::ExportHtml, ctx);
        } else if key(egui::Key::E) {
            self.execute(Command::ToggleSource, ctx);
        } else if key(egui::Key::F) && shift {
            self.execute(Command::ToggleFocus, ctx);
        } else if key(egui::Key::F) {
            // 文档内查找（VS Code / Typora 习惯）；工作区全文搜索仍在「搜索」按钮里。
            self.find.open_for(false);
        } else if key(egui::Key::H) && !shift && !mac {
            self.find.open_for(true);
        } else if key(egui::Key::L) && shift {
            self.execute(Command::ToggleSidebar, ctx);
        } else if key(egui::Key::H) && shift {
            self.execute(Command::Highlight, ctx);
        } else if key(egui::Key::Z) && shift {
            self.take_undo_key(ctx, egui::Key::Z);
            self.execute(Command::Redo, ctx);
        } else if key(egui::Key::Z) {
            self.take_undo_key(ctx, egui::Key::Z);
            self.execute(Command::Undo, ctx);
        } else if key(egui::Key::Y) {
            // Windows / Linux 习惯的重做键。必须在我们这里接住：`TextEdit` 内部也认
            // Ctrl+Y，让它自己重做会把缓冲区改成和文档不一致的旧文本。
            self.take_undo_key(ctx, egui::Key::Y);
            self.execute(Command::Redo, ctx);
        } else if key(egui::Key::Comma) {
            self.execute(Command::Settings, ctx);
        } else if key(egui::Key::Num0) {
            self.execute(Command::Paragraph, ctx);
        } else if key(egui::Key::Num1) {
            self.execute(Command::H1, ctx);
        } else if key(egui::Key::Num2) {
            self.execute(Command::H2, ctx);
        } else if key(egui::Key::Num3) {
            self.execute(Command::H3, ctx);
        } else if key(egui::Key::Num4) {
            self.execute(Command::H4, ctx);
        } else if key(egui::Key::Num5) {
            self.execute(Command::H5, ctx);
        } else if key(egui::Key::Num6) {
            self.execute(Command::H6, ctx);
        }
    }

    /// 处理 Finder「打开方式」/ 双击关联文件传来的 Apple Event 路径，
    /// 与拖入 `.md` 文件走同一条即时渲染打开流程。
    pub(super) fn handle_macos_open_files(&mut self, ctx: &egui::Context) {
        let paths = crate::macos_open::take_pending_files();
        if paths.is_empty() {
            return;
        }
        for path in paths {
            if !path.is_file() {
                self.status = format!("打开失败: {}", path.display());
                continue;
            }
            if self.config.source_mode {
                self.config.source_mode = false;
                self.config.save();
            }
            let target = path.clone();
            self.open_file(path);
            if self.doc.path.as_deref() == Some(target.as_path()) {
                let name = target
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                self.status = format!("已打开 {name}");
            }
        }
        ctx.request_repaint();
    }

    pub(super) fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        // PDF 导出进度 / 缺少浏览器提示显示期间忽略拖放，保持窗口阻塞。
        if self.pdf_modal_active() || self.self_pdf_modal_active() {
            return;
        }
        // 插入图片弹窗打开时，拖入的文件由弹窗本地页接收预览，不绕过弹窗直接插文档。
        if self.image_dialog.open {
            return;
        }
        // 公式识别弹窗打开时，拖入的图片由公式识别弹窗接收，不直接插入文档。
        if self.formula_ocr.is_open() {
            return;
        }
        let cloud_page_active = self.home
            && self.home_nav == super::home::HOME_NAV_CLOUD
            && self.home_cloud_sub == super::home::HOME_CLOUD_SUB_MARKD;
        let drops: Vec<_> = ctx.input(|i| i.raw.dropped_files.clone());
        let mut markdown_paths = Vec::new();
        let mut unsupported = false;
        for d in drops {
            let path = d.path().to_path_buf();
            if super::util::is_markdown_path(&path) {
                markdown_paths.push(path);
            } else {
                // 只支持 .md / .markdown：图片、PDF、Office 文档等其他格式统一拒绝。
                unsupported = true;
            }
        }
        if cloud_page_active && !markdown_paths.is_empty() {
            // 云盘页面内拖入 Markdown：先让用户选择打开 / 仅上传 / 上传并打开。
            self.cloud_drop_choice = Some(
                super::dialogs::cloud_drop_choice::CloudDropDialog {
                    paths: markdown_paths,
                },
            );
            ctx.request_repaint();
        } else {
            for path in markdown_paths {
                self.open_dropped_markdown(path);
            }
        }
        if unsupported {
            self.notify(ctx, super::util::UNSUPPORTED_FILE_TIP.to_string());
        }
    }

    /// 按原有拖入体验打开 Markdown 文件（本地标签页，不进云盘上传流程）。
    pub(super) fn open_dropped_markdown(&mut self, path: PathBuf) {
        // 拖进来的文档一律用即时渲染（Hybrid View）展示：源码模式是
        // 全局持久配置，若用户正开着它，新拖入的文件会继承源码视图，
        // 看起来像"拖进来只看到原始 Markdown"。这里先关掉它并保存，
        // 下次启动也不会莫名回到源码模式。源码/专注/打字机互斥，
        // 源码开着时后两者本就为 false，无需一起处理。
        if self.config.source_mode {
            self.config.source_mode = false;
            self.config.save();
        }
        // 拖入文档时会按导航窗格三态落位（默认/关闭收起，打开则显示大纲），
        // 不会把上次会话残留的文件目录树带出来。
        self.open_file(path);
    }
}

/// 公式工作室弹窗内的文本编辑剪贴板快捷键。
///
/// 主窗口为了接管 Finder 复制图片文件等场景关闭了 eframe 的 `clipboard_shortcuts`，
/// 平时由 `handle_shortcuts` 把 `⌘/Ctrl+C/X/V` 原始按键还原成 `Event::Copy/Cut/Paste`。
/// 但公式工作室打开时 `handle_shortcuts` 会提前返回，弹窗内的 TextEdit 因此收不到
/// 这些虚拟事件。这里只在弹窗打开时做同样的标准化，不碰后台文档选区，也不会触发
/// 主编辑区的「粘贴图片」逻辑。
///
/// 支持 macOS 的 ⌘ 与 Ctrl 两套习惯（Windows / Linux 的 Ctrl 由 `modifiers.command` 覆盖），
/// 以及 `⌘/Ctrl+Shift+V`（纯文本粘贴，公式编辑区本来就是纯文本）。
fn formula_studio_clipboard_shortcuts(ctx: &egui::Context) {
    let mac = cfg!(target_os = "macos");
    let (has_copy, has_cut, has_paste) = ctx.input(|i| {
        (
            i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
            i.events.iter().any(|e| matches!(e, egui::Event::Cut)),
            i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))),
        )
    });
    let (mut want_copy, mut want_cut, mut want_paste) = (false, false, false);
    ctx.input_mut(|i| {
        i.events.retain(|e| match e {
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if !modifiers.alt && (modifiers.command || (mac && modifiers.ctrl)) => match key {
                egui::Key::C if !modifiers.shift => {
                    if !has_copy {
                        want_copy = true;
                    }
                    false
                }
                egui::Key::X if !modifiers.shift => {
                    if !has_cut {
                        want_cut = true;
                    }
                    false
                }
                egui::Key::V => {
                    // ⌘/Ctrl+Shift+V：粘贴为纯文本，公式编辑区直接按普通粘贴处理。
                    if !has_paste {
                        want_paste = true;
                    }
                    false
                }
                _ => true,
            },
            _ => true,
        });
        if want_copy {
            i.events.push(egui::Event::Copy);
        }
        if want_cut {
            i.events.push(egui::Event::Cut);
        }
    });
    if want_paste {
        if let Some(text) = super::dialogs::image_insert::read_clipboard_text_for_paste() {
            let text = text.replace("\r\n", "\n");
            if !text.is_empty() {
                ctx.input_mut(|i| i.events.push(egui::Event::Paste(text)));
            }
        }
    }
}
