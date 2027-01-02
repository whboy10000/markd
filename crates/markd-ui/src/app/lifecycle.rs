//! 应用生命周期：构造、配置同步、自动保存与退出前保存。

use super::*;

/// 打开文档时把左侧「文件」目录树侧栏收起（只改内存里的配置，返回是否改过，由调用方决定是否落盘）。
/// 约定：打开一篇文章进入的是干净编辑视图，文件目录树不能自动冒出来；
/// 只有用户显式点「导航窗格 / 工作空间 / 侧栏开关」才显示。
/// 导航窗格三态在具体场景下是否应展开。
/// 对齐参考页 `outlineModeShows`：打开 → 始终展开；关闭 → 始终收起；
/// 默认 → 按新建/拖入偏好（当前没有这两个偏好开关，均按默认收起）。
pub(super) fn outline_mode_visible(mode: OutlineMode, _scene: OutlineScene) -> bool {
    matches!(mode, OutlineMode::Open)
}

/// 应用三态模式时对应的场景，保留给后续「新建/拖入时显示导航窗格」偏好接线。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OutlineScene {
    Startup,
    Settings,
    NewDocument,
    OpenDocument,
}

#[allow(dead_code)]
pub(super) fn hide_file_tree_sidebar(config: &mut Config) -> bool {
    if config.show_sidebar {
        config.show_sidebar = false;
        true
    } else {
        false
    }
}

impl MarkdApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial: Option<PathBuf>) -> Self {
        // 首次启动（还没有配置文件）：不显示文件/大纲侧栏，直接进整个编辑区。
        let first_run = !Config::dir().join("config.json").is_file();
        // 后台预热 syntect 语法 dump 与 VS Code 主题，首帧代码块高亮不再等一次性初始化。
        markd_ui_code::warm_up_async();
        let mut config = Config::load();
        // 安装后首次启动：自动把 .md / .markdown 关联到 Markd。成功后落盘标记，
        // 之后用户在系统里改回其他应用不会被反复覆盖；开发模式等失败场景不落盘，
        // 避免本次没关联成功却把后续打包版本的首次自动关联也跳过。
        let associate_first_launch = !config.file_assoc_initialized;
        let mut file_assoc_ready = associate_first_launch;
        if associate_first_launch && crate::file_assoc::associate_on_first_launch().is_ok() {
            config.file_assoc_initialized = true;
        } else if associate_first_launch {
            file_assoc_ready = false;
        }
        sync_code_fonts(&cc.egui_ctx, &config);
        if first_run {
            config.show_sidebar = false;
            config.show_outline = false;
            config.show_toolbar = false;
        }
        // 启动按导航窗格三态落位：默认「关闭」收起，选「打开」则始终展开大纲。
        let startup_outline = outline_mode_visible(config.outline_mode, OutlineScene::Startup);
        let mut outline_cfg_changed = false;
        if startup_outline {
            if !config.show_sidebar || !config.show_outline {
                config.show_sidebar = true;
                config.show_outline = true;
                outline_cfg_changed = true;
            }
        } else {
            if config.show_sidebar {
                config.show_sidebar = false;
                outline_cfg_changed = true;
            }
            if config.show_outline {
                config.show_outline = false;
                outline_cfg_changed = true;
            }
        }
        let initial_side_tab = if startup_outline {
            SideTab::Outline
        } else {
            SideTab::Files
        };
        // 「跟随系统」时先按系统档解析：egui 的系统主题要等首个 RawInput 才送到，
        // 这里拿不到深色就当浅色，第一帧的检测会立刻纠正。
        let start_dark = matches!(cc.egui_ctx.system_theme(), Some(egui::Theme::Dark));
        let mut theme = Theme::get_with_overrides(
            Self::resolved_theme(&config, start_dark),
            &config.color_overrides,
        );
        theme.body = config.font_size;
        // 代码字体与正文同字号：此前乘 0.84 让源码模式明显比正文小，用户反馈后统一。
        theme.mono = config.font_size;
        theme.line_height = config.line_height.clamp(1.0, 2.4);
        theme.heading_styles = config.heading_styles.clone();
        theme.paragraph = config.paragraph.clone();
        // 块间距 / 块内行距是编辑器全局属性：覆盖进段落样式，渲染、编辑与布局共用同一份值。
        theme.paragraph.spacing = crate::workspace::clamp_block_spacing(config.block_spacing);
        theme.paragraph.lh =
            crate::workspace::clamp_block_inner_spacing(config.block_inner_spacing);
        theme.apply_quote_style(&config.quote_style);
        theme.apply_list_style(&config.list_style);
        markd_ui_code::set_inline_code_default(
            config.inline_code_prefs.clone().sanitized().default_style(),
        );
        theme.apply(&cc.egui_ctx);
        // 放宽「点击」判定：鼠标/触控板轻微抖动（默认 6px）、按得稍久（默认 0.8s）
        // 都会被当成拖动，表现就是工具条按钮「点一次没反应、要点两次」。
        cc.egui_ctx.memory_mut(|m| {
            let o = &mut m.options.input_options;
            o.max_click_dist = 10.0;
            o.max_click_duration = 1.5;
        });
        // macOS 原生系统菜单栏（屏幕最左上角），事件通过队列转发。
        let menu_queue = crate::native_menu::install(&cc.egui_ctx);
        crate::macos_open::install();
        crate::macos_open::register_repaint_ctx(&cc.egui_ctx);

