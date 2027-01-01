//! `eframe::App` 实现：每帧布局与窗口/终端/侧栏面板。

use super::*;

/// 侧栏当前该用多宽：文件树和大纲分开记，互不影响。
pub(super) fn sidebar_width_for(config: &Config, tab: SideTab) -> f32 {
    let raw = if tab == SideTab::Outline {
        config.outline_width
    } else {
        config.sidebar_width
    };
    raw.clamp(160.0, 900.0)
}

impl eframe::App for MarkdApp {
    /// 清屏色跟随主题：eframe 默认是近黑的 (12,12,12)，任何透传的区域都会显得发黑。
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.theme.bg.to_normalized_gamma_f32()
    }

    fn ui(&mut self, root_ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = root_ui.ctx().clone();
        // 下划线按钮 U 图标底线颜色：每帧与配置同步（启动首帧、设置页改色都立即生效）。
        let rgb = crate::ast::parse_hex_rgb(&self.config.underline_color_hex())
            .unwrap_or([0x11, 0x18, 0x27]);
        super::toolbar_reference_icons::set_underline_accent(
            &ctx,
            egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
        );
        // 关闭窗口（红绿灯、Cmd+Q、菜单退出）前先拦一道：有未保存的修改就弹确认框，
        // 而不是像以前那样直接写盘或悄悄丢掉。「不保存」会把 force_quit 置位，下一帧放行。
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if needs_exit_confirm(self.force_quit, close_requested, self.unsaved_tabs().len()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.exit_dialog = true;
        } else if close_requested {
            // 没有未保存文件（或已确认放弃）时窗口会直接关闭，不再经过 exit_confirm。
            // 在这条路径上清缓存与恢复草稿，覆盖所有直接退出方式；clear 幂等，
            // 与 exit_confirm 里的调用重复也无害。
            workspace::clear_cache();
            let _ = self.recovery.clear();
        }
        self.terminal.poll();
        // 超大文档后台加载：推进进度条，完成后把标签页挂进编辑器。
        self.poll_document_load(&ctx);
        // macOS Finder「打开方式 Markd」/ 双击关联文件：Apple Event 路径在下一帧打开。
        self.handle_macos_open_files(&ctx);
        // 消费 macOS 原生菜单栏产生的命令。
        let pending: Vec<Command> = match self.menu_queue.lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(_) => Vec::new(),
        };
        for c in pending {
            self.execute(c, &ctx);
        }
        // 窗口后端的全屏状态回报同步（用户点系统绿灯 / 快捷键进出全屏也要跟上）。
        self.sync_fullscreen(&ctx);
        // 「跟随系统」：系统深浅档一变就重算主题（配色表只认浅色/深色两档）。
        let dark = matches!(ctx.system_theme(), Some(egui::Theme::Dark));
        if dark != self.system_dark {
            self.system_dark = dark;
            if self.config.theme_follow_system {
                self.rebuild_theme();
            }
        }
        if self.theme_dirty {
            self.theme.apply(&ctx);
            self.theme_dirty = false;
        }
        // 后台算完的链接图回填（启动时不再同步扫盘）。
        if let Some(rx) = self.link_rx.take() {
            match rx.try_recv() {
                Ok(m) => self.link_docs = m,
                Err(std::sync::mpsc::TryRecvError::Empty) => self.link_rx = Some(rx),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        // 图床上传完成：把本地图片链接替换成公网 URL。
        self.poll_image_uploads(&ctx);
        self.poll_clipboard_image_saves(&ctx);
        self.poll_local_image_optimizes(&ctx);
        self.poll_image_slim_jobs(&ctx);
        // Base64 内联切换完成：把文档里的旧链接替换成 data URI / 本地路径。
        self.poll_image_inline_jobs(&ctx);
        // 外部图片链接后台健康检查结果回收；并把失效状态发布给渲染层画红框徽标。
        self.poll_image_health(&ctx);
        self.tick_image_health(&ctx);
        self.publish_image_health(&ctx);
        // 账号后台任务（登录 / 注册 / 刷新 / 退出）完成回填。
        self.account_poll(&ctx);
        // 个人中心：「账号与设备」页登录设备列表的后台拉取 / 下线结果回收。
        self.profile_poll(&ctx);
        // 会员体系：权益快照 / 套餐 / 订单 / 兑换 / 收银台后台任务回收。
        self.membership_poll(&ctx);
        // 许可心跳：到期续期、回收签名凭证、更新许可状态与企业能力门控。
        self.license_poll(&ctx);
        // 远程附件下载完成：摘掉卡片的「下载中…」并打开文件。
        self.poll_file_downloads(&ctx);
        // 云文件（FTP）后台线程事件。双击打开的远程 .md 下载完成后自动开成标签页。
        self.home_ftp.poll(&ctx);
        // 云文件（光压网盘 / 光鸭云盘）后台线程事件。
        self.home_guangyapan.poll(&ctx);
        // Markd 云盘：注入登录态、对齐当前云盘、消化同步 / 秒开事件。
        self.cloud_poll(&ctx);
        if let Some(path) = self.home_ftp.take_pending_open() {
            let mut cfg_changed = false;
            // 远程文档打开后同样进入即时渲染编辑视图；侧栏由 open_file 按三态落位。
            if self.config.source_mode {
                self.config.source_mode = false;
                cfg_changed = true;
            }
            if cfg_changed {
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
        // Typst 一键安装：安装完成后自动记住绝对路径、复验并重试挂起的 PDF 导出。
        self.poll_pdf_engine_install(&ctx);
        // Pandoc 导出完成：进程在后台跑，完成时会主动 request_repaint 唤醒这一帧。
        if let Some(result) = self.pandoc.poll(&ctx) {
            match result {
                Ok(path) => {
                    self.status = format!("已用 Pandoc 导出：{}", path.display());
                    if self.config.export_open_after {
                        if let Err(e) = super::tabs::open_with_default_app(&path) {
                            self.status = format!("已导出，但打开失败：{e}");
                        }
                    }
                }
                Err(e) if e == crate::pandoc::CANCELLED => self.status.clear(),
                Err(e) => self.status = format!("Pandoc 导出失败：{e}"),
            }
        }
        // PDF 打印完成：与 Pandoc 同样走后台线程 + 代际取消。
        if let Some(result) = self.pdf.poll(&ctx) {
            match result {
                Ok(path) => {
                    self.status = format!("已导出 PDF：{}", path.display());
                    if self.config.export_open_after {
                        if let Err(e) = super::tabs::open_with_default_app(&path) {
                            self.status = format!("已导出，但打开失败：{e}");
                        }
                    }
                }
                Err(e) if e == crate::pdf::CANCELLED => self.status.clear(),
                Err(e) => self.status = format!("PDF 导出失败：{e}"),
            }
        }
        // 自研 PDF 完成回收：成功写状态并按设置打开，失败弹居中提示。
        if let Some(result) = self.self_pdf.poll(&ctx) {
            match result {
                Ok(path) => {
                    self.status = format!("已用自研引擎导出 PDF：{}", path.display());
                    if self.config.export_open_after {
                        if let Err(e) = super::tabs::open_with_default_app(&path) {
                            self.status = format!("已导出，但打开失败：{e}");
                        }
                    }
                }
                Err(e) => self.status = format!("自研 PDF 导出失败：{e}"),
            }
        }
        // PDF 导出进度 / 缺少浏览器提示显示时整窗阻塞：屏蔽键盘、文本、滚轮与拖放事件，
        // 只保留指针事件交给遮罩与提示上的按钮。Esc / Enter 用来关闭「缺少浏览器」提示。
        if self.pdf_modal_active() || self.self_pdf_modal_active() {
            if self.pdf_browser_prompt
                && ctx
                    .input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter))
            {
                self.pdf_browser_prompt = false;
                ctx.request_repaint();
            }
            if self.self_pdf.error.is_some()
                && ctx
                    .input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter))
            {
                self.self_pdf.error = None;
                ctx.request_repaint();
            }
            ctx.input_mut(|i| {
                i.events.retain(|e| {
                    matches!(
                        e,
                        egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. }
                    )
                });
                i.raw.dropped_files.clear();
                i.raw.hovered_files.clear();
            });
        }
        // 设置里的编辑器选项每帧同步到编辑器状态
        self.editor.tab_size = self.config.tab_size.max(1);
        self.editor.auto_pair = self.config.auto_pair;
        self.editor.margin_left = self.config.editor_margin_left;
        self.editor.margin_right = self.config.editor_margin_right;
        // 代码块工作台全局偏好注入渲染层（上下文内存，不走 RenderEnv 字段）。
        crate::render::set_code_prefs(
            &ctx,
            crate::render::CodePrefs {
                show_toolbar: self.config.code_show_toolbar,
                show_line_numbers: self.config.code_show_line_numbers,
                recent: self.config.code_recent_langs.clone(),
                marks: self.code_marks.clone(),
                wrap: self.config.code_wrap,
                shadow_scale: self.config.code_shadow_size.clamp(0.0, 200.0) / 100.0,
                fold_preview: self.config.code_fold_preview,
                fold_preview_lines: crate::workspace::clamp_code_fold_preview_lines(
                    self.config.code_fold_preview_lines,
                ),
                mask_enabled: self.config.code_mask_enabled,
                mask_auto: self.config.code_mask_auto,
            },
        );
        let profile_page = self.profile_page_active();
        let markd_ai_page = self.markd_ai_page_active();
        // 内置页面（个人中心 / MarkdAI）：不是文档编辑区，工具条 / 状态栏 / 侧栏等编辑态界面全部收起。
        let builtin_page = profile_page || markd_ai_page;
        // 工具条不可见 / 折叠 / 全屏 / 首页 / 内置页面时，边距悬浮面板不应继续悬在界面上。
        if self.home
            || builtin_page
            || self.fullscreen
            || !self.config.show_toolbar
            || self.toolbar_collapsed
        {
            self.margin_popup = None;
            self.scroll_sync_popup = None;
            self.inline_code_popup.close_now();
        }
        // 插入图片弹窗开着时，先把剪贴板截图/粘贴事件拦截到弹窗预览，避免漏进后台编辑器。
        self.intercept_image_dialog_paste(&ctx);
        // 粘贴代码时根据关键词特征猜测语言，弹出底部确认卡（用户确认才切换）。
        if self.config.code_guess_enabled
            && self.code_guess.is_none()
            && !self.home
            && !builtin_page
            && !self.config.source_mode
            && !self.formula_ocr.is_open()
            && !self.formula_studio.is_open()
        {
            let pasted = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Paste(t) if !t.trim().is_empty() => Some(t.clone()),
                    _ => None,
                })
            });
            if let Some(text) = pasted {
                if let Some(crate::ast::Block::Code { lang, .. }) =
                    self.doc.blocks.get(self.editor.active)
                {
                    if let Some(g) = crate::render::detect_language(&text) {
                        if g.ok && crate::render::canonical_lang(lang) != Some(g.lang) {
                            self.code_guess = Some(super::code_guess::CodeGuess {
                                idx: self.editor.active,
                                lines: text.lines().count().max(1),
                                created: ctx.input(|i| i.time),
                                guess: g,
                            });
                            ctx.request_repaint();
                        }
                    }
                }
            }
        }
        self.handle_shortcuts(&ctx);
        self.handle_dropped_files(&ctx);
        // `open_file` 等没有 ctx 的入口把拒绝提示暂存起来，这里统一弹出浮层提示。
        if let Some(msg) = self.pending_notice.take() {
            self.notify(&ctx, msg);
        }

        let ctx2 = ctx.clone();
        // 菜单栏固定在窗口最顶部（VS Code 风格的单行窄条），下方另起一条格式工具条。
        // macOS 下这一行就是自定义标题栏：锁死约 1 cm 高，红绿灯由下面的 range 垂直居中。
        // 全屏显示（WPS 式）：隐藏菜单栏 / 工具条 / 状态栏 / 侧栏 / 终端 / AI 面板，
        // 只留正文，右上角浮一个「退出全屏 · Esc」胶囊。
        let menu_bg = self.theme.panel;
        if !self.fullscreen {
            let menubar = egui::Panel::top("menubar")
                .exact_size(TITLEBAR_HEIGHT)
                // 去掉标题栏底部的横贯分隔线：活动标签要向下与功能区连成一体。
                .show_separator_line(false)
                .frame(egui::Frame::NONE.fill(menu_bg).inner_margin(4.0))
                .show(&mut *root_ui, |ui| self.menubar(ui, &ctx2));
            // 自定义标题栏：让系统红绿灯垂直居中于菜单栏这一行（非 macOS 为空操作）。
            let r = menubar.response.rect;
            frame.set_traffic_lights_position(&ctx, egui::Rangef::new(r.min.y, r.max.y), 12.0);
        }
        // 主界面只保留新建/打开、搜索和最近文档：工具条只在编辑态出现。
        if self.config.show_toolbar && !self.home && !builtin_page && !self.fullscreen {
            // 展开时 TOOLBAR_HEIGHT（122pt）：上半 42pt 选项卡，下半放功能胶囊，中间横线在 toolbar() 里画；
            // 折叠时只剩 TOOLBAR_RESERVED_HEIGHT 选项卡行（选项卡行最右侧的 chevron 切换）。
            let toolbar_h = if self.toolbar_collapsed {
                TOOLBAR_RESERVED_HEIGHT
            } else {
                TOOLBAR_HEIGHT
            };
            // 工具条底色与活动标签/正文一致（theme.bg），活动标签才能与其无缝相接。
            // 做成与侧栏/编辑区一致的圆角卡片；底部外留白为 0，下缘与主编辑区卡片顶边
            // 正好落在同一条线上（共用一条分隔线，不再出现两条平行线）。
            // 不加阴影：阴影会渗进相邻面板，边缘发灰，边界反而不清楚。
            // Frame 的 stroke 会把外框多撑 2px，因此描边不交给 Frame，而是在画完面板后
            // 贴着卡片矩形补一圈 Inside 描边，卡片高度才能严格等于 TOOLBAR_HEIGHT。
            let toolbar_pal = super::paint::ToolbarPalette::from_dark(self.theme.kind.is_dark());
            let toolbar_frame = egui::Frame::side_top_panel(&root_ui.style())
                .fill(toolbar_pal.card)
                .corner_radius(egui::CornerRadius::same(8))
                // 上下内/外留白都压到 0：工具条固定高度 122pt 原样落入卡片，
                // 卡片下缘才不会越过工具条面板高度、与主编辑区顶边重叠。
                .inner_margin(egui::Margin {
                    left: 8,
                    right: 8,
                    top: 0,
                    bottom: 0,
                })
                .outer_margin(egui::Margin {
                    left: 4,
                    right: 4,
                    top: 0,
                    bottom: 0,
                });
            let toolbar_panel = egui::Panel::top("toolbar")
                .exact_size(toolbar_h)
                .show_separator_line(false)
                .frame(toolbar_frame)
                .show(&mut *root_ui, |ui| self.toolbar(ui, &ctx2));
            let toolbar_rect = toolbar_panel.response.rect;
            // 外框改用像素对齐的实心圆角环带：epaint 的 rect_stroke 会在 1pt 线两侧
            // 羽化出半透明灰边，工具条边界看起来发虚；环带只靠 MSAA 抗锯齿，边缘利落。
            super::paint::paint_crisp_rounded_stroke(
                root_ui.painter(),
                toolbar_rect,
                8,
                1.0,
                toolbar_pal.card_border,
            );
        }
        let fullscreen = self.fullscreen;
        // bottom 必须先于 left 声明：bottom 只收窄父 Ui 的 y 轴，此时 x 仍是整窗宽度，
        // 状态栏才能横跨整个窗口；若放在 left 之后，x 起点会被推到侧栏右缘而只剩中央区域。
        // 主界面不显示底部状态栏，只有打开文档/新建标签页后才出现；可在「视图 → 状态栏」关闭。
        if !self.home && !builtin_page && !fullscreen && self.config.show_statusbar {
            egui::Panel::bottom("statusbar").show(&mut *root_ui, |ui| self.statusbar(ui, &ctx2));
        } else {
            // 状态栏隐藏时一并收起统计小窗，避免切回时残留旧浮层。
            self.status_stats.close();
        }
        // 终端面板：默认停靠在状态栏上方、横跨整窗；也支持右侧停靠与最大化/编辑区模式。
        // 高度 / 宽度由终端自己维护，拖上缘或左缘调整。
        if self.terminal.open && !fullscreen && !self.terminal.fills_editor() {
            let term_pal = crate::terminal::TermPalette::new(&self.theme);
            let term_frame = |pal: crate::terminal::TermPalette| {
                egui::Frame::NONE
                    .fill(pal.bg)
                    .stroke(egui::Stroke::new(1.0, pal.border))
                    .corner_radius(egui::CornerRadius::same(8))
                    .outer_margin(egui::Margin {
                        left: 4,
                        right: 4,
                        top: 0,
                        bottom: 0,
                    })
                    .inner_margin(egui::Margin::ZERO)
            };
            if self.terminal.is_right_docked() && self.terminal.collapsed {
                // 右侧停靠时收起：只保留顶部一行终端条，不再占满整列高度。
                egui::Panel::top("terminal_panel_right_collapsed")
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(term_frame(term_pal))
                    .exact_size(35.0)
                    .show(&mut *root_ui, |ui| self.terminal.ui(ui, &ctx2, &self.theme));
            } else if self.terminal.is_right_docked() {
                let max_w = (ctx.content_rect().width() - 260.0).clamp(260.0, 1200.0);
                let width = self.terminal.width.clamp(260.0, max_w);
                let panel = egui::Panel::right("terminal_panel_right")
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(term_frame(term_pal))
                    .exact_size(width)
                    .show(&mut *root_ui, |ui| self.terminal.ui(ui, &ctx2, &self.theme));
                let r = panel.response.rect;
                let handle = egui::Rect::from_min_max(
                    egui::pos2(r.min.x, r.min.y),
                    egui::pos2(r.min.x + 8.0, r.max.y),
                );
                #[allow(deprecated)]
                let resize_id = egui::Id::unique("terminal_resize_right");
                let drag = root_ui.interact(handle, resize_id, egui::Sense::drag());
                if drag.hovered() || drag.dragged() {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                if drag.dragged() {
                    self.terminal.width = (width - drag.drag_delta().x).clamp(260.0, max_w);
                }
            } else {
                let h = if self.terminal.collapsed {
                    35.0
                } else {
                    self.terminal.height.clamp(120.0, 600.0)
                };
                let panel = egui::Panel::bottom("terminal_panel")
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(term_frame(term_pal))
                    .exact_size(h)
                    .show(&mut *root_ui, |ui| self.terminal.ui(ui, &ctx2, &self.theme));
                let r = panel.response.rect;
                if !self.terminal.collapsed {
                    let handle = egui::Rect::from_min_max(
                        egui::pos2(r.min.x, r.min.y - 6.0),
                        egui::pos2(r.max.x, r.min.y + 6.0),
                    );
                    #[allow(deprecated)]
                    let resize_id = egui::Id::unique("terminal_resize");
                    let drag = root_ui.interact(handle, resize_id, egui::Sense::drag());
                    if drag.hovered() || drag.dragged() {
                        ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
                    }
                    if drag.dragged() {
                        self.terminal.height = (h - drag.drag_delta().y).clamp(120.0, 600.0);
                    }
                }
            }
        }
        // 主界面自带左侧功能栏，文档大纲/文件树不应再占一列；切回文档时按原设置恢复。
        if self.config.show_sidebar && !self.home && !builtin_page && !fullscreen {
            // 文件树与大纲分开记宽度：长标题需要更宽的一档，不该把文件栏一起撑大。
            // 0.37 的 `PanelState` 不会持久化尺寸，每帧传 `default_size` 会把拖动结果
            // 弹回去，所以这里关掉内置 resizable，改用 `exact_size` + 自绘分隔条。
            let show_outline = self.side_tab == SideTab::Outline;
            let outline_panel_active = show_outline && self.config.show_outline;
            let width = sidebar_width_for(&self.config, self.side_tab);
            // 大纲侧栏外容器是圆角卡片盒子：底色与主编辑区同步（浅色 #FFFFFF / 深色 #1E1E1E）+ 12pt 圆角 + 1pt 描边，
            // 左缘贴窗口左边、上/下与工具条和状态栏描边咬合、右缘与主编辑区留 3pt 小间隙；
            // 内部 header/list/footer 自己控制 16/10px 内边距；文件树沿用原样式。
            let panel_frame = if outline_panel_active {
                egui::Frame::NONE
                    .fill(sidebar::outline_bg_color(&self.theme))
                    .stroke(egui::Stroke::new(
                        1.0,
                        sidebar::outline_border_color(&self.theme),
                    ))
                    .corner_radius(egui::CornerRadius::same(12))
                    .outer_margin(egui::Margin {
                        // 左缘贴住窗口左边（卡片左边框即窗口左缘），上/下各外移 1pt
                        // 让 1pt 描边分别与工具条下缘、状态栏上缘描边重合为一条线（咬合）；
                        // 右缘只留 3pt 小间隙，与主编辑区卡片分开但贴近。
                        left: 0,
                        right: 3,
                        top: -1,
                        bottom: -1,
                    })
                    .inner_margin(egui::Margin {
                        left: 0,
                        right: 0,
                        top: 0,
                        bottom: 0,
                    })
            } else {
                egui::Frame::NONE
                    .fill(self.theme.bg)
                    .stroke(egui::Stroke::new(1.0, self.theme.border))
                    .corner_radius(egui::CornerRadius::same(8))
                    .outer_margin(egui::Margin {
                        left: 0,
                        right: 0,
                        top: -1,
                        bottom: -1,
                    })
                    .inner_margin(egui::Margin {
                        left: 8,
                        right: 0,
                        top: 6,
                        bottom: 4,
                    })
            };
            let panel = egui::Panel::left("sidebar")
                .resizable(false)
                .show_separator_line(false)
                .frame(panel_frame)
                .exact_size(width)
                .show(&mut *root_ui, |ui| self.sidebar(ui));

            let r = panel.response.rect;
            // 放在面板外侧，避免和侧栏滚动条抢同一块区域
            let handle = egui::Rect::from_min_max(
                egui::pos2(r.max.x, r.min.y),
                egui::pos2(r.max.x + 8.0, r.max.y),
            );
            #[allow(deprecated)]
            let resize_id = egui::Id::unique("sidebar_resize");
            let drag = root_ui.interact(handle, resize_id, egui::Sense::drag());
            if drag.hovered() || drag.dragged() {
                ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if drag.dragged() {
                let next = (width + drag.drag_delta().x).clamp(160.0, 900.0);
                if show_outline {
                    self.config.outline_width = next;
                } else {
                    self.config.sidebar_width = next;
                }
            }
            if drag.drag_stopped() {
                self.config.save();
            }
        }

        // 右侧 AI 助手面板：由工具条「AI助手」按钮开关，
        // 左缘自绘可拖动分隔条（内置 resizable 在 0.37 不持久化尺寸，每帧会弹回）。
        if !self.ai_panel_open && self.acp.has_streaming_work() {
            self.cancel_acp_stream_if_active();
        }
        if !self.markd_ai_page_active() && self.markd_ai_acp.has_streaming_work() {
            self.cancel_markd_ai_stream_if_active();
        }
        if self.ai_panel_open && !fullscreen {
            const AI_PANEL_MIN_WIDTH: f32 = 240.0;
            const AI_PANEL_MAX_WIDTH: f32 = 800.0;
            // 至少给主编辑区留 240pt，避免小窗口里把正文完全挤没。
            let max_width =
                (ctx.content_rect().width() - 240.0).clamp(AI_PANEL_MIN_WIDTH, AI_PANEL_MAX_WIDTH);
            let width = self
                .config
                .ai_panel_width
                .clamp(AI_PANEL_MIN_WIDTH, max_width);
            let panel = egui::Panel::right("ai_panel")
                .resizable(false)
                // 与左侧大纲、主编辑区保持同一套圆角卡片语言。
                .show_separator_line(false)
                .frame(
                    egui::Frame::NONE
                        .fill(self.theme.bg)
                        .stroke(egui::Stroke::new(1.0, self.theme.border))
                        .corner_radius(egui::CornerRadius::same(8))
                        .outer_margin(egui::Margin {
                            // 左缘贴住主编辑区，由主编辑区 -1pt 外移让两张卡片的描边重合。
                            left: 0,
                            right: 4,
                            // 上缘上移 1pt，让 1pt 描边与工具条下缘描边重合为一条细线。
                            top: -1,
                            // -1 抵消 Frame 描边占掉的 1pt，让卡片下缘正好贴到状态栏上缘的线上。
                            bottom: -1,
                        })
                        .inner_margin(egui::Margin {
                            left: 12,
                            right: 12,
                            top: 10,
                            bottom: 10,
                        }),
                )
                .exact_size(width)
                .show(&mut *root_ui, |ui| self.ai_panel(ui));

            let r = panel.response.rect;
            // 把手骑在卡片左缘（外留白 4pt 之后），左右各 4pt：比内置细线更好点中，也不挡输入框。
            let handle = egui::Rect::from_min_max(
                egui::pos2(r.min.x, r.min.y),
                egui::pos2(r.min.x + 8.0, r.max.y),
            );
            #[allow(deprecated)]
            let resize_id = egui::Id::unique("ai_panel_resize");
            let drag = root_ui.interact(handle, resize_id, egui::Sense::drag());
            if drag.hovered() || drag.dragged() {
                ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if drag.dragged() {
                // 面板在右侧：向左拖（delta.x < 0）变宽。
                self.config.ai_panel_width =
                    (width - drag.drag_delta().x).clamp(AI_PANEL_MIN_WIDTH, max_width);
            }
            if drag.drag_stopped() {
                self.config.save();
            }
        }

        // 标签栏已整体移除：首页与新建按钮收进标题栏，页签切换走命令面板，
        // 关闭当前文档走标题栏的 ×。编辑区因此直接顶到工具条下面。

        // 阅读视图 / 终端 / 思维导图/Git 图弹窗持有键盘时编辑区进入只读：
        // 阅读视图只读浏览，退出阅读视图后恢复可编辑；弹窗场景则避免主编辑区抢回
        // 焦点，或把弹窗画布上的回车当成文档换行。
        self.editor.read_only = self.config.reading_view
            || self.terminal.has_focus()
            || self.mindmap_dialog.open
            || self.git_graph_dialog.open
            || self.table_dialog
            || self.formula_studio.is_open()
            || self.pdf.is_busy()
            || self.pdf_browser_prompt
            || self.self_pdf_modal_active()
            || self.self_pdf.dialog_open()
            || self.pdf_export_dialog.open
            || self.acp.is_streaming();
        let show_home = self.home;
        let show_profile = profile_page;
        let show_markd_ai = markd_ai_page;
        // CentralPanel 默认填充 panel_fill（浅色 #F3F3F3），编辑区应是正文色：
        // 复现 egui 0.37 Frame::central_panel（inner_margin 8），仅把底色换成 theme.bg（浅色 #FFFFFF）。
        // 编辑态再做成与左侧大纲一致的圆角卡片（8pt 圆角 + 1pt 细描边，不加阴影：
        // 阴影会渗进工具条与状态栏，编辑区四周发灰，边界反而模糊）；
        // 主界面保持原来的整块布局，不受影响。
        // 编辑态左侧不留 8pt 内边距：行号栏本身定位就是 1.4cm，正文紧贴栏右缘，
        // 这样正文到主编辑区左边框的距离正好是 1.4cm；首页仍保留四边 8pt 留白。
        let inner_margin = if show_home {
            egui::Margin::same(8)
        } else if show_profile || show_markd_ai {
            // 个人中心 / MarkdAI：顶栏通栏贴边（自绘标题栏 + 底边细线），内容区自己控制留白。
            egui::Margin::same(0)
        } else if self.terminal.fills_editor() && !fullscreen {
            // 终端接管编辑区（最大化 / 移到编辑区）：内边距收到 1pt，让自绘卡片铺满。
            egui::Margin::same(1)
        } else {
            egui::Margin {
                left: 0,
                right: 8,
                top: 8,
                bottom: 8,
            }
        };
        let mut central_frame = egui::Frame::new()
            .inner_margin(inner_margin)
            // 首页整块用页面底色（比卡片深一档），三块卡片才有层次；编辑态仍是正文底色。
            .fill(if show_home {
                super::home::home_page_color(&self.theme)
            } else if show_profile {
                super::profile::profile_page_color(&self.theme)
            } else if show_markd_ai {
                super::markd_ai::markd_ai_page_color(&self.theme)
            } else if self.terminal.fills_editor() && !fullscreen {
                crate::terminal::TermPalette::new(&self.theme).bg
            } else {
                self.theme.bg
            });
        if !show_home && !show_profile && !show_markd_ai && !fullscreen {
            central_frame = central_frame
                .stroke(egui::Stroke::new(1.0, self.theme.border))
                .corner_radius(egui::CornerRadius::same(8))
                .outer_margin(egui::Margin {
                    // 左缘始终贴住面板起点（不再外移 -1pt）：外移会让左边框被左侧栏的
                    // 裁剪区切掉而整条消失，主编辑区卡片就看不到左边框了。
                    left: 0,
                    // 右侧 AI 面板打开时右缘同样外移 1pt，与 AI 面板左边框重合；
                    // 没有 AI 面板时贴住窗口右缘，不再留 4pt 缝隙。
                    right: if self.ai_panel_open { -1 } else { 0 },
                    // 上缘上移 1pt，让 1pt 描边与工具条下缘描边重合为一条细线。
                    top: -1,
                    // -1 抵消 Frame 描边占掉的 1pt，让卡片下缘正好贴到状态栏上缘的线上。
                    bottom: -1,
                });
        }
        // 表格标题弹窗先于编辑区处理键盘事件：弹窗打开时 Enter / Esc 归弹窗，
        // 避免主编辑区先把回车吃掉导致「确定」「移除标题」不生效。
        if self.table_caption_dialog.is_some() {
            self.table_caption_dialog(&ctx);
        }
        // 块引用卡片要从 egui 临时数据里读全库索引导航：渲染编辑区前先按需重建并注入。
        self.sync_embed_index(&ctx);
        let mut central_rect = egui::Rect::NOTHING;
        let (event, actions, home_act) = egui::CentralPanel::default()
            .frame(central_frame)
            .show(&mut *root_ui, |ui| {
                central_rect = ui.max_rect();
                // 最大化 / 移到编辑区：终端直接接管主编辑区，编辑器本轮不渲染。
                if self.terminal.fills_editor() && !fullscreen {
                    self.terminal.ui(ui, &ctx, &self.theme);
                    return (EditorEvent::None, Vec::new(), None);
                }
                if show_home {
                    let actions: Vec<Action> = Vec::new();
                    let act = self.home_view(ui, &ctx);
                    return (EditorEvent::None, actions, act);
                }
                if show_profile {
                    let actions: Vec<Action> = Vec::new();
                    let act = self.profile_view(ui, &ctx);
                    return (EditorEvent::None, actions, act);
                }
                if show_markd_ai {
                    let actions: Vec<Action> = Vec::new();
                    let act = self.markd_ai_view(ui, &ctx);
                    return (EditorEvent::None, actions, act);
                }
                let mut actions = Vec::new();
                let base: Option<PathBuf> = self
                    .doc
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(|p| p.to_path_buf());
                let tab_key = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
                // 右下角跳转按钮可见时，把它的占位传给编辑器：空白点击 / 右键 / 折叠标题这些
                // 几何判定必须避开，否则点按钮会顺带把光标甩到文档末尾。
                let reserve = super::jump_buttons::reserve_rect(ui.max_rect());
                let mut guard: Option<egui::Rect> = None;
                if self.config.show_jump_button && self.jump_buttons.active() {
                    guard = Some(reserve);
                }
                for r in [
                    self.selbar.last_bar_rect,
                    self.selbar.last_pal_rect,
                    self.highlight_dialog.last_rect,
                ]
                .into_iter()
                .flatten()
                {
                    guard = Some(guard.map_or(r, |g| g.union(r)));
                }
                // 弹窗矩形只在它实际绘制的这一帧有效，下一帧由工具条重新写入。
                self.highlight_dialog.last_rect = None;
                self.editor.pointer_guard = guard;
                self.editor.table_bar_hidden = !self.config.table_quick_bar;
                self.editor.table_tab_nav_off = !self.config.table_tab_nav;
                crate::render::set_table_display(
                    &ctx,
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
                self.editor.code_wrap = self.config.code_wrap;
                self.editor.source_wrap = self.config.source_wrap;
                self.editor.show_minimap = self.config.show_minimap;
                self.editor.blank_marker_hidden = !self.config.show_blank_line_marker;
                let ev = editor::show_editor(
                    ui,
                    &mut self.doc,
                    &mut self.editor,
                    &self.theme,
                    &ctx,
                    &mut self.images,
                    base.as_deref(),
                    &self.outline,
                    self.config.source_mode,
                    self.config.focus_mode,
                    self.config.typewriter,
                    self.config.show_line_numbers,
                    tab_key,
                    &mut actions,
                );
                // 右下角悬浮跳转按钮（开头 ↔ 结尾自动切换）：点击后交给编辑器的
                // 平滑滚动动画，下面两帧起由 view.rs / source_mode.rs 逐帧推进。
                let (jump, jump_prefs_changed) = super::jump_buttons::show_jump_buttons(
                    ui,
                    ui.max_rect(),
                    super::jump_buttons::ScrollInfo {
                        offset: self.editor.scroll_offset,
                        content_h: self.editor.scroll_content_h,
                        viewport_h: self.editor.scroll_viewport_h,
                    },
                    &self.theme,
                    &mut self.config.show_jump_button,
                    &mut self.jump_buttons,
                );
                if jump_prefs_changed {
                    self.config.save();
                }
                if jump.to_start {
                    self.editor.scroll_to_top_req = true;
                }
                if jump.to_end {
                    self.editor.scroll_to_bottom_req = true;
                }
                (ev, actions, None)
            })
            .inner;

        // 全屏时右上角的「退出全屏 · Esc」胶囊（Foreground 层，不占正文布局）。
        if self.fullscreen {
            self.fullscreen_exit_button(&ctx);
        }

        if let Some(a) = home_act {
            match a {
                HomeAction::New => self.new_document(),
                HomeAction::OpenFile => self.execute(Command::OpenFileDialog, &ctx),
                HomeAction::Recent(p) => self.open_file(p),
                HomeAction::OpenWorkspace => self.activate_home_workspace(),
                HomeAction::WorkspaceSettings => self.open_workspace_settings(),
                HomeAction::OpenMarkdAi => self.open_markd_ai_tab(),
                HomeAction::OpenExternal(p) => match super::tabs::open_with_default_app(&p) {
                    Ok(()) => self.status = format!("已打开 {}", p.display()),
                    Err(e) => self.status = format!("打开失败：{e}"),
                },
                HomeAction::ToggleWorkspaceDir(p) => {
                    if !self.expanded.remove(&p) {
                        self.expanded.insert(p);
                    }
                    self.refresh_tree();
                }
                HomeAction::ClearRecent => {
                    self.config.recent.clear();
                    self.config.save();
                    self.status = "已清空最近打开记录".to_string();
                }
                HomeAction::OpenLocalFolder(nav) => self.activate_home_local_folder(nav),
                HomeAction::RefreshLocalFolder => {
                    self.activate_home_local_folder(self.home_nav);
                }
                HomeAction::ToggleStar(path) => {
                    let s = path.to_string_lossy().to_string();
                    if let Some(i) = self.config.starred.iter().position(|x| x == &s) {
                        self.config.starred.remove(i);
                        self.status = "已取消星标".to_string();
                    } else {
                        self.config.starred.retain(|x| x != &s);
                        self.config.starred.insert(0, s);
                        self.status = "已加星标".to_string();
                    }
                    self.config.save();
                }
                HomeAction::OpenTagDialog(path) => {
                    self.tag_dialog_path = Some(path);
                    self.tag_input.clear();
                }
                HomeAction::NewTag => {
                    self.new_tag_dialog = true;
                    self.new_tag_input.clear();
                }
                HomeAction::WorkspaceFileMenu(path, pos) => {
                    self.workspace_ctx_menu = Some((path, pos));
                    self.ctx_menu = None;
                    self.image_ctx_menu = None;
                    self.outline_ctx_menu = None;
                }
            }
        }

        match event {
            EditorEvent::Changed => self.on_changed(),
            EditorEvent::None => {}
        }
        // 用户点回了编辑区：把键盘焦点从终端交还，下一帧编辑区恢复可编辑。
        if self.editor.clicked && self.terminal.has_focus() {
            self.terminal.blur(&ctx);
        }
        self.editor.clicked = false;
        for a in actions {
            // 阅读视图只读：渲染态块上残留的编辑入口（任务勾选、语言切换、
            // 表格操作、删除确认、右键编辑菜单等）全部拦掉，只保留查看类动作。
            if self.config.reading_view && action_edits_document(&a) {
                self.readonly_blocks_edit();
                continue;
            }
            match a {
                Action::ToggleTask(i) => {
                    editor::toggle_task(&mut self.doc, i);
                    self.on_changed();
                }
                Action::ToggleListItem(i, ii) => {
                    editor::toggle_list_item_task(&mut self.doc, i, ii);
                    self.on_changed();
                }
                // 块左侧「+」：打开常用块快捷插入轻弹窗；再点同一个加号收起。
                Action::OpenBlockPlusMenu { block, anchor } => {
                    if self.config.reading_view {
                        self.block_plus = None;
                    } else if self.block_plus.as_ref().is_some_and(|st| st.block == block) {
                        self.block_plus = None;
                    } else {
                        self.ctx_menu = None;
                        self.editor.context_menu = None;
                        self.editor.context_menu_block = None;
                        self.image_ctx_menu = None;
                        self.outline_ctx_menu = None;
                        self.table_ctx_menu = None;
                        self.block_plus = Some(super::block_plus::BlockPlusMenuState::new(
                            block,
                            anchor,
                            ctx.input(|i| i.time),
                        ));
                    }
                }
                Action::OpenLink(url) => self.open_link(&url),
                // 点开附件卡片：本机直开，远程先后台下载（卡片随即显示「下载中…」）。
                Action::PreviewFile(url) => {
                    self.preview_attachment(&url, &ctx);
                    ctx.request_repaint();
                }
                Action::BookmarkClick(id) => {
                    self.open_bookmark_dialog(Some(id));
                }
                Action::BookmarkContextMenu(id, pos) => {
                    // 书签自己的右键菜单优先：清掉编辑区/图片/大纲本帧可能
                    // 同时记录的菜单，避免叠出两层。
                    self.editor.context_menu = None;
                    self.editor.context_menu_block = None;
                    self.image_ctx_menu = None;
                    self.outline_ctx_menu = None;
                    self.ctx_menu = None;
                    self.toc_ctx_menu = None;
                    self.table_ctx_menu = None;
                    self.bookmark_ctx_menu = Some((id, pos));
                }
                Action::TocContextMenu(idx, pos) => {
                    // 目录卡片右键菜单：清掉其它菜单，避免同一帧叠出多层。
                    self.editor.context_menu = None;
                    self.editor.context_menu_block = None;
                    self.image_ctx_menu = None;
                    self.outline_ctx_menu = None;
                    self.ctx_menu = None;
                    self.bookmark_ctx_menu = None;
                    self.table_ctx_menu = None;
                    self.toc_ctx_menu = Some((idx, pos));
                }
                Action::TableContextMenu(bi, ri, ci, pos) => {
                    // 表格单元格右键：清掉其它菜单，打开表格专用菜单。
                    self.editor.context_menu = None;
                    self.editor.context_menu_block = None;
                    self.image_ctx_menu = None;
                    self.outline_ctx_menu = None;
                    self.ctx_menu = None;
                    self.bookmark_ctx_menu = None;
                    self.toc_ctx_menu = None;
                    self.table_ctx_menu = Some((bi, ri, ci, pos));
                    let frame = ctx.cumulative_frame_nr();
                    ctx.memory_mut(|m| {
                        m.data
                            .insert_temp(egui::Id::unique("table_ctx_open_frame"), frame);
                    });
                }
                Action::CommentClick(id) => {
                    self.open_comment_manager_for(id);
                }
                Action::Jump(i) => {
                    self.editor.active = i.min(self.doc.blocks.len().saturating_sub(1));
                    self.editor.scroll_req = Some(self.editor.active);
                    self.editor.scroll_top = true;
                }
                Action::Notify(msg) => self.notify(&ctx, msg),
                Action::Caret(i, off) => {
                    self.editor.active = i;
                    self.editor.focus_req = Some(i);
                    self.editor.pending_caret = Some(off);
                }
                Action::CommitTagSpace(block) => {
                    if crate::editor::commit_wiki_tag_with_space(
                        &mut self.doc,
                        &mut self.editor,
                        block,
                    ) {
                        self.on_changed();
                        ctx.request_repaint();
                    }
                }
                Action::OpenTagPop {
                    block,
                    ordinal,
                    spec,
                    rect,
                } => {
                    self.open_tag_popup_for(block, ordinal, spec.as_deref(), rect, &ctx);
                }
                Action::TableCellClick(bi, ri, ci, end) => {
                    // 渲染态点了表格某个单元格：单元格热区已经消费了这次点击，
                    // 外层块的 `resp.clicked()` 往往拿不到，不能指望通用激活逻辑；
                    // 这里必须把活动块切到该表格，下一帧才会渲染可编辑的单元格
                    // （共用 TextEdit）并把焦点落到点击的那一格。
                    self.editor.active = bi.min(self.doc.blocks.len().saturating_sub(1));
                    self.editor.focus_req = Some(self.editor.active);
                    self.editor.last_cursor = 0;
                    self.editor.sel = None;
                    self.editor.last_sel = None;
                    self.editor.cross_sel = None;
                    self.editor.table_sel = None;
                    self.editor.table_text_sel = None;
                    self.editor.table_focus = Some((ri, ci));
                    self.editor.table_focus_caret = None;
                    self.editor.table_focus_range = None;
                    self.editor.table_focus_select_all = false;
                    self.editor.table_caret_end = end;
                    self.editor.clicked = true;
                    self.editor.editor_clicked = true;
                    // 记录最后命中的单元格：表格工具栏的行/列操作以此为基准。
                    ctx.memory_mut(|m| {
                        m.data
                            .insert_temp(egui::Id::unique(("table_cell_ref", bi)), (ri, ci));
                    });
                    ctx.request_repaint();
                }
                Action::TableOp(i, op) => {
                    let origin = self
                        .editor
                        .table_cell
                        .filter(|(b, _, _, _)| *b == i)
                        .map(|(_, r, c, _)| (r, c));
                    self.apply_table_operation(&ctx, i, op, origin);
                }
                Action::TableColumnWidths(i, widths) => {
                    if editor::apply_table_column_widths(&mut self.doc, i, &widths) {
                        self.on_changed();
                        ctx.request_repaint();
                    }
                }
                Action::TableOpAt(i, row, col, op) => {
                    self.apply_table_operation(&ctx, i, op, Some((row, col)));
                }
                Action::EditMindMap(i) => {
                    // 渲染块右上「编辑」：打开画布编辑器，确认后原地替换这个块。
                    self.open_mindmap_dialog_for(i);
                }
                Action::EditGitGraph(i) => {
                    // Git 图同理：打开独立事件编辑器，确认后原地替换。
                    self.open_git_graph_dialog_for(i);
                }
                Action::EditArchitecture(i) => {
                    // 架构图块右上「编辑」：把 @node/@edge 还原到画布继续改。
                    self.open_architecture_dialog_for(i);
                }
                Action::EditMermaid(i) => {
                    // Mermaid 块右上「编辑」：打开 Mermaid 工作室编辑态继续改。
                    self.open_mermaid_dialog_for(i);
                }
                Action::EditFormula(i) => {
                    // 块级数学 / 化学公式右上「编辑」：回填内容并打开公式工作室，确认后原地更新。
                    if let Some(crate::ast::Block::Math { tex, .. }) = self.doc.blocks.get(i) {
                        self.formula_studio.open_edit(i, tex);
                    }
                }
                Action::FormulaSetNumber(i, number) => {
                    // 公式块设置 →「显示编号 / 自定义编号」：把编号写入 TeX 的 `\tag{...}`。
                    if !self.readonly_blocks_edit()
                        && let Some(crate::ast::Block::Math { tex, .. }) =
                            self.doc.blocks.get(i).cloned()
                    {
                        let (clean, old_tag) = crate::render::split_tag(&tex);
                        let next_tag = number
                            .as_deref()
                            .map(str::trim)
                            .filter(|t| !t.is_empty())
                            .map(str::to_string);
                        if next_tag == old_tag {
                            // 编号内容未变化时不写撤销栈，也不触发重绘。
                        } else {
                            let md = if crate::render::is_chem_latex(&tex) {
                                crate::render::chem_markdown_block(
                                    &crate::render::unwrap_ce(&clean),
                                    next_tag.as_deref(),
                                )
                            } else {
                                crate::render::formula_markdown_block(&clean, next_tag.as_deref())
                            };
                            if !md.is_empty() {
                                self.doc.record();
                                self.doc.edit_block(i, &md);
                                self.on_changed();
                                self.status = match next_tag {
                                    Some(t) => format!("已设置公式编号 ({t})"),
                                    None => "已隐藏公式编号".to_string(),
                                };
                            }
                        }
                    }
                }
                Action::LiveTableSource(i, src) => {
                    if matches!(
                        self.doc.blocks.get(i),
                        Some(crate::ast::Block::LiveTable { .. })
                            | Some(crate::ast::Block::Diagram {
                                kind: crate::ast::DiagramKind::LiveTable,
                                ..
                            })
                    ) {
                        self.doc.record();
                        self.doc.edit_block(i, &src);
                        self.on_changed();
                    }
                }
                Action::AskDeleteBlock(i) => {
                    // 请求删除代码块 / 代码组 / 公式块：弹确认窗，确定才真正删除（取消不删）。
                    self.code_delete_confirm = Some(i);
                }
                Action::OpenYfmModal => {
                    self.open_yfm_modal(&ctx);
                }
                Action::EmbedRemove(i) => {
                    self.remove_embed_block(i);
                }
                Action::EmbedOpen(syntax) => {
                    self.jump_to_embed_source(&syntax);
                }
                Action::RemoveFrontMatter(i) => {
                    if matches!(
                        self.doc.blocks.get(i),
                        Some(crate::ast::Block::FrontMatter { .. })
                    ) {
                        self.doc.record();
                        if self.doc.blocks.len() > 1 {
                            self.doc.remove_block(i);
                            if self.editor.active >= self.doc.blocks.len() {
                                self.editor.active = self.doc.blocks.len().saturating_sub(1);
                            }
                        } else {
                            self.doc.edit_block(i, "");
                            self.editor.active = 0;
                        }
                        self.on_changed();
                        self.notify(&ctx, "已移除文档元数据".to_string());
                    }
                }
                Action::AskDeleteTable(i) => {
                    // 请求删除表格：同样先弹确认窗，避免误点丢数据。
                    self.table_delete_confirm = Some(i);
                }
                Action::OpenTableCaption(i) => {
                    if let Some(crate::ast::Block::Table { caption, .. }) = self.doc.blocks.get(i) {
                        self.table_caption_dialog =
                            Some(crate::app::dialogs::table_dialog::TableCaptionDialogState {
                                idx: i,
                                text: caption.clone(),
                                focus: true,
                            });
                        ctx.request_repaint();
                    }
                }
                Action::SetTableQuickBar(v) => {
                    self.config.table_quick_bar = v;
                    self.editor.table_bar_hidden = !v;
                    crate::render::set_table_bar_visible(&ctx, v);
                    self.config.save();
                    ctx.request_repaint();
                }
                Action::SetTableHScroll(v) => {
                    self.config.table_hscroll_over_five = v;
                    self.config.save();
                    crate::render::set_table_display(
                        &ctx,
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
                    ctx.request_repaint();
                }
                Action::ToggleCodeWrap => {
                    self.config.code_wrap = !self.config.code_wrap;
                    self.editor.code_wrap = self.config.code_wrap;
                    self.config.save();
                    ctx.request_repaint();
                }
                Action::SetCodeToolbar(v) => {
                    self.config.code_show_toolbar = v;
                    self.config.save();
                    ctx.request_repaint();
                }
                Action::SetCodeLineNumbers(v) => {
                    self.config.code_show_line_numbers = v;
                    self.config.save();
                    ctx.request_repaint();
                }
                Action::SetCodeFoldPreview(v) => {
                    self.config.code_fold_preview = v;
                    self.config.save();
                    ctx.request_repaint();
                }
                Action::SetCodeFoldPreviewLines(n) => {
                    self.config.code_fold_preview_lines =
                        crate::workspace::clamp_code_fold_preview_lines(n);
                    self.config.save();
                    ctx.request_repaint();
                }
                Action::ToggleCodeMark(i, line) => {
                    let entry = self.code_marks.entry(i).or_default();
                    if let Some(pos) = entry.iter().position(|l| *l == line) {
                        entry.remove(pos);
                    } else {
                        entry.push(line);
                        entry.sort_unstable();
                    }
                    if entry.is_empty() {
                        self.code_marks.remove(&i);
                    }
                    ctx.request_repaint();
                }
                Action::FoldAllCodes(fold) => {
                    let indices: Vec<usize> = self
                        .doc
                        .blocks
                        .iter()
                        .enumerate()
                        .filter_map(|(i, b)| {
                            matches!(
                                b,
                                crate::ast::Block::Code { .. }
                                    | crate::ast::Block::Diagram { .. }
                                    | crate::ast::Block::CodeGroup { .. }
                            )
                            .then_some(i)
                        })
                        .collect();
                    for i in indices {
                        if fold {
                            self.editor.folded.insert(i);
                        } else {
                            self.editor.folded.remove(&i);
                        }
                    }
                    if let Some(p) = &self.doc.path {
                        editor::save_folds(p, &self.doc, &self.editor.folded);
                    }
                    ctx.request_repaint();
                }
                Action::FoldAllTables(fold) => {
                    let indices: Vec<usize> = self
                        .doc
                        .blocks
                        .iter()
                        .enumerate()
                        .filter_map(|(i, b)| {
                            matches!(b, crate::ast::Block::Table { .. }).then_some(i)
                        })
                        .collect();
                    for i in indices {
                        if fold {
                            self.editor.folded.insert(i);
                        } else {
                            self.editor.folded.remove(&i);
                        }
                    }
                    if let Some(p) = &self.doc.path {
                        editor::save_folds(p, &self.doc, &self.editor.folded);
                    }
                    ctx.request_repaint();
                }
                Action::SetTableFoldPreview(v) => {
                    self.config.table_partial_display = v;
                    self.config.save();
                    crate::render::set_table_display(
                        &ctx,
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
                    ctx.request_repaint();
                }
                Action::SetTableFoldRows(n) => {
                    self.config.table_partial_rows = n.clamp(1, 50);
                    self.config.save();
                    crate::render::set_table_display(
                        &ctx,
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
                    ctx.request_repaint();
                }
                Action::OpenTableSettings => {
                    self.settings.open_table_settings(&ctx);
                }
                Action::TableExportCsv(i) => self.export_table_csv(i, &ctx),
                Action::ExportCodeImage(i, lang, code) => {
                    self.export_code_image(&ctx, i, &lang, &code)
                }
                Action::TableImportCsv(i) => self.import_table_csv(i, &ctx),
                Action::TableExportImage(i) => self.export_table_image(&ctx, i),
                // 跨块拖选已在 show_editor 帧末聚合进 cross_sel，不会到达这里
                Action::CrossDrag(..) => {}
                // 按下点的字符格同样在帧末聚合进 press_hit，不会到达这里
                Action::PressCell(..) => {}
                // 表格单元格拖选同样在帧末聚合成 table_sel，不会到达这里
                Action::TableDrag(..) => {}
                // 代码组切换标签：只改视图状态，不动文档。
                Action::CodeGroupTab(i, t) => {
                    self.editor.code_group_tab.insert(i, t);
                    ctx.request_repaint();
                }
                // 代码组换当前标签的语言：改写这一组的围栏 info 并重建源码。
                Action::CodeGroupLang(i, lang) => {
                    let tab = self.editor.group_tab(i);
                    if let Some(crate::ast::Block::CodeGroup { items, quote, .. }) =
                        self.doc.blocks.get(i).cloned()
                    {
                        let mut items = items;
                        let mut changed = false;
                        if let Some(it) = items.get_mut(tab)
                            && it.lang != lang
                        {
                            it.lang = lang;
                            changed = true;
                        }
                        if changed {
                            self.doc.record();
                            let src = crate::ast::code_group_source_quoted(&items, quote);
                            self.doc.edit_block(i, &src);
                            self.on_changed();
                        }
                    }
                }
                // 代码组新增一个语言标签：插在当前组右侧并激活，写完源码后直接进入编辑。
                Action::CodeGroupAddTab(i) => {
                    if let Some(crate::ast::Block::CodeGroup { items, quote, .. }) =
                        self.doc.blocks.get(i).cloned()
                    {
                        let mut items = items;
                        let cur = self.editor.group_tab(i).min(items.len().saturating_sub(1));
                        let next = (cur + 1).min(items.len());
                        items.insert(
                            next,
                            crate::ast::CodeGroupItem {
                                lang: String::new(),
                                code: String::new(),
                            },
                        );
                        self.doc.record();
                        self.doc
                            .edit_block(i, &crate::ast::code_group_source_quoted(&items, quote));
                        self.editor.code_group_tab.insert(i, next);
                        self.editor.active = i;
                        self.editor.focus_req = Some(i);
                        self.editor.caret_req = Some((i, 0));
                        self.editor.cross_sel = None;
                        self.editor.sel = None;
                        self.on_changed();
                    }
                }
                // 代码组删除当前语言标签：最低保留两个分组（与参考网页一致）。
                Action::CodeGroupRemoveTab(i) => {
                    if let Some(crate::ast::Block::CodeGroup { items, quote, .. }) =
                        self.doc.blocks.get(i).cloned()
                        && items.len() > 2
                    {
                        let tab = self.editor.group_tab(i).min(items.len() - 1);
                        let mut items = items;
                        items.remove(tab);
                        let next = tab.min(items.len() - 1);
                        self.doc.record();
                        self.doc
                            .edit_block(i, &crate::ast::code_group_source_quoted(&items, quote));
                        self.editor.code_group_tab.insert(i, next);
                        self.editor.caret_req = Some((i, 0));
                        self.on_changed();
                    }
                }
                // 双击选词 / 三击选整段 / Shift+点击扩选：同样在 show_editor 聚合
                Action::WordSel(..) | Action::BlockSel(..) | Action::ShiftClick(..) => {}
                Action::FoldToggle(i) => {
                    // 折叠/展开代码块、图表、代码组或表格：只改视图状态，不动文档。
                    if !self.editor.folded.insert(i) {
                        self.editor.folded.remove(&i);
                    }
                    // 有路径的文档立即把折叠状态写盘，关闭/重开不丢。
                    if let Some(p) = &self.doc.path {
                        editor::save_folds(p, &self.doc, &self.editor.folded);
                    }
                }
                Action::SetLang(i, lang) => {
                    let rebuilt = match self.doc.blocks.get(i) {
                        Some(crate::ast::Block::Code {
                            code,
                            source,
                            quote,
                            ..
                        }) => {
                            let fence = if source.as_str().contains("~~~") {
                                "~~~"
                            } else {
                                "```"
                            };
                            if *quote == 0 {
                                Some(format!("{}{}\n{}\n{}", fence, lang, code, fence))
                            } else {
                                // 引用内的代码块：换语言时保留每行的 `>` 前缀。
                                let p = ">".repeat(*quote);
                                let body: Vec<String> = code
                                    .split('\n')
                                    .map(|l| {
                                        if l.is_empty() {
                                            p.clone()
                                        } else {
                                            format!("{p} {l}")
                                        }
                                    })
                                    .collect();
                                Some(format!(
                                    "{p} {fence}{lang}\n{}\n{p} {fence}",
                                    body.join("\n")
                                ))
                            }
                        }
                        // 图表块：选回它自己的语言保持不变，选其它语言即转为普通代码块。
                        Some(crate::ast::Block::Diagram { kind, code, .. }) => {
                            let current = match *kind {
                                crate::ast::DiagramKind::MindMap => "mindmap",
                                crate::ast::DiagramKind::GitGraph => "gitgraph",
                                crate::ast::DiagramKind::Architecture => "architecture",
                                _ => "mermaid",
                            };
                            if lang == current {
                                None
                            } else {
                                Some(format!("```{}\n{}\n```", lang, code))
                            }
                        }
                        _ => None,
                    };
                    if let Some(src) = rebuilt {
                        self.doc.record();
                        self.doc.edit_block(i, &src);
                        self.on_changed();
                        self.status = format!(
                            "代码语言：{}",
                            if lang.is_empty() {
                                "Plain Text"
                            } else {
                                lang.as_str()
                            }
                        );
                    }
                    if let Some(id) = crate::render::canonical_lang(&lang) {
                        crate::render::push_recent_lang(&mut self.config.code_recent_langs, id);
                        self.config.save();
                    }
                    if self.code_guess.as_ref().is_some_and(|g| g.idx == i) {
                        self.code_guess = None;
                    }
                }
                Action::ImageContextMenu(block, no, url, pos) => {
                    // 图片自己的右键优先：编辑区本帧也会记录右键位置，清掉它避免两个菜单叠加。
                    self.editor.context_menu = None;
                    self.editor.context_menu_block = None;
                    self.table_ctx_menu = None;
                    self.image_ctx_menu = Some(ImageMenuTarget {
                        block,
                        no,
                        url,
                        pos,
                    });
                }
                Action::ResizeImage(bi, no, width) => {
                    // 拖动图片右下角缩放：把新宽度写成 `{width=N}` 属性。
                    // 拖动过程中每帧都会来，所以不记撤销栈（否则一次拖动几十步）。
                    if let Some(src) = resize_image_source(&self.doc, bi, no, width) {
                        self.doc.edit_block(bi, &src);
                        self.on_changed();
                    }
                }
            }
        }
        // 打开文章后编辑区右上角的「我的书签」小浮卡（4.5s 自动消失）。
        self.bookmark_tip_overlay(&ctx, central_rect);

        // 编辑区空白处的右键菜单：位置由编辑器在检测到空白右键时记录，
        // 这里统一绘制并分发菜单动作。
        self.editor_context_menu(&ctx);
        // 表格单元格右键菜单（插入行列 / 清空 / 对齐），与其它菜单互斥。
        self.table_context_menu(&ctx);
        // 正文书签标记的右键菜单（管理 / 删除），与编辑区菜单互斥。
        self.bookmark_context_menu(&ctx);
        // 目录卡片的右键菜单（折叠 / 展开全部 / 删除），同样与其它菜单互斥。
        self.toc_context_menu(&ctx);
        // 图片图注编辑弹窗。
        self.image_caption_dialog(&ctx);

        if std::env::var("MARKD_TRACE_FOCUS").is_ok() {
            eprintln!(
                "[state] home={} tabs={} active={} blocks={} focused={:?}",
                self.home,
                self.tabs.len(),
                self.active,
                self.doc.blocks.len(),
                ctx.memory(|m| m.focused())
            );
        }
        // 代码块 / 代码组 / 公式块删除确认弹窗：主题化卡片，确定才删除，取消不删。
        if let Some(idx) = self.code_delete_confirm {
            if idx >= self.doc.blocks.len() {
                self.code_delete_confirm = None;
            } else {
                let (title, message) = match self.doc.blocks.get(idx) {
                    Some(crate::ast::Block::CodeGroup { .. }) => (
                        "删除代码组",
                        "确定要删除这个代码组吗？删除后可以用撤销找回。",
                    ),
                    Some(crate::ast::Block::Math { tex, source })
                        if super::context::formula_block_is_chem(tex, source.as_str()) =>
                    {
                        (
                            "删除化学公式",
                            "确定要删除这个化学公式吗？删除后可以用撤销找回。",
                        )
                    }
                    Some(crate::ast::Block::Math { .. }) => (
                        "删除数学公式",
                        "确定要删除这个数学公式吗？删除后可以用撤销找回。",
                    ),
                    Some(crate::ast::Block::Div { tag, .. })
                        if crate::ast::callout_kind(tag).is_some() =>
                    {
                        (
                            "删除内容提示",
                            "确定要删除这个内容提示吗？删除后可以用撤销找回。",
                        )
                    }
                    _ => (
                        "删除代码块",
                        "确定要删除这个代码块吗？删除后可以用撤销找回。",
                    ),
                };
                match super::dialogs::delete_confirm::show_delete_confirm(
                    &ctx,
                    &self.theme,
                    "code_delete_confirm",
                    title,
                    message,
                    "确定删除",
                ) {
                    super::dialogs::delete_confirm::DeleteConfirmChoice::None => {}
                    super::dialogs::delete_confirm::DeleteConfirmChoice::Cancel => {
                        self.code_delete_confirm = None;
                    }
                    super::dialogs::delete_confirm::DeleteConfirmChoice::Confirm => {
                        self.doc.record();
                        // 只剩这一块时删成空段落，保证文档至少有一个块
                        if self.doc.blocks.len() <= 1 {
                            self.doc.edit_block(idx, "");
                        } else {
                            self.doc.remove_block(idx);
                        }
                        let n = self.doc.blocks.len();
                        self.editor.active = self.editor.active.min(n - 1);
                        self.on_changed();
                        self.code_delete_confirm = None;
                    }
                }
            }
        }
        // 表格删除确认弹窗：同一套主题化卡片，确定才删除，取消不删。
        if let Some(idx) = self.table_delete_confirm {
            if idx >= self.doc.blocks.len() {
                self.table_delete_confirm = None;
            } else {
                match super::dialogs::delete_confirm::show_delete_confirm(
                    &ctx,
                    &self.theme,
                    "table_delete_confirm",
                    "删除表格",
                    "确定要删除整张表格吗？删除后可以用撤销找回。",
                    "确定删除",
                ) {
                    super::dialogs::delete_confirm::DeleteConfirmChoice::None => {}
                    super::dialogs::delete_confirm::DeleteConfirmChoice::Cancel => {
                        self.table_delete_confirm = None;
                    }
                    super::dialogs::delete_confirm::DeleteConfirmChoice::Confirm => {
                        // 保留原有「整表变成空段落」的删除语义，只是多了确认步骤。
                        editor::apply_table_op(&mut self.doc, idx, editor::TableOp::Delete);
                        self.editor.table_draft = None;
                        self.editor.table_focus = None;
                        self.on_changed();
                        self.table_delete_confirm = None;
                    }
                }
            }
        }
        self.selection_bar_overlay(&ctx, central_rect, show_home || show_markd_ai);
        self.inline_proposal_overlay(&ctx, central_rect, show_home || show_markd_ai);
        self.inline_code_popup_overlay(&ctx);
        self.show_toast(&ctx);
        self.workspace_context_menu(&ctx);
        self.workspace_upload_window(&ctx);
        self.windows(&ctx);
        self.emoji_picker_overlay(&ctx);
        self.block_plus_overlay(&ctx);
        self.tag_popup_overlay(&ctx);
        self.poll_font_color_eyedropper_capture(&ctx);
        self.font_color_eyedropper_overlay(&ctx);
        toolbar_tip::show(&ctx);
        // 高级选项卡三个公式按钮的模态弹窗（行内 / 代码块 / 化学），盖在所有浮层之上。
        match super::formula_studio::show(
            &ctx,
            &mut self.formula_studio,
            &self.theme,
            &mut self.formula_cache,
            self.completion.formula_ghost_slot(),
        ) {
            super::formula_studio::StudioOutcome::Close => self.formula_studio.close(),
            super::formula_studio::StudioOutcome::Inline(tex) => {
                self.formula_studio.close();
                if self.readonly_blocks_edit() {
                    return;
                }
                editor::insert_template(&mut self.doc, &mut self.editor, &format!("${tex}$"));
                self.on_changed();
                self.status = "已插入行内公式".to_string();
            }
            super::formula_studio::StudioOutcome::Block(md) => {
                let target = self.formula_studio.edit_target();
                self.formula_studio.close();
                if self.readonly_blocks_edit() {
                    return;
                }
                if let Some(i) = target.filter(|i| {
                    matches!(
                        self.doc.blocks.get(*i),
                        Some(crate::ast::Block::Math { .. })
                    )
                }) {
                    // 编辑已有公式块：原地替换，不新增块。
                    self.doc.record();
                    self.doc.edit_block(i, &md);
                    self.on_changed();
                    self.status = "已更新数学公式".to_string();
                } else {
                    editor::insert_template(&mut self.doc, &mut self.editor, &md);
                    self.on_changed();
                    self.status = "已插入数学公式".to_string();
                }
            }
            super::formula_studio::StudioOutcome::Chem(md) => {
                let target = self.formula_studio.edit_target();
                self.formula_studio.close();
                if self.readonly_blocks_edit() {
                    return;
                }
                if let Some(i) = target.filter(|i| {
                    matches!(
                        self.doc.blocks.get(*i),
                        Some(crate::ast::Block::Math { .. })
                    )
                }) {
                    self.doc.record();
                    self.doc.edit_block(i, &md);
                    self.on_changed();
                    self.status = "已更新化学公式".to_string();
                } else {
                    editor::insert_template(&mut self.doc, &mut self.editor, &md);
                    self.on_changed();
                    self.status = "已插入化学公式".to_string();
                }
            }
            super::formula_studio::StudioOutcome::None => {}
        }
        // 「高级 → 公式识别」模态弹窗：图片转 LaTeX，盖在所有常规浮层之上。
        match markd_formula_ocr::show(
            &ctx,
            &mut self.formula_ocr,
            &self.theme,
            &mut self.formula_cache,
        ) {
            Some(markd_formula_ocr::OcrOutcome::Insert { latex, mode }) => {
                self.formula_ocr.close();
                if self.readonly_blocks_edit() {
                    return;
                }
                let template = match mode {
                    markd_formula_ocr::InsertMode::Block => format!("$$\n{latex}\n$$"),
                    markd_formula_ocr::InsertMode::Inline => format!("${latex}$"),
                };
                editor::insert_template(&mut self.doc, &mut self.editor, &template);
                self.on_changed();
                self.status = match mode {
                    markd_formula_ocr::InsertMode::Block => {
                        "已插入识别公式（独立公式块）".to_string()
                    }
                    markd_formula_ocr::InsertMode::Inline => {
                        "已插入识别公式（行内公式）".to_string()
                    }
                };
            }
            None => {}
        }
        // 粘贴代码语言识别确认卡（底部居中，20s 自动消失）。
        match super::code_guess::show(&ctx, &self.theme, &mut self.code_guess) {
            super::code_guess::GuessOutcome::Apply => {
                if self.config.reading_view {
                    self.code_guess = None;
                    self.readonly_blocks_edit();
                } else if let Some(g) = self.code_guess.take() {
                    self.apply_guessed_code_lang(g.idx, g.guess.lang);
                }
            }
            super::code_guess::GuessOutcome::Dismiss => {}
            super::code_guess::GuessOutcome::None => {}
        }
        // 文章上下文自动补全：每帧消费后台 ACP 事件、按防抖触发补全并维护幽灵文字。
        // 仅在真实的文档编辑界面（非首页 / 个人中心 / 阅读视图）激活。
        let completion_active =
            !self.home && !builtin_page && !self.config.reading_view && !self.fullscreen;
        if self.formula_studio.take_ghost_accepted() {
            let now = ctx.input(|i| i.time);
            self.completion.on_formula_accepted(now);
        }
        let formula_snapshot = self.formula_studio.completion_snapshot();
        self.completion.tick_with_formula(
            &ctx,
            &self.doc,
            &mut self.editor,
            completion_active,
            formula_snapshot,
        );
        self.auto_save();
        self.auto_backup(&ctx);
        self.auto_recovery();
        // TEMP 调试：模拟「在首页点新建文档」——CentralPanel 之后再建，下一帧才渲染编辑器
        if std::env::var("MARKD_AUTO_NEW").as_deref() == Ok("2") {
            self.frame_count += 1;
            if self.frame_count == 2 {
                self.new_document();
            }
        }
        // 加载进度浮层放在最上层：盖住全部面板并拦截点击。
        self.show_document_loading_overlay(&ctx);
        // PDF 导出进度 / 缺少浏览器提示同样置于最上层并阻塞主窗口。
        self.show_pdf_export_overlay(&ctx);
        // 自研 PDF 进度 / 失败提示同样在最上层阻塞主窗口。
        self.show_self_pdf_overlay(&ctx);
    }
}

/// 阅读视图下会修改文档或进入编辑态的编辑区动作：统一拦截，查看/跳转/复制类动作放行。
fn action_edits_document(a: &Action) -> bool {
    matches!(
        a,
        Action::ToggleTask(_)
            | Action::ToggleListItem(_, _)
            | Action::Caret(..)
            | Action::TableCellClick(..)
            | Action::TableOp(..)
            | Action::TableOpAt(..)
            | Action::TableColumnWidths(..)
            | Action::TableContextMenu(..)
            | Action::TableImportCsv(..)
            | Action::OpenTableCaption(..)
            | Action::LiveTableSource(..)
            | Action::AskDeleteBlock(..)
            | Action::AskDeleteTable(..)
            | Action::RemoveFrontMatter(..)
            | Action::OpenYfmModal
            | Action::EmbedRemove(..)
            | Action::OpenTagPop { .. }
            | Action::EditMindMap(..)
            | Action::EditGitGraph(..)
            | Action::EditArchitecture(..)
            | Action::EditMermaid(..)
            | Action::EditFormula(..)
            | Action::FormulaSetNumber(..)
            | Action::CodeGroupLang(..)
            | Action::CodeGroupAddTab(..)
            | Action::CodeGroupRemoveTab(..)
            | Action::SetLang(..)
            | Action::ImageContextMenu(..)
            | Action::ResizeImage(..)
            | Action::BookmarkContextMenu(..)
            | Action::TocContextMenu(..)
            | Action::BookmarkClick(..)
            | Action::CommentClick(..)
    )
}

impl MarkdApp {
    /// 应用粘贴代码识别出的语言：只改写该代码块的围栏 info，并推入最近使用。
    fn apply_guessed_code_lang(&mut self, idx: usize, lang: &str) {
        if self.readonly_blocks_edit() {
            return;
        }
        let rebuilt = match self.doc.blocks.get(idx) {
            Some(crate::ast::Block::Code {
                code,
                source,
                quote,
                ..
            }) => {
                let fence = if source.as_str().contains("~~~") {
                    "~~~"
                } else {
                    "```"
                };
                if *quote == 0 {
                    Some(format!("{fence}{lang}\n{code}\n{fence}"))
                } else {
                    let p = ">".repeat(*quote);
                    let body: Vec<String> = code
                        .split('\n')
                        .map(|l| {
                            if l.is_empty() {
                                p.clone()
                            } else {
                                format!("{p} {l}")
                            }
                        })
                        .collect();
                    Some(format!(
                        "{p} {fence}{lang}\n{}\n{p} {fence}",
                        body.join("\n")
                    ))
                }
            }
            _ => None,
        };
        if let Some(src) = rebuilt {
            self.doc.record();
            self.doc.edit_block(idx, &src);
            self.on_changed();
            if let Some(id) = crate::render::canonical_lang(lang) {
                crate::render::push_recent_lang(&mut self.config.code_recent_langs, id);
                self.config.save();
            }
            let name = crate::render::lang_meta(lang).name;
            self.status = format!("代码语言：{name}");
        }
    }
}
