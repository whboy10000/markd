use super::*;

/// 代码块悬浮操作盒的测试 trace（`CODE_ACT_TRACE` / `CODE_LANG_TRACE`）是全局 Mutex，
/// 测试会先 clear 再按线程 ID 读取记录；并行执行时互相 clear 会导致随机失败与锁中毒。
/// 所有访问这两个 trace 的测试必须持有这把锁。
pub(super) static TRACE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 标题栏 + 工具条占据窗口顶部；正文从这条线以下开始。
pub(super) const TOP_BARS_HEIGHT: f32 = TITLEBAR_HEIGHT + TOOLBAR_HEIGHT;

pub(super) const EDITOR_TOP: f32 = TOP_BARS_HEIGHT + 5.0;

/// 下半区盒子按钮的起始位置，用来把功能区选项卡文字排除在工具按钮之外。
pub(super) const TOOLBOX_AREA_TOP: f32 = TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT + 3.0;

/// 图片模式测试用的临时文档 + 一张「图片」（内容无所谓，插图只复制字节）。
pub(super) fn temp_image_doc(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("markd-mode-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let doc = dir.join("note.md");
    let src = dir.join("pic.png");
    std::fs::write(&doc, "").unwrap();
    std::fs::write(&src, b"fake-png").unwrap();
    (doc, src)
}

/// 造一个标签：原内容 src，改成 edited 后处于脏状态；path 为 None 表示未命名。
pub(super) fn dirty_tab(src: &str, edited: &str, path: Option<PathBuf>) -> Tab {
    let mut doc = Document::new(src, path.clone());
    doc.edit_block(0, edited);
    assert!(doc.dirty);
    Tab {
        uid: 0,
        kind: TabKind::Document,
        path,
        seq: 1,
        state: Some(TabState {
            doc,
            editor: EditorState::default(),
            outline: Vec::new(),
            stats: Default::default(),
        }),
    }
}

/// 造一个干净的（没改过）标签。
pub(super) fn clean_tab(src: &str, path: PathBuf) -> Tab {
    Tab {
        uid: 0,
        kind: TabKind::Document,
        path: Some(path.clone()),
        seq: 1,
        state: Some(TabState {
            doc: Document::new(src, Some(path)),
            editor: EditorState::default(),
            outline: Vec::new(),
            stats: Default::default(),
        }),
    }
}

/// 构造一个最小化的真实 MarkdApp：不装 macOS 原生菜单、不读用户配置和
/// 快照目录，其余字段与 MarkdApp::new 相同，用来在测试里驱动
/// `eframe::App::ui` 这条真实的完整帧路径（含终端面板 / read_only 逻辑）。
/// 给测试用 App 注入一份会员权益缓存（`pro=true` 为有效专业版会员，`false` 为免费版）。
///
/// 不联网、不写磁盘：直接构造 `EntitlementCache` 塞进 `MarkdApp::membership.cache`，
/// 供工具栏 / 导出等门控路径测试使用。测试若之后登录真实账号，`membership_poll`
/// 会按账号变化自动重置这份缓存。
pub(super) fn grant_test_membership(app: &mut MarkdApp, pro: bool) {
    let mut snap = markd_auth::MembershipSnapshotDto {
        server_time: "2026-12-31T00:00:00Z".into(),
        user_id: 1,
        tier: if pro { "pro".into() } else { "free".into() },
        state: if pro { "active".into() } else { "free".into() },
        plan_code: pro.then(|| "pro_monthly".into()),
        plan_name: pro.then(|| "专业版 · 月付".into()),
        expires_at: pro.then(|| "2027-01-30T00:00:00Z".into()),
        auto_renew: pro,
        ..Default::default()
    };
    if pro {
        for key in ["export.pdf", "export.image.no_watermark", "ai.assistant"] {
            snap.features.push(markd_auth::FeatureStateDto {
                feature_key: key.into(),
                name: key.into(),
                kind: "boolean".into(),
                enabled: true,
                source: "plan".into(),
                ..Default::default()
            });
        }
    }
    let mut free = markd_auth::PlanDto {
        code: "free".into(),
        tier: "free".into(),
        name: "免费版".into(),
        ..Default::default()
    };
    free.features.push(markd_auth::PlanFeatureDto {
        feature_key: "export.pdf".into(),
        name: "PDF 无水印导出".into(),
        kind: "boolean".into(),
        enabled: false,
        ..Default::default()
    });
    let plans = markd_auth::PlansResponse {
        channels: vec!["mock".into()],
        plans: vec![free],
        ..Default::default()
    };
    let cache = markd_auth::EntitlementCache::from_snapshot("http://test.local", snap, &plans);
    app.membership.cache = Some(cache);
}

pub(super) fn test_app() -> MarkdApp {
    let mut config = Config::default();
    // 首次启动默认隐藏工具条；测试需要点击工具条按钮，这里显式打开。
    config.show_toolbar = true;
    let mut theme = Theme::get(config.theme);
    theme.body = config.font_size;
    theme.mono = config.font_size;
    let doc = Document::new("", None);
    let stats_cache = doc.stats();
    let cloud = markd_ui_cloud::CloudUiState::new(&config);
    MarkdApp {
        stats: WritingStats::new(stats_cache.words),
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
        live_table_picker: Default::default(),
        images: crate::render::ImageCache::new(),
        icons: crate::icons::IconCache::default(),
        root: None,
        tree: Vec::new(),
        home_tree_root: None,
        home_tree: Vec::new(),
        expanded: HashSet::new(),
        outline: Vec::new(),
        side_tab: SideTab::Files,
        outline_folded: HashSet::new(),
        menu: None,
        workspace_input: String::new(),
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
        home_tag_filter: None,
        home_nav: 0,
        home_rail_width: 0.0,
        home_ftp: home_ftp::FtpUiState::default(),
        home_guangyapan: home_guangyapan::GuangyaUiState::default(),
        cloud,
        cloud_drop_choice: None,
        workspace_ctx_menu: None,
        workspace_upload_dialog: home_upload::WorkspaceUploadDialog::default(),
        message_drawer_open: false,

        account: crate::app::tests::test_account_ui(),
        profile: Default::default(),
        membership: membership::MembershipUi::default(),
        license: license::LicenseUi::disabled(),
        palette: Palette::default(),
        search: SearchPanel::default(),
        find: FindPanel::default(),
        graph: GraphPanel::default(),
        backup: crate::app::dialogs::backup::BackupUi::disabled_for_tests(),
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
        table_dialog: false,
        table_caption_text: String::new(),
        table_picker_rows: 4,
        table_picker_cols: 3,
        table_picker_anchor: None,
        table_picker_rect: None,
        table_picker_just_opened: false,
        table_caption_dialog: None,
        link_dialog: Default::default(),
        anchor_dialog: Default::default(),
        bookmark_dialog: Default::default(),
        bookmark_tip_pending: false,
        bookmark_tip_count: 0,
        bookmark_tip_items: Vec::new(),
        bookmark_tip_until: None,
        video_dialog: Default::default(),
        attachment_dialog: Default::default(),
        image_dialog: Default::default(),
        architecture_dialog: Default::default(),
        mermaid_dialog: Default::default(),
        mindmap_dialog: Default::default(),
        git_graph_dialog: Default::default(),
        font_color_dialog: Default::default(),
        highlight_dialog: Default::default(),
        emoji_picker: Default::default(),
        tag_pop: Default::default(),
        inline_code_popup: Default::default(),
        comment_dialog: Default::default(),
        pandoc_dialog: Default::default(),
        pandoc_install_dialog: Default::default(),
        pdf_export_dialog: Default::default(),
        pdf_engine_dialog: Default::default(),
        file_downloads: Vec::new(),
        pandoc: pandoc_export::PandocExport::new(),
        pdf_engine_install: pdf_engine_install::PdfEngineInstall::new(),
        pdf: pdf_export::PdfExport::new(),
        self_pdf: self_pdf::SelfPdfExport::new(),
        pdf_browser_prompt: false,
        link_docs: HashMap::new(),
        link_rx: None,
        last_autosave: now_secs(),
        last_backup: now_secs(),
        backup_seen_rev: 0,
        backup_pending_at: 0,
        backup_last_auto_at: 0,
        recovery: {
            let mut s = markd_core::backup::RecoveryStore::new(
                std::env::temp_dir().join("markd-test-recovery-disabled"),
            );
            s.set_enabled(false);
            s
        },
        recovery_at: HashMap::new(),
        recovery_prompt: None,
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
        system_dark: false,
        menu_guard: false,
        workspace_dialog: false,
        quick_cache_dir: String::new(),
        quick_cache: Vec::new(),
        menu_queue: std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new())),
        terminal: Terminal::new(std::env::temp_dir()),
        fullscreen: false,
        fullscreen_pending: false,
        settings: Default::default(),
        home: true,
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
        markd_ai_settings_draft: None,
        markd_ai_settings_error: None,
        markd_ai_mcp_probe: None,
        markd_ai_mcp_probe_notice: None,
        markd_ai_reconnect: false,
        markd_ai_auto_prompt: None,
        markd_ai_started: false,
        last_doc_tab_uid: None,
        markd_ai_target_uid: None,
        completion: completion::CompletionService::disabled_for_tests(),
        ai_panel_open: false,
        ai_input: String::new(),
        ai_last_sent: String::new(),
        ai_focus: false,
        loading_doc: None,
        pending_cloud_upload_after_open: None,
        tabs: Vec::new(),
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
    }
}