        let initial = initial.filter(|p| p.is_file());
        // 没有指定要打开的文件时先亮首页（欢迎页 + 最近打开），像 VS Code 那样。
        let start_home = initial.is_none();
        // 没有命令行参数时，按设置恢复上次打开的文件
        let initial = initial.or_else(|| {
            if config.restore_last_file {
                config
                    .last_file
                    .as_ref()
                    .map(PathBuf::from)
                    .filter(|p| p.is_file())
            } else {
                None
            }
        });
        if outline_cfg_changed || file_assoc_ready {
            config.save();
        }
        // 1000 万字级启动文件：不在构造期同步读盘/解析，先建空壳窗口，等首帧把
        // 进度条浮层亮出来，再由后台线程加载完成后挂标签页。
        let deferred_initial = initial
            .clone()
            .filter(|p| super::document_loading::should_show_load_progress(p));
        let initial = if deferred_initial.is_some() {
            None
        } else {
            initial
        };
        let start_file = initial.clone();
        // 首次启动直接给一个空白文档，不再停在首页欢迎页。
        let open_blank = first_run && start_file.is_none() && deferred_initial.is_none();
        let (doc, root) = if let Some(p) = initial {
            let t = std::time::Instant::now();
            let text = workspace::read(&p).unwrap_or_else(|_| WELCOME.to_string());
            crate::trace_open!("read_ms", t.elapsed());
            let r = p.parent().map(|x| x.to_path_buf());
            let t = std::time::Instant::now();
            let d = Document::open(text, Some(p));
            crate::trace_open!("parse_ms", t.elapsed());
            (d, r)
        } else if let Some(p) = deferred_initial.as_ref() {
            let r = p
                .parent()
                .map(|x| x.to_path_buf())
                .or_else(|| std::env::current_dir().ok())
                .filter(|p| p.parent().is_some());
            (Document::new("", None), r)
        } else {
            let configured = config
                .workspace
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .filter(|p| p.is_dir());
            let default_ws = workspace::default_workspace();
            let r = configured
                .or_else(|| default_ws.is_dir().then_some(default_ws))
                .or_else(|| std::env::current_dir().ok())
                // Finder / Dock 启动时 cwd 是根目录，不能拿来当工作区：
                // 建树与链接图会遍历整块磁盘，启动直接卡死。根目录没有父目录。
                .filter(|p| p.parent().is_some());
            (Document::new(WELCOME, None), r)
        };

