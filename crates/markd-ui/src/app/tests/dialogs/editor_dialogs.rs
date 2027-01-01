//! 行内插入、视频、Pandoc 导出与工具条弹窗焦点测试。
use super::super::harness::*;
use super::super::*;

#[test]
fn hyperlink_popup_sits_right_of_caret_and_typing_keeps_editor_still() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let mut src = String::new();
    for i in 0..12 {
        src.push_str(&format!("第{i}段文字\n\n"));
    }
    app.home = false;
    app.doc = Document::new(&src, None);
    app.editor.active = 10;
    app.editor.focus_req = Some(10);
    app.editor.last_cursor = 3;
    for _ in 0..6 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let caret = app
        .editor
        .caret_anchor
        .expect("编辑态聚焦后应记录光标屏幕矩形");
    let source_before = app.doc.source().to_string();
    let cursor_before = app.editor.last_cursor;
    let scroll_before = app.editor.scroll_offset;

    app.open_link_dialog();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let popup = app.link_dialog.popup_rect.expect("轻弹窗应有卡片矩形");
    assert!(
        popup.left() >= caret.right() + 4.0 && popup.left() <= caret.right() + 32.0,
        "轻弹窗应紧贴在光标右侧：popup={popup:?}, caret={caret:?}"
    );
    assert!(
        popup.top() <= caret.bottom() + 8.0 && popup.bottom() >= caret.top() - 8.0,
        "轻弹窗应与光标所在行垂直对齐：popup={popup:?}, caret={caret:?}"
    );

    // 焦点已在「链接文字」输入框：敲字只进弹窗，不动主编辑区。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("官网".into())],
    );
    assert_eq!(app.link_dialog.text, "官网");
    assert_eq!(app.doc.source(), source_before, "弹窗输入不能改动主编辑区");
    assert_eq!(
        app.editor.last_cursor, cursor_before,
        "弹窗输入不能移动光标"
    );
    assert_eq!(
        app.editor.scroll_offset, scroll_before,
        "弹窗输入不能让编辑区滚动"
    );

    // Esc 关闭轻弹窗。
    let esc = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![esc]);
    assert!(!app.link_dialog.open, "Esc 应关闭超链接轻弹窗");
}
#[test]
fn hyperlink_dialog_matches_reference_and_inserts_link() {
    fn text_center(shapes: &[egui::epaint::ClippedShape], want: &str) -> Option<egui::Pos2> {
        shapes.iter().rev().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == want => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    }
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("前文", None);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    app.open_link_dialog();
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in ["插入超链接", "链接文字", "链接地址", "取消", "确定"] {
        assert!(
            text_center(&shapes, label).is_some(),
            "超链接弹窗缺少参考页文字「{label}」"
        );
    }
    assert!(
        text_center(&shapes, "https://example.com").is_some(),
        "链接地址输入框应带参考页占位符 https://example.com"
    );

    // 打开后的首帧焦点在第一个 input（链接文字），直接敲字应进文字框而不是地址框。
    let (_, _) = run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("官网".into())],
    );
    assert_eq!(
        app.link_dialog.text, "官网",
        "首屏焦点应在「链接文字」输入框"
    );
    assert!(app.link_dialog.url.is_empty(), "文字不应误写进链接地址");

    app.link_dialog.url = "https://example.com".to_string();
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let ok = text_center(&shapes, "确定").expect("应有确定按钮");
    for ev in [
        vec![egui::Event::PointerMoved(ok)],
        vec![pointer_button(ok, true)],
        vec![pointer_button(ok, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(!app.link_dialog.open, "点确定后弹窗应关闭");
    assert!(
        app.doc.source().contains("[官网](https://example.com)"),
        "应写回 Markdown 链接，实际：{:?}",
        app.doc.source()
    );
}
#[test]
fn toolbar_video_box_opens_dialog_and_inserts_fence() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };

    // 「视频」只在插入页出现。
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        label_pos(&shapes, "视频").is_none(),
        "「视频」应只放在插入选项卡里"
    );
    app.toolbar_tab = ToolbarTab::Insert;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "视频").expect("插入页应有「视频」盒子");

    // 真实点击：打开弹窗而不是直接插模板（链接要先认得出是 B 站）。
    click(&ctx, &mut app, &mut frame, p);
    assert!(app.video_dialog.open, "点「视频」应打开插入视频弹窗");
    assert!(
        !app.doc.source().contains("```video"),
        "没填链接前不该改文档：{:?}",
        app.doc.source()
    );

    // 粘贴 B 站链接后确认：插入围栏、弹窗关闭、状态栏给出视频标识。
    app.new_document();
    app.video_dialog.url = "https://www.bilibili.com/bangumi/play/ep406221".to_string();
    app.confirm_video_dialog();
    let src = app.doc.source();
    assert!(
        src.contains("```video\nhttps://www.bilibili.com/bangumi/play/ep406221"),
        "{src:?}"
    );
    assert!(!app.video_dialog.open, "插入后弹窗应关闭");
    assert!(
        app.status.contains("ep406221"),
        "状态栏应报视频标识：{}",
        app.status
    );
    // 围栏块不进编辑态：卡片直接以渲染态显示（与插图一致）。
    let video_idx = crate::ast::parse(&src)
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Code { lang, .. } if lang == "video"))
        .expect("应有 video 围栏块");
    assert!(
        app.editor.active > video_idx,
        "活动块应落在视频块之后，让卡片可见：active={}, video_idx={video_idx}",
        app.editor.active
    );

    // 认不出的链接：文档不动，状态栏说明原因。
    app.new_document();
    let before = app.doc.source();
    app.video_dialog.url = "https://example.com/not-a-bilibili-video".to_string();
    app.video_dialog.open = true;
    app.confirm_video_dialog();
    assert_eq!(app.doc.source(), before, "无效链接不该改文档");
    assert!(
        app.status.contains("认不出"),
        "状态栏应提示识别失败：{}",
        app.status
    );
    assert!(
        app.video_dialog.open,
        "识别失败时弹窗保持打开，可改链接重试"
    );

    // 空链接同样不动文档。
    app.video_dialog.url = "   ".to_string();
    app.confirm_video_dialog();
    assert_eq!(app.doc.source(), before);
    assert!(app.status.contains("请先粘贴"), "{}", app.status);
}
#[test]
fn video_dialog_renders_themed_card_and_inline_error() {
    fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect()
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.open_video_dialog();
    let mut frame = eframe::Frame::_new_kittest();
    let mut all = Vec::new();
    for _ in 0..3 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        all = texts(&shapes);
    }
    for want in [
        "B 站播放器卡片",
        "B 站视频链接",
        "粘贴 B 站链接或 BV 号，下方会自动识别",
        "支持格式",
        "BV 投稿",
        "ep 番剧",
        "取消",
        "插入视频",
    ] {
        assert!(
            all.iter().any(|t| t == want),
            "视频弹窗应显示「{want}」，实际文本：{all:?}"
        );
    }

    // 填一个认不出的链接：提交失败后行内错误条出现（不再只写状态栏）。
    app.video_dialog.url = "https://example.com/not-a-bilibili-video".to_string();
    app.confirm_video_dialog();
    assert!(app.video_dialog.open);
    assert!(app.video_dialog.error.is_some());
    for _ in 0..2 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        all = texts(&shapes);
    }
    assert!(
        all.iter().any(|t| t.starts_with("暂未识别到 B 站视频")),
        "弹窗内应显示错误提示：{all:?}"
    );

    // 换成有效链接：自动识别状态条出现（识别成功 + 类型徽标 + 视频号）。
    app.video_dialog.error = None;
    app.video_dialog.url = "https://www.bilibili.com/bangumi/play/ep406221".to_string();
    for _ in 0..2 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        all = texts(&shapes);
    }
    for want in ["已识别 B 站视频", "ep406221", "番剧单集"] {
        assert!(
            all.iter().any(|t| t == want),
            "有效链接应显示「{want}」，实际文本：{all:?}"
        );
    }
}
#[test]
fn toolbar_tools_tab_opens_pandoc_export_dialog() {
    const WIDTH: f32 = 1280.0;

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    fn widget(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_frame_with_windows(ctx, app, ev);
        }
        run_frame_with_windows(ctx, app, vec![]);
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Tools;
    // 指向一个必然不存在的可执行文件：确认导出后后台线程立刻失败，
    // 状态栏的变化就是「命令真的被派发」的证据。
    app.config.pandoc_path = "definitely-not-a-real-pandoc-xyz".to_string();
    let mut frame = eframe::Frame::_new_kittest();
    // 先跑一帧装中文字体，弹窗帧才排得出文字。
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);

    let shapes = run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH).0;
    let p = label_pos(&shapes, "Pandoc 导出").expect("工具页应有 Pandoc 导出盒子");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, ev, WIDTH);
    }
    assert!(app.pandoc_dialog.open, "点工具条按钮应打开格式选择弹窗");
    assert!(
        !app.status.contains("启动 pandoc 失败"),
        "打开弹窗时还不该启动导出：{}",
        app.status
    );
    assert_eq!(app.pandoc_dialog.format_id, "pdf", "默认格式取自设置页");

    // 弹窗里应同时有格式列表、保存位置、文件名与确认按钮。
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    for label in [
        "Pandoc 导出",
        "导出格式",
        "文字处理",
        "保存位置",
        "文件名称",
        "导出属性",
        "导出预览",
        "导出",
    ] {
        assert!(
            texts.iter().any(|t| t == label),
            "弹窗缺少「{label}」：{texts:?}"
        );
    }

    // 切到「文字处理」分组，再选 Word：只改本次弹窗的格式，不写回偏好设置。
    let documents = widget(&shapes, "文字处理").expect("应有文字处理分组胶囊");
    click(&ctx, &mut app, documents);
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let word = widget(&shapes, "Microsoft Word (.docx)").expect("文字处理分组应有 Word");
    click(&ctx, &mut app, word);
    assert_eq!(
        app.pandoc_dialog.format_id, "docx",
        "点格式项应切换选中格式"
    );
    assert_eq!(app.config.pandoc_format, "pdf", "弹窗里的选择不该写回设置");

    app.pandoc_dialog.name = "报告".to_string();
    app.pandoc_dialog.dir = std::env::temp_dir().to_string_lossy().to_string();
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let export = widget(&shapes, "导出").expect("弹窗应有「导出」按钮");
    click(&ctx, &mut app, export);
    assert!(!app.pandoc_dialog.open, "确认后应关窗");

    // 配置路径无效：若系统里也检测不到 Pandoc，就弹安装引导窗而不是直接派发导出；
    // 本机已装 Pandoc（回退到系统安装）时则直接走导出，不弹引导窗。
    if crate::pandoc::detect_pandoc(&app.config.pandoc_path).is_some() {
        assert!(
            !app.pandoc_install_dialog.open,
            "已检测到系统 Pandoc 时不该弹安装引导窗"
        );
    } else {
        assert!(
            app.pandoc_install_dialog.open,
            "未检测到 Pandoc 应弹出安装引导窗"
        );
        assert!(
            app.status.contains("需要先安装 Pandoc"),
            "状态栏应提示需要安装 Pandoc：{}",
            app.status
        );
        assert!(
            !app.status.contains("启动 pandoc 失败"),
            "未安装时不该直接启动 pandoc：{}",
            app.status
        );
        let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
        let texts: Vec<String> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        for label in [
            "安装 Pandoc",
            "当前系统未检测到可用的 Pandoc",
            "选择本地 Pandoc…",
            "重新检测并导出",
            "打开下载页",
            "暂不安装",
        ] {
            assert!(
                texts.iter().any(|t| t == label),
                "安装引导窗缺少「{label}」：{texts:?}"
            );
        }
    }
}
#[test]
fn pandoc_export_target_uses_dialog_inputs() {
    let fmt = *crate::pandoc::format_by_id("docx").unwrap();
    let p = MarkdApp::pandoc_export_target("/tmp/导出", " 报告 ", &fmt);
    assert_eq!(p, PathBuf::from("/tmp/导出/报告.docx"));

    let blank = MarkdApp::pandoc_export_target("", "", &fmt);
    assert_eq!(
        blank.file_name().and_then(|s| s.to_str()),
        Some("untitled.docx")
    );
}
#[test]
fn pandoc_export_dialog_cancel_does_not_export() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);

    app.execute(Command::ExportWithPandoc, &ctx);
    assert!(app.pandoc_dialog.open);
    // egui 窗口首帧先定尺寸，第二帧按钮才稳定出现在可点区域。
    run_frame_with_windows(&ctx, &mut app, vec![]);
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let cancel = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "取消" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("弹窗应有「取消」按钮");
    for ev in [
        vec![egui::Event::PointerMoved(cancel)],
        vec![pointer_button(cancel, true)],
        vec![pointer_button(cancel, false)],
    ] {
        run_frame_with_windows(&ctx, &mut app, ev);
    }
    assert!(!app.pandoc_dialog.open, "取消应关窗");
    assert!(app.status.is_empty(), "取消不该启动导出：{}", app.status);
}
#[test]
#[allow(deprecated)] // Id::new 与编辑器实际用的 Id 口径一致
fn toolbar_button_opening_dialog_keeps_its_focus() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("第一段\n\n第二段", None);
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    // 「查找和替换」在「工具」选项卡里。
    app.toolbar_tab = ToolbarTab::Tools;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let pos = toolbar_pos_for_test(&shapes, "查找和替换");
    for ev in [
        vec![egui::Event::PointerMoved(pos)],
        vec![pointer_button(pos, true)],
        vec![pointer_button(pos, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.find.open, "点「查找和替换」应打开查找面板");
    assert_ne!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 0u64, 0usize))),
        "打开面板后焦点应留在面板，不能被编辑区抢回"
    );
}