/// 跑一帧真实 app：1280×800 窗口，所有面板 + 编辑区完整渲染。
pub(super) fn run_real_frame(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    events: Vec<egui::Event>,
) {
    let _ = run_real_frame_ext(ctx, app, frame, events);
}

/// 同上，但额外返回 (全部绘制形状, 系统剪贴板收到的文本)：
/// 跨块选区的手动链路验证需要抓块坐标和剪贴板内容。
pub(super) fn run_real_frame_ext(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    events: Vec<egui::Event>,
) -> (Vec<egui::epaint::ClippedShape>, String) {
    run_real_frame_ext_with_width(ctx, app, frame, events, 1280.0)
}

/// 几何扫查专用：840 高视口让完整测试文档都落在可视区内（工具条加高后 800 高装不下）。
pub(super) fn run_real_frame_ext_tall(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    events: Vec<egui::Event>,
) -> (Vec<egui::epaint::ClippedShape>, String) {
    run_real_frame_ext_with_size(ctx, app, frame, events, 1280.0, 1000.0)
}

pub(super) fn run_real_frame_tall(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    events: Vec<egui::Event>,
) {
    let _ = run_real_frame_ext_tall(ctx, app, frame, events);
}

/// 同上，但可指定窗口宽度：盒子多到 1280 放不下时，用更宽的窗口验证整组居中。
pub(super) fn run_real_frame_ext_with_width(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    events: Vec<egui::Event>,
    width: f32,
) -> (Vec<egui::epaint::ClippedShape>, String) {
    run_real_frame_ext_with_size(ctx, app, frame, events, width, 800.0)
}