        let mut expanded = HashSet::new();
        if let Some(r) = &root {
            expanded.insert(r.clone());
        }
        let t = std::time::Instant::now();
        let tree = root
            .as_ref()
            .map(|r| workspace::scan_tree(r, &expanded))
            .unwrap_or_default();
        let home_tree = root
            .as_ref()
            .map(|r| workspace::scan_explorer_tree(r, &expanded))
            .unwrap_or_default();
        crate::trace_open!("scan_ms", t.elapsed());
        let t = std::time::Instant::now();
        let outline = doc.outline();
        crate::trace_open!("outline_ms", t.elapsed());
        // 链接图要遍历整个工作区目录，桌面上目录一多就要好几秒。
        // 它只有「双向链接关系图」用得到，所以启动时不算，点开面板再后台算。
        let link_docs = HashMap::new();
        // 终端默认在工作区目录下执行命令。
        let terminal = Terminal::new(
            root.as_ref()
                .cloned()
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_default()),
        );
        let workspace_input = root
            .as_ref()
            .map(|r| r.to_string_lossy().to_string())
            .unwrap_or_default();

        let t = std::time::Instant::now();
        let stats_cache = doc.stats();
        crate::trace_open!("stats_ms", t.elapsed());
        let writing = WritingStats::new(stats_cache.words);
        // 崩溃恢复草稿：启动时扫描待恢复点；草稿损坏或已与磁盘一致时自动忽略。
        let recovery = markd_core::backup::RecoveryStore::new(Config::dir().join("recovery"));
        let recovery_prompt = {
            let pending = recovery.pending();
            (!pending.is_empty()).then_some(pending)
        };
        // 顺手清理超过 24 小时的崩溃残留临时文件，只扫与本次会话相关的目录，
        // 避免误伤多实例正在写入的 .markd-tmp-<pid>。
        {
            let mut dirs = Vec::new();
            if let Some(r) = root.as_ref() {
                dirs.push(r.clone());
            }
            if let Some(ws) = config.workspace.as_deref() {
                let p = PathBuf::from(ws);
                if p.is_dir() {
                    dirs.push(p);
                }
            }
            for item in &config.recent {
                if let Some(parent) = PathBuf::from(item).parent().map(Path::to_path_buf) {
                    dirs.push(parent);
                }
            }
            markd_core::backup::cleanup_stale_tmps(&dirs, 24 * 3600, now_secs());
        }
        let cloud = markd_ui_cloud::CloudUiState::new(&config);
        let mut app = Self {
            stats: writing,
            stats_cache,
            stats_at: std::time::Instant::now(),
            doc,
            config,
            theme,
            editor: EditorState::default(),
            jump_buttons: Default::default(),
            selbar: Default::default(),
            selbar_scroll: 0.0,
            selbar_anchor: None,
            images: ImageCache::new(),
            icons: crate::icons::IconCache::default(),
            home_tree_root: root.clone(),
            root,
            tree,
            home_tree,
            expanded,
            outline,
            side_tab: initial_side_tab,
            outline_folded: HashSet::new(),
            menu: None,
            workspace_input,
            home_search: String::new(),
            home_sort: 0,
            home_type_filter: 0,
            home_recent_hidden: false,
            tag_dialog_path: None,
            tag_input: String::new(),
            new_tag_dialog: false,
            new_tag_input: String::new(),
            home_tags_expanded: false,
            home_cloud_expanded: false,
            home_nav_groups: [true, true, false],
            home_cloud_sub: 0,
            cloud,
            home_tag_filter: None,
            home_nav: 0,
            home_rail_width: 0.0,
            message_drawer_open: false,
            account: account::AccountUi::new(Config::dir().join("account.json")),
            profile: profile::ProfileUi::default(),
            membership: membership::MembershipUi::new(markd_auth::EntitlementStore::new(
                Config::dir().join("membership.json"),
            )),
            license: if cfg!(test) {
                license::LicenseUi::disabled()
            } else {
                license::LicenseUi::new(&Config::dir())
            },
            palette: Palette::default(),
            search: SearchPanel::default(),
            find: FindPanel::default(),
            graph: GraphPanel::default(),
            backup: crate::app::dialogs::backup::BackupUi::default(),
            local_backup_settings: Default::default(),
            status_stats: Default::default(),
            status_notify: Default::default(),
            status: String::new(),
            toast: None,
            pending_notice: None,
            about: false,
            yfm_modal: None,
            list_picker: Default::default(),
            callout_picker_open: false,
            live_table_picker: markd_ui_livetable::PickerState::default(),
            table_dialog: false,
            table_caption_text: String::new(),
            table_picker_rows: 4,
            table_picker_cols: 3,
            table_picker_anchor: None,
            table_picker_rect: None,
            table_picker_just_opened: false,
            table_caption_dialog: None,
            link_dialog: LinkDialog::default(),
            anchor_dialog: AnchorDialog::default(),
            bookmark_dialog: BookmarkDialog::default(),
            bookmark_tip_pending: false,
            bookmark_tip_count: 0,
            bookmark_tip_items: Vec::new(),
            bookmark_tip_until: None,
            video_dialog: VideoDialog::default(),
            attachment_dialog: AttachmentDialog::default(),
            image_dialog: ImageInsertDialog::default(),
            architecture_dialog: ArchitectureDialog::default(),
            mermaid_dialog: MermaidDialog::default(),
            mindmap_dialog: MindMapDialog::default(),
            git_graph_dialog: GitGraphDialog::default(),
            font_color_dialog: FontColorDialog::default(),
            highlight_dialog: HighlightDialog::default(),
            emoji_picker: markd_ui_emoji::EmojiPickerState::default(),
            tag_pop: tag_pop::TagPopState::default(),
            inline_code_popup: inline_code_popup::InlineCodePopupState::default(),
            comment_dialog: super::dialogs::comment::CommentManager::default(),
            pandoc_dialog: PandocExportDialog::load(),
            pandoc_install_dialog: PandocInstallDialog::default(),
            pdf_export_dialog: PdfExportDialog::load(),
            pdf_engine_dialog: PdfEngineInstallDialog::default(),
            file_downloads: Vec::new(),
            pandoc: pandoc_export::PandocExport::new(),
            pdf_engine_install: pdf_engine_install::PdfEngineInstall::new(),
            pdf: pdf_export::PdfExport::new(),
            self_pdf: self_pdf::SelfPdfExport::new(),
            pdf_browser_prompt: false,
            link_docs,
            link_rx: None,
            last_autosave: now_secs(),
            last_backup: now_secs(),
            backup_seen_rev: 0,
            backup_pending_at: 0,
            backup_last_auto_at: 0,
            recovery,
            recovery_at: HashMap::new(),
            recovery_prompt,
            exit_dialog: false,
            close_tab_confirm: None,
            code_delete_confirm: None,
            table_delete_confirm: None,
            image_uploads: Vec::new(),
            clipboard_image_saves: Vec::new(),
            local_image_optimizes: Vec::new(),
            image_slim_jobs: Vec::new(),
            image_inline_jobs: Vec::new(),
            image_health: HashMap::new(),
            image_health_checks: Vec::new(),
            image_health_inflight: HashSet::new(),
            image_health_last_urls: Vec::new(),
            image_health_next_scan: None,
            image_health_manual_scan: false,
            force_quit: false,
            theme_dirty: false,
            system_dark: start_dark,
            menu_guard: false,
            workspace_dialog: false,
            quick_cache_dir: String::new(),
            quick_cache: Vec::new(),
            menu_queue,
            terminal,
            fullscreen: false,
            fullscreen_pending: false,
            settings: Default::default(),
            // 启动大文件在后台加载期间先停在首页底图（进度浮层盖在最上层），
            // 加载完成切回编辑态，避免空文档标签区与浮层叠在一起。
            home: start_home || deferred_initial.is_some(),
            home_ftp: home_ftp::FtpUiState::default(),
            home_guangyapan: home_guangyapan::GuangyaUiState::default(),
            cloud_drop_choice: None,
            workspace_ctx_menu: None,
            workspace_upload_dialog: home_upload::WorkspaceUploadDialog::default(),
            toolbar_tab: ToolbarTab::Start,
            toolbar_collapsed: false,
            margin_popup: None,
            code_marks: HashMap::new(),
            code_guess: None,
            block_plus: None,
            formula_studio: Default::default(),
            formula_ocr: Default::default(),
            formula_cache: crate::render::FormulaCache::new(),
            scroll_sync_popup: None,
            embed_dialog: EmbedDialog::default(),
            embed_index: std::sync::Arc::new(crate::embed::EmbedIndex::default()),
            embed_index_sig: Vec::new(),
            embed_index_dirty: true,
            embed_index_at: std::time::Instant::now(),
            acp: markd_ui_acp::AcpPanel::new(),
            markd_ai_acp: markd_ai::new_markd_ai_panel(),
            workspace_search: Default::default(),
            export_precheck: Default::default(),
            markd_ai_input: String::new(),
            markd_ai_focus: false,
            markd_ai_auto_prompt: None,
            markd_ai_settings_draft: None,
            markd_ai_settings_error: None,
            markd_ai_mcp_probe: None,
            markd_ai_mcp_probe_notice: None,
            markd_ai_reconnect: false,
            markd_ai_started: false,
            last_doc_tab_uid: None,
            markd_ai_target_uid: None,
            completion: completion::CompletionService::new(),
            ai_panel_open: false,
            ai_input: String::new(),
            ai_last_sent: String::new(),
            ai_focus: false,
            loading_doc: None,
            pending_cloud_upload_after_open: None,
            // 启动时带了文件就把该文件做成第一个标签，否则只显示首页、没有标签。
            tabs: start_file
                .map(|p| Tab {
                    uid: 1,
                    kind: TabKind::Document,
                    path: Some(p),
                    seq: 0,
                    state: None,
                })
                .into_iter()
                .collect(),
            active: 0,
            untitled_seq: 0,
            next_uid: 1,
            frame_count: 0,
            ctx_menu: None,
            outline_ctx_menu: None,
            image_ctx_menu: None,
            image_caption_dialog: None,
            bookmark_ctx_menu: None,
            toc_ctx_menu: None,
            table_ctx_menu: None,
            file_clipboard: None,
            rename_dialog: None,
            delete_confirm: None,
            new_dialog: None,
        };
        if open_blank {
            app.new_document();
            app.status.clear();
        }
        if let Some(p) = deferred_initial {
            app.start_document_load(p);
        }
        // 启动后台预热一次公式识别引擎（只读本地缓存，不联网；模型缺失时等打开弹窗再下载）。
        app.formula_ocr.prewarm(&cc.egui_ctx);
        // 上次登录过账号的话，后台校验 / 刷新 token（不阻塞首帧）。
        app.account.restore(&cc.egui_ctx);
        // 写作副驾驶：MarkdAI 已配置 OpenAI 兼容模型时作为内联续写的兜底通道。
        if !cfg!(test) {
            app.sync_copilot_from_markd_ai();
        }
        // 按用户设置的「保存周期」清理过期本地备份版本。
        app.backup
            .prune_old_versions(app.config.backup_retention_days.clamp(7, 120) as u32);
        app
    }

    /// 按当前配置（主题类型 + 用户颜色覆盖 + 字号）重建主题并标脏。
    /// 所有改主题的入口统一走这里，避免漏掉颜色覆盖。
    pub(super) fn rebuild_theme(&mut self) {
        self.theme = Theme::get_with_overrides(
            Self::resolved_theme(&self.config, self.system_dark),
            &self.config.color_overrides,
        );
        self.theme.body = self.config.font_size;
        // 与初始化路径一致：代码字体与正文同字号（见文件开头的说明）。
        self.theme.mono = self.config.font_size;
        self.theme.line_height = self.config.line_height.clamp(1.0, 2.4);
        self.theme.heading_styles = self.config.heading_styles.clone();
        self.theme.paragraph = self.config.paragraph.clone();
        self.theme.paragraph.spacing =
            crate::workspace::clamp_block_spacing(self.config.block_spacing);
        self.theme.paragraph.lh =
            crate::workspace::clamp_block_inner_spacing(self.config.block_inner_spacing);
        self.theme.apply_quote_style(&self.config.quote_style);
        self.theme.apply_list_style(&self.config.list_style);
        markd_ui_code::set_inline_code_default(
            self.config
                .inline_code_prefs
                .clone()
                .sanitized()
                .default_style(),
        );
        self.theme_dirty = true;
    }

    /// 「跟随系统」开启时，配色取系统那一档（系统给不到深色就按浅色），
    /// 否则用配置里的手动档位。返回的档位只会是浅色/深色，主题配色表按它查。
    fn resolved_theme(config: &Config, system_dark: bool) -> ThemeKind {
        if config.theme_follow_system && system_dark {
            ThemeKind::Dark
        } else {
            config.theme
        }
    }

    /// 按导航窗格三态同步左侧侧栏显隐（打开→显示大纲；关闭/默认→收起）。
    /// 返回是否改动了 show_sidebar/show_outline/side_tab，由调用方决定是否保存。
    pub(super) fn apply_outline_mode(&mut self, scene: OutlineScene) -> bool {
        let show = outline_mode_visible(self.config.outline_mode, scene);
        let mut changed = false;
        if show {
            if !self.config.show_sidebar {
                self.config.show_sidebar = true;
                changed = true;
            }
            if !self.config.show_outline {
                self.config.show_outline = true;
                changed = true;
            }
            if self.side_tab != SideTab::Outline {
                self.side_tab = SideTab::Outline;
                changed = true;
            }
        } else {
            if self.config.show_sidebar {
                self.config.show_sidebar = false;
                changed = true;
            }
            if self.config.show_outline {
                self.config.show_outline = false;
                changed = true;
            }
        }
        changed
    }

    /// 用户手动展开/收起导航窗格时，对齐参考页 `setOutlineVisible(...,{persist:true})`：
    /// 把三态模式回写成「打开」或「关闭」，后续新建/打开/重启都沿用这次手动选择。
    pub(super) fn persist_outline_mode_for_visibility(&mut self, visible: bool) {
        self.config.outline_mode = if visible {
            OutlineMode::Open
        } else {
            OutlineMode::Closed
        };
    }

    /// 把配置里的外观项应用到主题/缩放/编辑器。
    pub(super) fn apply_config(&mut self, ctx: &egui::Context) {
        self.rebuild_theme();
        sync_code_fonts(ctx, &self.config);
        ctx.set_zoom_factor(self.config.ui_scale.clamp(0.8, 1.6));
        self.editor.tab_size = self.config.tab_size.max(1);
        self.editor.auto_pair = self.config.auto_pair;
        self.editor.table_bar_hidden = !self.config.table_quick_bar;
        self.editor.table_tab_nav_off = !self.config.table_tab_nav;
        self.editor.code_wrap = self.config.code_wrap;
        self.editor.blank_marker_hidden = !self.config.show_blank_line_marker;
        crate::render::set_table_bar_visible(ctx, self.config.table_quick_bar);
        crate::render::set_table_display(
            ctx,
            markd_ui_table::TableDisplayConfig {
                zebra: self.config.table_zebra,
                border: self.config.table_border,
                smart_width: self.config.table_smart_width,
                freeze_header: self.config.table_freeze_header,
                hscroll_over_five: self.config.table_hscroll_over_five,
                partial_display: self.config.table_partial_display,
                partial_rows: self.config.table_partial_rows.max(1),
                font_size: markd_core::workspace::table_font_size_px(&self.config),
            },
        );
        // 下划线按钮 U 图标的底线颜色跟着设置走。
        let rgb = crate::ast::parse_hex_rgb(&self.config.underline_color_hex())
            .unwrap_or([0x11, 0x18, 0x27]);
        super::toolbar_reference_icons::set_underline_accent(
            ctx,
            egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
        );
    }

    pub(super) fn on_changed(&mut self) {
        self.outline = self.doc.outline();
        // stats() 要扫全文，连续输入时按 200ms 节流，避免每个按键都全量统计一遍。
        let now = std::time::Instant::now();
        if now.duration_since(self.stats_at).as_millis() >= 200 {
            self.refresh_stats();
        }
    }

    /// 立即刷新统计（打开文档时用，不受节流影响）。
    pub(super) fn refresh_stats(&mut self) {
        self.stats_cache = self.doc.stats();
        self.stats_at = std::time::Instant::now();
        self.stats.tick(self.stats_cache.words);
    }

    /// 定时自动保存：已落盘的文档按间隔直接写回，不需要再按 Ctrl/Cmd+S。
    /// 未命名文档（没有路径）保持脏状态，等用户按保存时再选路径。
    pub(super) fn auto_save(&mut self) {
        let n = now_secs();
        if !autosave_due(n, self.last_autosave, self.config.auto_save_interval) {
            return;
        }
        self.last_autosave = n;
        let enabled = self.config.auto_save;
        let mut saved = false;
        let mut saved_docs: Vec<(PathBuf, String)> = Vec::new();
        let mut saved_keys: Vec<String> = Vec::new();
        if should_autosave(enabled, self.doc.dirty, self.doc.path.is_some())
            && self.doc.save().is_ok()
        {
            saved = true;
            if let Some(path) = self.doc.path.clone() {
                saved_docs.push((path, self.doc.source()));
                let uid = self.tabs.get(self.active).map(|t| t.uid);
                saved_keys.push(doc_recovery_key(self.doc.path.as_deref(), uid));
            }
        }
        // 非活动标签的脏状态存在 state 里，同样按间隔写回。
        for t in self.tabs.iter_mut() {
            if let Some(st) = t.state.as_mut()
                && should_autosave(enabled, st.doc.dirty, st.doc.path.is_some())
                && st.doc.save().is_ok()
            {
                saved = true;
                if let Some(path) = st.doc.path.clone() {
                    saved_docs.push((path, st.doc.source()));
                    saved_keys.push(doc_recovery_key(st.doc.path.as_deref(), Some(t.uid)));
                }
            }
        }
        // 已由自动保存落盘的标签不再需要崩溃恢复草稿。
        for key in saved_keys {
            let _ = self.recovery.remove(&key);
        }
        // 自动保存写盘成功不代表要立刻记一个新版本：定时模式下只有达到用户设置的
        // 时间间隔才写入历史；自动模式由 `auto_backup` 在文档修改后按智能节流备份；
        // 关闭备份时不写入。手动保存（save_to）在非关闭模式下始终立即生成版本。
        if saved
            && self.config.backup_mode == markd_core::workspace::BackupMode::Timed
            && backup_due(n, self.last_backup, self.config.backup_interval_mins)
        {
            self.last_backup = n;
            for (path, content) in saved_docs {
                let _ = self.backup.record_saved(&path, &content);
            }
        }
        if saved {
            self.status = "已自动保存".to_string();
        }
    }

    /// 定时自动备份：按用户设置的间隔把已落盘文档的当前缓冲区内容记入版本库。
    /// 即使自动保存关闭或文档有未保存修改，也能在这里留下可恢复版本。
    pub(super) fn auto_backup(&mut self, ctx: &egui::Context) {
        let n = now_secs();
        let mode = self.config.backup_mode;
        match mode {
            markd_core::workspace::BackupMode::Off => {
                self.backup_pending_at = 0;
                self.backup_seen_rev = self.doc.rev;
                return;
            }
            markd_core::workspace::BackupMode::Auto => {
                // 自动备份：文档修改后等待短暂静止（防抖）生成版本；两次真实写入之间
                // 至少间隔 3 秒，连续敲字不会把版本库刷爆，停下来就留下可恢复版本。
                const QUIET_SECS: u64 = 3;
                const MIN_GAP_SECS: u64 = 3;
                if self.doc.path.is_none() {
                    self.backup_seen_rev = self.doc.rev;
                    self.backup_pending_at = 0;
                    return;
                }
                if self.doc.rev != self.backup_seen_rev {
                    self.backup_seen_rev = self.doc.rev;
                    if self.doc.dirty {
                        self.backup_pending_at = n;
                    }
                }
                if self.backup_pending_at == 0 {
                    return;
                }
                let quiet_left = (self.backup_pending_at + QUIET_SECS).saturating_sub(n);
                let gap_left = (self.backup_last_auto_at + MIN_GAP_SECS).saturating_sub(n);
                let wait = quiet_left.max(gap_left);
                if wait > 0 {
                    ctx.request_repaint_after(std::time::Duration::from_secs(wait.max(1)));
                    return;
                }
                if let Some(path) = self.doc.path.clone() {
                    let content = self.doc.source();
                    self.backup_pending_at = 0;
                    self.backup_last_auto_at = n;
                    self.last_backup = n;
                    let _ = self.backup.record_saved(&path, &content);
                    let days = self.config.backup_retention_days.clamp(7, 120) as u32;
                    self.backup.prune_old_versions(days);
                }
                return;
            }
            markd_core::workspace::BackupMode::Timed => {}
        }
        // 定时备份：按用户设置的小时/分钟间隔把已落盘文档的当前缓冲区内容记入版本库。
        // 即使自动保存关闭或文档有未保存修改，也能在这里留下可恢复版本（小于 12 小时）。
        let mins = self.config.backup_interval_mins.min(719);
        if mins == 0 {
            return;
        }
        let interval = mins.saturating_mul(60);
        if !backup_due(n, self.last_backup, mins) {
            let remain = interval.saturating_sub(n.saturating_sub(self.last_backup));
            ctx.request_repaint_after(std::time::Duration::from_secs(remain.max(1)));
            return;
        }
        self.last_backup = n;
        self.backup_last_auto_at = n;
        ctx.request_repaint_after(std::time::Duration::from_secs(interval));

        let mut docs: Vec<(PathBuf, String)> = Vec::new();
        if let Some(path) = self.doc.path.clone() {
            docs.push((path, self.doc.source()));
        }
        for t in self.tabs.iter() {
            if let Some(st) = t.state.as_ref()
                && let Some(path) = st.doc.path.clone()
            {
                docs.push((path, st.doc.source()));
            }
        }
        for (path, content) in docs {
            let _ = self.backup.record_saved(&path, &content);
        }
        let days = self.config.backup_retention_days.clamp(7, 120) as u32;
        self.backup.prune_old_versions(days);
    }

    /// 崩溃恢复草稿：按标签大小自适应节流（3–30 秒）把所有有修改的标签
    /// （含未命名文档）原子落盘。不改动 `doc.path` / `doc.dirty`，也不生成版本库记录；
    /// 内容与上次相同时 `record` 会去重跳过写盘。
    pub(super) fn auto_recovery(&mut self) {
        if !self.recovery.enabled() {
            return;
        }
        let n = now_secs();
        let mut dirty: Vec<(String, Option<PathBuf>, String, String)> = Vec::new();
        let mut clean_keys: Vec<String> = Vec::new();
        if self.doc.dirty {
            let uid = self.tabs.get(self.active).map(|t| t.uid);
            let key = doc_recovery_key(self.doc.path.as_deref(), uid);
            if recovery_due(n, &self.recovery_at, &key, self.stats_cache.chars) {
                dirty.push((
                    key,
                    self.doc.path.clone(),
                    self.tab_display_label(self.active),
                    self.doc.source(),
                ));
            }
        } else if let Some(t) = self.tabs.get(self.active) {
            clean_keys.push(doc_recovery_key(self.doc.path.as_deref(), Some(t.uid)));
        }
        for (i, t) in self.tabs.iter().enumerate() {
            let Some(st) = t.state.as_ref() else {
                continue;
            };
            let key = doc_recovery_key(st.doc.path.as_deref().or(t.path.as_deref()), Some(t.uid));
            if st.doc.dirty {
                if recovery_due(n, &self.recovery_at, &key, st.stats.chars) {
                    dirty.push((
                        key,
                        st.doc.path.clone().or_else(|| t.path.clone()),
                        self.tab_display_label(i),
                        st.doc.source(),
                    ));
                }
            } else {
                clean_keys.push(key);
            }
        }
        for (key, path, label, content) in dirty {
            let _ = self
                .recovery
                .record(&key, path.as_deref(), &label, &content);
            self.recovery_at.insert(key, n);
        }
        for key in clean_keys {
            let _ = self.recovery.remove(&key);
            self.recovery_at.remove(&key);
        }
    }

    /// 启动时的恢复点提示：恢复全部 / 忽略并清除 / 暂不处理。
    pub(super) fn recovery_dialog(&mut self, ctx: &egui::Context) {
        let Some(entries) = self.recovery_prompt.clone() else {
            return;
        };
        let names: Vec<String> = entries
            .iter()
            .map(|e| format!("{} · {} 字节", e.label, e.raw_size))
            .collect();
        match super::dialogs::exit_confirm::show_recovery_prompt(ctx, &self.theme, &names) {
            super::dialogs::exit_confirm::ExitConfirmChoice::Save => {
                for e in &entries {
                    if let Ok(Some(content)) = self.recovery.read(&e.key) {
                        self.install_recovery_tab(e.path.clone(), content);
                    }
                    let _ = self.recovery.remove(&e.key);
                }
                self.status = format!(
                    "已恢复 {} 个异常退出前的草稿（保存后写入磁盘）",
                    entries.len()
                );
                self.recovery_prompt = None;
            }
            super::dialogs::exit_confirm::ExitConfirmChoice::Discard => {
                let _ = self.recovery.clear();
                self.recovery_prompt = None;
            }
            super::dialogs::exit_confirm::ExitConfirmChoice::Cancel => {
                // 暂不处理：关闭弹窗但保留草稿，下次启动仍会提示。
                self.recovery_prompt = None;
            }
            super::dialogs::exit_confirm::ExitConfirmChoice::None => {}
        }
    }

    /// 把恢复点内容装进新标签；已命名文档保留原路径并标记未保存，
    /// 绝不直接覆盖磁盘文件，由用户保存后再决定落盘。
    pub(super) fn install_recovery_tab(&mut self, path: Option<PathBuf>, content: String) {
        let mut doc = match &path {
            Some(p) => Document::open(content, Some(p.clone())),
            None => Document::new(&content, None),
        };
        doc.dirty = true;
        let outline = doc.outline();
        let folded = path
            .as_ref()
            .map(|p| editor::load_folds(p, &doc))
            .unwrap_or_default();
        if let Some(p) = path {
            self.install_loaded_document(
                p,
                super::document_loading::LoadedDocument {
                    doc,
                    outline,
                    folded,
                },
            );
        } else {
            self.untitled_seq += 1;
            self.stash_active();
            let uid = self.next_tab_uid();
            let seq = self.untitled_seq;
            self.tabs.push(Tab {
                uid,
                kind: TabKind::Document,
                path: None,
                seq,
                state: Some(TabState {
                    doc,
                    editor: EditorState {
                        focus_req: Some(0),
                        folded,
                        ..Default::default()
                    },
                    outline,
                    stats: Default::default(),
                }),
            });
            let i = self.tabs.len() - 1;
            self.load_tab(i);
            self.home = false;
            self.refresh_stats();
        }
    }

    /// 有未保存修改的标签下标。
    pub(super) fn unsaved_tabs(&self) -> Vec<usize> {
        (0..self.tabs.len())
            .filter(|&i| self.tab_dirty(i))
            .collect()
    }

    /// 未保存文档的显示名：已命名的用文件名，未命名的用「未命名-N.md」。
    pub(super) fn unsaved_label(&self, i: usize) -> String {
        match self.tabs.get(i) {
            Some(t) => match &t.path {
                Some(p) => p
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| p.display().to_string()),
                None => format!("未命名-{}.md", t.seq.max(1)),
            },
            None => String::new(),
        }
    }

    /// 退出前把有修改的标签全部写盘；未命名文档先问保存路径。
    /// 返回 false 表示用户取消了路径选择或写入失败，应当留在应用里。
    pub(super) fn save_all_for_exit(&mut self) -> bool {
        if self.tabs.is_empty() {
            return true;
        }
        // 活动标签的状态先换回 tabs，随后统一遍历。
        self.stash_active();
        let active = self.active;
        // 第一遍只问路径：rfd 需要 &self，不能和 &mut tabs 同时借。
        let mut paths: Vec<Option<PathBuf>> = self.tabs.iter().map(|t| t.path.clone()).collect();
        let mut cancelled = false;
        for (i, slot) in paths.iter_mut().enumerate() {
            let dirty = self.tabs[i].state.as_ref().is_some_and(|s| s.doc.dirty);
            if !dirty || slot.is_some() {
                continue;
            }
            match self.pick_save_path(i) {
                Some(p) => *slot = Some(p),
                None => {
                    cancelled = true;
                    break;
                }
            }
        }
        // 第二遍统一写盘。写出哪几个文件由 write_dirty_tabs 返回，用于更新最近打开。
        let written = match cancelled {
            true => {
                self.status = "已取消保存".to_string();
                None
            }
            false => match write_dirty_tabs(&mut self.tabs, &paths) {
                Ok(list) => Some(list),
                Err(e) => {
                    self.status = format!("保存失败: {}", e);
                    None
                }
            },
        };
        let mut saved_docs: Vec<(PathBuf, String)> = Vec::new();
        if let Some(list) = &written {
            for p in list {
                self.config.last_file = Some(p.to_string_lossy().to_string());
                self.push_recent(p);
                if let Some(st) = self
                    .tabs
                    .iter()
                    .find(|t| t.path.as_deref() == Some(p.as_path()))
                    .and_then(|t| t.state.as_ref())
                {
                    saved_docs.push((p.clone(), st.doc.source()));
                }
            }
        }
        if active < self.tabs.len() {
            self.load_tab(active);
        }
        // 退出批量保存同样写入版本库（关闭备份时不写入）；失败不影响退出，错误留在备份窗口里可查。
        if self.config.backup_mode != markd_core::workspace::BackupMode::Off {
            for (path, content) in saved_docs {
                let _ = self.backup.record_saved(&path, &content);
            }
        }
        // 正常退出已把有路径的修改全部落盘，清掉崩溃恢复草稿；
        // 取消保存路径或写盘失败时保留草稿，防止下次启动丢失现场。
        if written.is_some() {
            let _ = self.recovery.clear();
        }
        written.is_some()
    }

    /// 给未命名标签挑保存路径（退出确认用）。
    pub(super) fn pick_save_path(&self, i: usize) -> Option<PathBuf> {
        let mut dialog = rfd::FileDialog::new()
            .set_title("保存未保存的文档")
            .add_filter("Markdown", &["md", "markdown"])
            .set_file_name(format!("{}.md", self.tab_label(i)));
        if let Some(d) = self.root.clone().filter(|p| p.is_dir()) {
            dialog = dialog.set_directory(d);
        }
        dialog.save_file().map(with_md_ext)
    }

    /// 关闭有未保存修改的标签页前，弹出主题化「是否保存」确认窗。
    pub(super) fn close_tab_confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(i) = self.close_tab_confirm else {
            return;
        };
        if i >= self.tabs.len() {
            self.close_tab_confirm = None;
            return;
        }
        let name = self.unsaved_label(i);
        let choice = super::dialogs::exit_confirm::show_close_tab_confirm(ctx, &self.theme, &name);
        match choice {
            super::dialogs::exit_confirm::ExitConfirmChoice::None => {}
            super::dialogs::exit_confirm::ExitConfirmChoice::Cancel => {
                self.close_tab_confirm = None;
            }
            super::dialogs::exit_confirm::ExitConfirmChoice::Discard => {
                self.close_tab_confirm = None;
                self.close_tab_now(i);
            }
            super::dialogs::exit_confirm::ExitConfirmChoice::Save => {
                let prev = self.active;
                if i != self.active {
                    self.switch_tab(i);
                }
                self.save();
                let saved = i < self.tabs.len()
                    && !self.tab_dirty(i)
                    && self.tabs.get(i).is_some_and(|t| {
                        t.path.is_some() || t.state.as_ref().is_some_and(|s| s.doc.path.is_some())
                    });
                if saved {
                    self.close_tab_confirm = None;
                    self.close_tab_now(i);
                } else {
                    // 取消保存路径或写入失败：保留标签，回到原来的活动标签。
                    if prev < self.tabs.len() && prev != i {
                        self.switch_tab(prev);
                    }
                    self.close_tab_confirm = None;
                    self.home = false;
                }
            }
        }
    }

    /// 关闭窗口前的「有未保存文件」确认弹窗（自绘卡片，跟应用主题一致）。
    pub(super) fn exit_confirm(&mut self, ctx: &egui::Context) {
        let names: Vec<String> = self
            .unsaved_tabs()
            .iter()
            .map(|&i| self.unsaved_label(i))
            .collect();
        let choice = super::dialogs::exit_confirm::show_exit_confirm(ctx, &self.theme, &names);
        let save = choice == super::dialogs::exit_confirm::ExitConfirmChoice::Save;
        let discard = choice == super::dialogs::exit_confirm::ExitConfirmChoice::Discard;
        let cancel = choice == super::dialogs::exit_confirm::ExitConfirmChoice::Cancel;
        if save {
            if self.save_all_for_exit() {
                self.exit_dialog = false;
                self.force_quit = true;
                self.config.save();
                workspace::clear_cache();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                // 取消了路径选择或写入失败：收起弹窗，留在应用里。
                self.exit_dialog = false;
            }
        } else if discard {
            self.exit_dialog = false;
            self.force_quit = true;
            let _ = self.recovery.clear();
            self.config.save();
            workspace::clear_cache();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if cancel {
            self.exit_dialog = false;
        }
    }
}