/// 同上，但可同时指定窗口宽高：工具条加高后，几何扫查类用例需要在稍高的视口里
/// 容下完整测试文档，避免最后一块落到可视裁剪区之外。
pub(super) fn run_real_frame_ext_with_size(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    events: Vec<egui::Event>,
    width: f32,
    height: f32,
) -> (Vec<egui::epaint::ClippedShape>, String) {
    use eframe::App as _;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, height),
        )),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |root| {
        let mut root = egui::Ui::new(
            root.ctx().clone(),
            egui::Id::unique("markd_test_root"),
            egui::UiBuilder::new(),
        );
        app.ui(&mut root, frame);
    });
    out.textures_delta.clear();
    // 0.37 的剪贴板写入走 platform_output.commands 的 CopyText 命令
    let copied = out
        .platform_output
        .commands
        .iter()
        .find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .unwrap_or_default();
    (out.shapes, copied)
}

/// 与 `run_real_frame_ext` 相同，但 root Ui 的 Id 稳定。
/// 点击类测试必须用它：自动 Id 每帧变化会让 egui 认为按下和松开不是同一个控件。
pub(super) fn run_real_frame_stable_ext(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    events: Vec<egui::Event>,
) -> (Vec<egui::epaint::ClippedShape>, String) {
    run_real_frame_stable_ext_with_width(ctx, app, frame, events, 1280.0)
}

/// 同上，但可指定窗口宽度；点击类测试在宽窗口里才能碰到所有盒子。
pub(super) fn run_real_frame_stable_ext_with_width(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    events: Vec<egui::Event>,
    width: f32,
) -> (Vec<egui::epaint::ClippedShape>, String) {
    use eframe::App as _;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, 800.0),
        )),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |root| {
        let mut root = egui::Ui::new(
            root.ctx().clone(),
            egui::Id::unique("markd_test_root"),
            egui::UiBuilder::new(),
        );
        app.ui(&mut root, frame);
    });
    out.textures_delta.clear();
    let copied = out
        .platform_output
        .commands
        .iter()
        .find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .unwrap_or_default();
    (out.shapes, copied)
}

/// 只跑弹窗层（`MarkdApp::windows`）的一帧，root 用固定 Id 让控件 Id 稳定。
/// `run_real_frame_*` 只画 `app.ui`（工具条 + 正文），弹窗按钮不在里面，
/// 所以要碰弹窗里的预设 / 插入 / 取消必须走这个帧。
pub(super) fn run_frame_with_windows(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    events: Vec<egui::Event>,
) -> Vec<egui::epaint::ClippedShape> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 800.0),
        )),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |root| {
        let ctx = root.ctx().clone();
        app.windows(&ctx);
    });
    out.textures_delta.clear();
    out.shapes
}

pub(super) fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

/// 取文档编辑区里一段已渲染文字的可见中心，作为鼠标点击落点。
///
/// 两个跨平台陷阱：
/// 1. 非 macOS（CI Linux）窗口内会渲染 VS Code 风格菜单栏，「段落」既是菜单
///    分类名又是文档文字；`shapes` 按绘制顺序排列，菜单在编辑区之前，直接
///    `find_map` 会命中菜单按钮、点开菜单而不是点文档段落（macOS 用原生菜单
///    栏、窗口内无此文字，所以本地一直通过）。因此只取 y 在编辑区内的文字。
/// 2. 不能用「文字左上角 + 固定偏移」：不同平台字体度量不同，固定 y 偏移会
///    落到块间空隙、被判成「点空白」。用 `galley.rect` 中心跨平台都落在文字
///    交互矩形内。
pub(super) fn text_center(shapes: &[egui::epaint::ClippedShape], name: &str) -> Option<egui::Pos2> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t),
            _ => None,
        })
        // 标题栏 + 3.2 cm 工具条共 TOP_BARS_HEIGHT；正文从 EDITOR_TOP 开始。
        .filter(|t| t.pos.y > EDITOR_TOP)
        .last()
        .map(|t| t.pos + t.galley.rect.center().to_vec2())
}

/// 从 start 拖到 end（中间经过两段之间的空档），然后松开鼠标。
pub(super) fn drag_select(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    start: egui::Pos2,
    end: egui::Pos2,
) {
    run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(start)]);
    run_real_frame(ctx, app, frame, vec![pointer_button(start, true)]);
    let mid = egui::pos2(start.x, (start.y + end.y) / 2.0);
    run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(mid)]);
    run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(end)]);
    run_real_frame(ctx, app, frame, vec![pointer_button(end, false)]);
}

/// 取编辑区里（y > min_y）第一处包含 `key` 的文字形状，返回 (落点, galley)。
pub(super) fn editor_galley<'a>(
    shapes: &'a [egui::epaint::ClippedShape],
    key: &str,
    min_y: f32,
) -> (egui::Pos2, &'a egui::Galley) {
    shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(key) && t.pos.y > min_y => {
                Some((t.pos, &*t.galley))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("编辑区里未渲染「{key}」"))
}

/// galley 里 `key` 首字符的下标。
pub(super) fn char_index_of(g: &egui::Galley, key: &str) -> usize {
    let text = g.text();
    let byte = text
        .find(key)
        .unwrap_or_else(|| panic!("galley 里没有「{key}」"));
    text[..byte].chars().count()
}

/// 第 ch 个插入点的屏幕坐标。
pub(super) fn point_at(
    shapes: &[egui::epaint::ClippedShape],
    key: &str,
    min_y: f32,
    ch: usize,
) -> egui::Pos2 {
    let (origin, g) = editor_galley(shapes, key, min_y);
    let r = g.pos_from_cursor(egui::text::CCursor::new(ch.min(g.text().chars().count())));
    origin + r.center().to_vec2()
}

/// 按 `key` 首字符偏移 k 个字符处的插入点（用来把指针精确落在某个词上）。
pub(super) fn point_of_key(
    shapes: &[egui::epaint::ClippedShape],
    key: &str,
    min_y: f32,
    k: usize,
) -> egui::Pos2 {
    let (origin, g) = editor_galley(shapes, key, min_y);
    let idx = char_index_of(g, key) + k;
    let r = g.pos_from_cursor(egui::text::CCursor::new(idx.min(g.text().chars().count())));
    origin + r.center().to_vec2()
}

/// 逐帧细粒度拖动（每 8px 一步），比 `drag_select` 的三点式更接近真实鼠标。
pub(super) fn drag_select_fine(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    start: egui::Pos2,
    end: egui::Pos2,
) {
    run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(start)]);
    run_real_frame(ctx, app, frame, vec![pointer_button(start, true)]);
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let steps = ((dx.hypot(dy) / 8.0).ceil() as usize).max(1);
    for k in 1..=steps {
        let t = k as f32 / steps as f32;
        run_real_frame(
            ctx,
            app,
            frame,
            vec![egui::Event::PointerMoved(egui::pos2(
                start.x + dx * t,
                start.y + dy * t,
            ))],
        );
    }
    run_real_frame(ctx, app, frame, vec![pointer_button(end, false)]);
}