/// 单个标签的恢复草稿是否到期：按字符数粗估体积（3–30 秒），
/// 避免千万字级文档每 3 秒在主线程全量序列化并 fsync 造成卡顿。
pub(super) fn recovery_due(
    now: u64,
    at: &HashMap<String, u64>,
    key: &str,
    approx_chars: usize,
) -> bool {
    let interval = 3u64 + (approx_chars / 262_144).min(9) as u64 * 3;
    now.saturating_sub(at.get(key).copied().unwrap_or(0)) >= interval
}

/// 恢复草稿的稳定标识：已命名文档用规范化路径哈希，未命名用标签 uid。
/// 不用 `doc.path` 本身是为了不污染「未命名 / 未落盘」的状态语义。
pub(super) fn doc_recovery_key(path: Option<&std::path::Path>, uid: Option<u64>) -> String {
    match path {
        Some(p) => markd_core::backup::doc_key_for_path(p),
        None => format!("untitled-{}", uid.unwrap_or(0)),
    }
}

/// 把配置里的三处代码字体选择同步给字体层。
///
/// 只在选择真的变了时才重新注册——`install` 要重扫全部字体目录并整份读入，
/// 每次配置改动都跑一遍会很慢。
pub(super) fn sync_code_fonts(ctx: &egui::Context, config: &Config) {
    let want = markd_core_font::fonts::CodeFontSelection {
        inline: config.code_font_inline.clone(),
        block: config.code_font_block.clone(),
        group: config.code_font_group.clone(),
    }
    .normalized();
    if want != markd_core_font::fonts::code_fonts() {
        markd_core_font::fonts::set_code_fonts(want);
        markd_core_font::fonts::install(ctx);
    }
}