/// 拖选路径形态。
#[derive(Copy, Clone, Debug)]
pub(super) enum PathStyle {
    Fine,       // 每 8px 一步
    Coarse,     // 按下 → 中点 → 终点（旧三点式）
    Fast,       // 两大跳（真实快速甩鼠标）
    LShaped,    // 先竖直再水平（用户斜着拖出块外）
    LeftMargin, // 走左侧留白（x 比文字左缘更偏左）
    RightBlank, // 终点落在文字右侧空白
}

/// 按形态执行一次拖动。
pub(super) fn drag_with_style(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    start: egui::Pos2,
    end: egui::Pos2,
    style: PathStyle,
) {
    let move_to =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
        };
    run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(start)]);
    run_real_frame(ctx, app, frame, vec![pointer_button(start, true)]);
    let put =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            move_to(ctx, app, frame, p);
        };
    match style {
        PathStyle::Fine => {
            let dx = end.x - start.x;
            let dy = end.y - start.y;
            let steps = ((dx.hypot(dy) / 8.0).ceil() as usize).max(1);
            for k in 1..=steps {
                let t = k as f32 / steps as f32;
                put(
                    ctx,
                    app,
                    frame,
                    egui::pos2(start.x + dx * t, start.y + dy * t),
                );
            }
        }
        PathStyle::Coarse => {
            put(
                ctx,
                app,
                frame,
                egui::pos2(start.x, (start.y + end.y) / 2.0),
            );
            put(ctx, app, frame, end);
        }
        PathStyle::Fast => {
            put(
                ctx,
                app,
                frame,
                egui::pos2(start.x + (end.x - start.x) * 0.6, start.y),
            );
            put(ctx, app, frame, end);
        }
        PathStyle::LShaped => {
            put(ctx, app, frame, egui::pos2(start.x, end.y));
            put(ctx, app, frame, end);
        }
        PathStyle::LeftMargin => {
            let left = egui::pos2(start.x - 24.0, (start.y + end.y) * 0.5);
            put(ctx, app, frame, left);
            put(ctx, app, frame, egui::pos2(left.x, end.y));
            put(ctx, app, frame, end);
        }
        PathStyle::RightBlank => {
            put(ctx, app, frame, egui::pos2(end.x + 120.0, end.y));
        }
    }
    let last = match style {
        PathStyle::RightBlank => egui::pos2(end.x + 120.0, end.y),
        _ => end,
    };
    run_real_frame(ctx, app, frame, vec![pointer_button(last, false)]);
    for _ in 0..2 {
        run_real_frame(ctx, app, frame, vec![]);
    }
}

/// 拖到「块内第 k 个字符」与「下一块首字」这类精确落点，选中文字必须逐字相等。
pub(super) fn sweep_expect(doc: &Document, sel: Option<(usize, usize, usize, usize)>) -> String {
    let Some(sel) = sel else { return String::new() };
    crate::editor::cross_sel_text(doc, Some(sel)).unwrap_or_default()
}

/// 网格扫查用的文档集合：块类型尽量铺满（标题、段落、行内代码、加粗、链接、
/// 行内公式、图片、脚注、列表、任务项、有序列表、嵌套引用、代码块、表格、块级公式）。
pub(super) const GRID_DOCS: [&str; 5] = [
    "# 网格扫查用的标题\n\n\
     带 `inline_code` 的段落文字内容，用来检查代码片附近的落点。\n\n\
     > 引用一行带 `code` 的文字内容。\n\n\
     - 列表项一内容带 `code`\n- 列表项二内容\n\n\
     ```rust\nfn grid() {}\n```\n\n\
     | 网格甲 | 网格乙 |\n|:--|--:|\n| 一 | 二 |\n\n\
     收尾段落文字内容在这里。",
    "# 带标记的标题\n\n\
     先看 `alpha_code` 与 **粗体文字** 再加 [一个链接](https://example.com) 后面的中文内容，\
     段落要足够长才会折行，第二行同样夹着 `beta_code` 与 **另一段粗体**，用来逐点验证归属。\n\n\
     前 $x_i^2 + y_i^2$ 后的行内公式段落文字内容。\n\n\
     ![配图说明](pics/notexist-9f3a.png)\n\n\
     尾注句子[^n1]与下一段。\n\n[^n1]: 网格用例的脚注内容文字。\n\n\
     收尾段落文字内容在这里。",
    "# 列表阶梯标题\n\n\
     - 任务项一内容带 `code`\n- [x] 已完成任务项内容\n\n\
     1. 有序项一内容\n2. 有序项二内容\n\n\
     > 引用第一层文字内容带 `code`。\n\n>> 引用第二层文字内容。\n\n\
     ```python\nprint('网格代码块内容')\n```\n\n\
     | 甲 | 乙 | 丙 |\n|:--|:-:|--:|\n| 1 | 2 | 3 |\n\n$$\nx^2+y^2=z^2\n$$\n\n\
     收尾段落文字内容在这里。",
    "# 段落与换行\n\n\
     一段非常长的中文正文，用来把段落撑到两三行，中间还要夹一个 `code_in_long_paragraph`\
     让代码片出现在行中与行首的位置上，看看拖选会不会漏掉后半截内容，因此继续补充文字\
     直到必然折行为止，最后一行只剩几个字。\n\n另一段普通文字内容。",
    // 用户截图那种多层嵌套列表：缩进越深、圆点与文字之间空隙越宽，
    // 左侧 -24px 采样必须照样锚定与延伸。
    "- 有哪些大模型应用开发框架呢\n  \
     - 截止到2025年7月26日，GitHub统计数据：\n    \
     - LangChain：这些工具里出现最早、最成熟的，适合复杂任务分解和单智能体应用\n      \
     - Llamalndex：专注于高效的索引和检索，适合 RAG 场景。\n        \
     - DeepSeek：注意不是Meta开发的，功能略少于LangChain，但核心功能都有。\n  \
     - [ ] 任务条目带 `code`，复选框左边也属于本行\n\n\
     第一段收尾文字内容在这里。\n\n\
     第二段收尾文字内容在这里。\n\n\
     第三段收尾文字内容在这里。",
];

pub(super) fn grid_sweep(src: &str) {
    let offsets_x = [-24.0f32, 0.0, 60.0, 240.0, 520.0];
    let mut bad: Vec<String> = Vec::new();
    let mut samples = 0usize;
    for dx in offsets_x {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let mut frame = eframe::Frame::_new_kittest();
        app.doc = Document::new(src, None);
        app.home = false;
        app.editor.active = 0;
        for _ in 0..3 {
            run_real_frame_tall(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![]);
        let first_key = {
            let k: String = app.doc.blocks[0]
                .plain()
                .chars()
                .filter(|c| !c.is_whitespace())
                .take(8)
                .collect();
            if k.is_empty() {
                app.doc
                    .blocks
                    .iter()
                    .find_map(|b| {
                        let k: String = b
                            .plain()
                            .chars()
                            .filter(|c| !c.is_whitespace())
                            .take(8)
                            .collect();
                        (!k.is_empty()).then_some(k)
                    })
                    .expect("文档有可读块")
            } else {
                k
            }
        };
        let anchor = point_at(&shapes, &first_key, EDITOR_TOP, 0);
        // 本帧真实块矩形（含空白行——空行本身也是可选中、可停留的一行）。
        let rects: Vec<(usize, egui::Rect)> = app
            .editor
            .last_block_rects
            .iter()
            .map(|(i, r)| {
                (
                    *i,
                    egui::Rect::from_min_max(egui::pos2(r.0, r.1), egui::pos2(r.2, r.3)),
                )
            })
            .collect();
        assert!(
            rects.len() >= 4,
            "可见块太少，网格前提不成立：{}",
            rects.len()
        );
        let lo = rects
            .iter()
            .map(|(_, r)| r.top())
            .fold(f32::INFINITY, f32::min)
            - 4.0;
        let hi = rects.iter().map(|(_, r)| r.bottom()).fold(0.0f32, f32::max) + 4.0;
        let mut y = lo;
        while y <= hi {
            samples += 1;
            let px = anchor.x + dx;
            let expect = rects
                .iter()
                .find(|(_, r)| r.contains(egui::pos2(px, y)))
                .map(|(i, _)| *i)
                .unwrap_or_else(|| {
                    rects
                        .iter()
                        .min_by_key(|(_, r)| {
                            let d = if y < r.top() {
                                r.top() - y
                            } else if y > r.bottom() {
                                y - r.bottom()
                            } else {
                                0.0
                            };
                            (d * 1000.0) as i32
                        })
                        .map(|(i, _)| *i)
                        .unwrap_or(0)
                });
            run_real_frame_tall(
                &ctx,
                &mut app,
                &mut frame,
                vec![egui::Event::PointerMoved(anchor)],
            );
            run_real_frame_tall(
                &ctx,
                &mut app,
                &mut frame,
                vec![pointer_button(anchor, true)],
            );
            // 先横着走 40px 保证被判定成拖动，再走向目标落点。
            let warm = egui::pos2(anchor.x + 40.0, anchor.y);
            run_real_frame_tall(
                &ctx,
                &mut app,
                &mut frame,
                vec![egui::Event::PointerMoved(warm)],
            );
            let mut cur = warm;
            for k in 1..=8 {
                let t = k as f32 / 8.0;
                cur = egui::pos2(warm.x + (px - warm.x) * t, warm.y + (y - warm.y) * t);
                run_real_frame_tall(
                    &ctx,
                    &mut app,
                    &mut frame,
                    vec![egui::Event::PointerMoved(cur)],
                );
            }
            run_real_frame_tall(&ctx, &mut app, &mut frame, vec![pointer_button(cur, false)]);
            let Some(sel) = app.editor.cross_sel else {
                bad.push(format!(
                    "文档「{}」dx={dx:>6.0} y={y:>6.1}：没有选区（期望块 {expect}）",
                    &src[..src.chars().take(10).collect::<Vec<_>>().len().min(30)]
                ));
                y += 12.0;
                continue;
            };
            let end_block = sel.0.max(sel.2);
            let start_block = sel.0.min(sel.2);
            if start_block != 0 {
                bad.push(format!(
                    "dx={dx:>6.0} y={y:>6.1}：锚点块 {start_block} 应为 0（{sel:?}）"
                ));
            }
            if end_block != expect {
                bad.push(format!(
                    "dx={dx:>6.0} y={y:>6.1}：终点块 {end_block} ≠ 归属块 {expect}（{sel:?}）"
                ));
            }
            // 中间所有内容块必须整块进选区。
            let got: String = crate::editor::cross_sel_text(&app.doc, Some(sel))
                .unwrap_or_default()
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            for i in (start_block + 1)..end_block {
                let Some(b) = app.doc.blocks.get(i) else {
                    continue;
                };
                if matches!(b, crate::ast::Block::Blank { .. }) {
                    continue;
                }
                let key: String = b
                    .plain()
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .take(6)
                    .collect();
                if !key.is_empty() && !got.contains(&key) {
                    bad.push(format!(
                        "dx={dx:>6.0} y={y:>6.1}：中间块 {i}「{key}」整块漏选（{sel:?}）"
                    ));
                }
            }
            app.editor.cross_sel = None;
            y += 12.0;
        }
    }
    println!(
        "网格扫查（{} 字文档）共采样 {samples} 个落点，失败 {} 个",
        src.chars().count(),
        bad.len()
    );
    assert!(
        bad.is_empty(),
        "网格扫查失败 {} 个落点（前 24 个）：\n{}",
        bad.len(),
        bad.iter().take(24).cloned().collect::<Vec<_>>().join("\n")
    );
}

pub(super) fn kind_of(b: &crate::ast::Block) -> &'static str {
    use crate::ast::Block as B;
    match b {
        B::Heading { .. } => "Heading",
        B::Paragraph { .. } => "Paragraph",
        B::Quote { .. } => "Quote",
        B::List { .. } => "List",
        B::Code { .. } => "Code",
        B::Table { .. } => "Table",
        B::Math { .. } => "Math",
        B::Footnote { .. } => "Footnote",
        B::Blank { .. } => "Blank",
        _ => "其它",
    }
}

/// 代码块 galley 里第 ch 个插入点的屏幕坐标（用于把鼠标落点对到具体字符）。
pub(super) fn code_char_pos(
    shapes: &[egui::epaint::ClippedShape],
    marker: &str,
    ch: usize,
) -> egui::Pos2 {
    let t = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(marker) => Some(t),
            _ => None,
        })
        .unwrap_or_else(|| panic!("未渲染代码正文：{marker}"));
    let r = t.galley.pos_from_cursor(egui::text::CCursor::new(ch));
    t.pos + r.center().to_vec2()
}

/// 打开一个「段落 + 4 行 Rust 代码块 + 段落」的真实 app，返回 (ctx, app, frame)。
pub(super) fn code_doc_app() -> (egui::Context, MarkdApp, eframe::Frame) {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(
        "para above\n\n```rust\nlet aaa = 1;\nlet bbb = 2;\nlet ccc = 3;\nlet ddd = 4;\n```\n\npara below",
        None,
    );
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    (ctx, app, frame)
}

/// 在指定位置单击一次（移动 → 按下 → 松开 → 三帧落地）。
pub(super) fn click_at(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    pos: egui::Pos2,
) {
    let mk = |pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    run_real_frame(
        ctx,
        app,
        frame,
        vec![egui::Event::PointerMoved(pos), mk(true)],
    );
    run_real_frame(ctx, app, frame, vec![mk(false)]);
    for _ in 0..3 {
        run_real_frame(ctx, app, frame, vec![]);
    }
}

/// 那份文档的代码正文（块 2）：每行 12 字符 + 换行，共 4 行。
pub(super) const CODE_LEN: usize = 51;

/// 第二/三行「let xxx = 」里 x 之前的那个插入点下标。
pub(super) const LINE2: usize = 17;

pub(super) const LINE3: usize = 30;

/// 逐帧经过若干航点的拖拽：按下 → 每段按 6px 分步移动 → 松开。
/// 真实拖拽的鼠标事件比这密得多，`drag_select` 只有 3 帧，验证不到
/// 「锚点建立之后端点还能继续跟着指针」这一段。
pub(super) fn drag_path(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    way: &[egui::Pos2],
) {
    let mk = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let first = way[0];
    run_real_frame(
        ctx,
        app,
        frame,
        vec![egui::Event::PointerMoved(first), mk(first, true)],
    );
    let mut last = first;
    for seg in way.windows(2) {
        let steps = ((seg[1] - seg[0]).length() / 6.0).ceil().max(1.0) as usize;
        for k in 1..=steps {
            let t = k as f32 / steps as f32;
            last = egui::pos2(
                seg[0].x + (seg[1].x - seg[0].x) * t,
                seg[0].y + (seg[1].y - seg[0].y) * t,
            );
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(last)]);
        }
    }
    run_real_frame(ctx, app, frame, vec![mk(last, false)]);
}

/// 跑一帧并指定系统深浅档（测「跟随系统」用；普通帧脚手架不带这个字段）。
pub(super) fn run_frame_os_theme(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    os: Option<egui::Theme>,
) {
    use eframe::App as _;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 800.0),
        )),
        system_theme: os,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |root| {
        let mut root = egui::Ui::new(
            root.ctx().clone(),
            egui::Id::unique("markd_test_root"),
            egui::UiBuilder::new(),
        );
        app.ui(&mut root, frame);
    });
    out.textures_delta.clear();
}

/// 源码模式里最长的一个 galley 的行高（= 字号 × 行距倍数）。
pub(super) fn source_row_height(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
) -> f32 {
    let (shapes, _) = run_real_frame_ext(ctx, app, frame, vec![]);
    let galley = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.clone()),
            _ => None,
        })
        .max_by_key(|g| g.rows.len())
        .expect("源码模式应渲染出整篇文本");
    assert!(
        galley.rows.len() >= 4,
        "至少要四行才测得出行距，实际 {} 行",
        galley.rows.len()
    );
    galley.rows.iter().map(|r| r.size.y).fold(0.0_f32, f32::max)
}

/// 正文区（工具条下方）里某段文字的中心点，用来当点击坐标。
pub(super) fn body_text_center(
    shapes: &[egui::epaint::ClippedShape],
    want: &str,
) -> Option<egui::Pos2> {
    shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text() == want => {
            let p = t.pos + t.galley.rect.center().to_vec2();
            (p.y > TOP_BARS_HEIGHT).then_some(p)
        }
        _ => None,
    })
}

pub(super) fn label_pos_for_test(shapes: &[egui::epaint::ClippedShape], label: &str) -> egui::Pos2 {
    shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
        .expect("应找到工具条盒子")
}

pub(super) fn toolbar_pos_for_test(
    shapes: &[egui::epaint::ClippedShape],
    label: &str,
) -> egui::Pos2 {
    shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("工具条上找不到「{label}」"))
}

/// 第 `ch` 个字符格内部 `frac`（0..1）处的屏幕坐标。
///
/// 拖选 bug 只在「按下点落在字符格内部」时暴露：`point_at` 取的是插入点（格边界），
/// 恰好落在边界上永远不会触发 `cursor_from_pos` 的取整。这里按字符格的左右界插值。
pub(super) fn point_in_char(
    shapes: &[egui::epaint::ClippedShape],
    key: &str,
    min_y: f32,
    ch: usize,
    frac: f32,
) -> egui::Pos2 {
    let (origin, g) = editor_galley(shapes, key, min_y);
    let l = g.pos_from_cursor(egui::text::CCursor::new(ch)).center();
    let r = g.pos_from_cursor(egui::text::CCursor::new(ch + 1)).center();
    egui::pos2(origin.x + l.x + (r.x - l.x) * frac, origin.y + l.y)
}

/// 纯测试用：源码前 `n` 个字符里、按 `plain` 顺序能对上的正文个数。
pub(super) fn plain_prefix_len(src: &str, n: usize) -> usize {
    let plain: Vec<char> = crate::ast::parse(src)
        .first()
        .map(|b| b.plain().chars().collect())
        .unwrap_or_default();
    let mut k = 0usize;
    for ch in src.chars().take(n) {
        if plain.get(k) == Some(&ch) {
            k += 1;
        }
    }
    k
}

// ---------------------------------------------------------------- 锚点（跳转链接）
