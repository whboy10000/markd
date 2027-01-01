use super::harness::*;
use super::*;

/// 新配置默认「两者共存」但还没选平台：图片照样写本地链接，并提示去选平台。
#[test]
fn both_mode_without_platform_keeps_local_link_and_notifies() {
    let ctx = egui::Context::default();
    let (doc_path, src) = temp_image_doc("no-platform");
    let mut app = test_app();
    assert_eq!(
        app.config.effective_image_mode(),
        crate::workspace::ImageInsertMode::Both
    );
    app.config.image_host = crate::image_host::ImageHostKind::Disabled;
    app.doc = Document::new("", Some(doc_path.clone()));

    app.insert_image_path_with_mode(&src, &ctx, app.config.effective_image_mode());

    assert!(
        app.doc.source().contains("imgs/pic.png"),
        "{}",
        app.doc.source()
    );
    assert!(app.image_uploads.is_empty());
    assert!(
        app.status.contains("图床平台"),
        "状态栏应提示选平台：{}",
        app.status
    );
    let _ = std::fs::remove_dir_all(doc_path.parent().unwrap());
}

/// 「段落」菜单（Windows / Linux 的窗口内菜单栏）也要挂上插入视频与插入文件，
#[test]
fn paragraph_menu_exposes_video_command() {
    let items = menu_commands(MenuKind::Paragraph);
    let at = items
        .iter()
        .position(|c| *c == Command::Video)
        .expect("段落菜单应含插入视频");
    assert_eq!(items[at - 1], Command::Footnote, "视频应紧跟脚注");
    assert_eq!(items[at + 1], Command::Attachment, "插入文件应紧跟插入视频");
    assert_eq!(
        items[at + 2],
        Command::FrontMatter,
        "两个插入项都应在 Front Matter 之前"
    );
    assert_eq!(Command::Video.label(), "插入视频（哔哩哔哩）");
    assert_eq!(Command::Attachment.label(), "插入文件（PDF/Word/Excel…）");
}

/// 段首点「换行」不能把原段落切成非活动块（用户反馈「光标在段落首行点换行，段落会闪一下」）：
/// `\n原文` 会被解析成「空块 + 段落」，活动块 / 焦点必须跟着原段落一起挪到下一块，
/// 段落全程保持编辑态，光标落在原文字的行首；后续继续打字也不能再跳回空块。
#[test]
fn line_break_at_paragraph_start_keeps_paragraph_active() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Insert;
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    // 真实点进第一字的左半边，把光标落成段首（位置 0）。
    let caret_pos = point_in_char(&shapes, "第一段文字", EDITOR_TOP, 0, 0.2);
    for ev in [
        vec![egui::Event::PointerMoved(caret_pos)],
        vec![pointer_button(caret_pos, true)],
        vec![pointer_button(caret_pos, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    assert_eq!(app.editor.last_cursor, 0, "点击首字左半边应把光标落到段首");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos_for_test(&shapes, "换行");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    assert_eq!(app.doc.source(), "\n第一段文字", "段首换行应在段首插空行");
    assert_eq!(app.doc.blocks.len(), 2, "空行 + 原段落，结构应为两块");
    assert_eq!(
        app.editor.active, 1,
        "活动块必须是原段落而不是上方空块，否则段落会闪成渲染态"
    );
    assert_eq!(app.editor.last_cursor, 0, "光标应落在原文字的行首");

    // 原段落位置在稳定帧之间不能上下跳，且活动块不能漂回空块。
    let mut text_ys = Vec::new();
    for _ in 0..4 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let y = body_text_center(&shapes, "第一段文字")
            .expect("段首换行后原段落仍应可见")
            .y;
        text_ys.push(y);
        assert_eq!(app.editor.active, 1, "稳定帧里活动块不能漂回上方空块");
    }
    assert!(
        text_ys.windows(2).all(|w| (w[0] - w[1]).abs() < 0.5),
        "段首换行后段落位置不能来回跳动：{text_ys:?}"
    );

    // 继续在行首打字：应写进原段落开头，块结构与活动块保持稳定。
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("新".into())],
    );
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.doc.source(), "\n新第一段文字");
    assert_eq!(app.editor.active, 1, "继续打字不能把活动块甩回空块");
}

/// 段落里点「换行」：绘制出的 galley 必须真的断成两行（用户报「标题能换、段落不能」）。
#[test]
fn paragraph_line_break_shows_two_visual_lines() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字", None);
    app.home = false;
    app.editor.active = 0;
    app.editor.last_cursor = 2;
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    app.execute(Command::LineBreak, &ctx);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t.contains("\n")),
        "段落换行后编辑缓冲应真的断成两行，实际 {texts:?}"
    );
    assert!(
        app.doc.blocks.len() == 1,
        "段内换行不该新建空块：{:?}",
        app.doc.source()
    );
}

/// 空文档 / 以空行开头的文档：同样落在第一行（前导空块不能跑到 Front Matter 前面）。
#[test]
fn front_matter_first_line_for_empty_and_leading_blank_docs() {
    let ctx = egui::Context::default();
    for src in ["", "\n\n正文", "   \n正文"] {
        let mut app = test_app();
        app.doc = Document::new(src, None);
        app.home = false;
        app.editor.active = app.doc.blocks.len().saturating_sub(1);
        app.execute(Command::FrontMatter, &ctx);
        let st = app
            .yfm_modal
            .as_ref()
            .expect("应打开元数据弹窗")
            .state
            .clone();
        app.commit_yfm(&ctx, false, &st);
        assert!(
            app.doc.source().starts_with("---\ntitle: "),
            "源 {src:?} 的 Front Matter 必须在第一行，实际 {:?}",
            app.doc.source()
        );
        assert!(
            matches!(app.doc.blocks[0], crate::ast::Block::FrontMatter { .. }),
            "源 {src:?} 的首块应是 FrontMatter，实际 {:?}",
            app.doc.blocks[0]
        );
    }
}

/// YFM（YAML Front Matter）块的「部分源码模式」：点进编辑区就把 `---` 围栏露出来。
///
/// 编辑缓冲里只有 yaml 正文（围栏是 `EditKind::rebuild` 写回时补的语法），所以
/// 渲染态看不到围栏，点进编辑区后上下各多一行**只读**的 `---`——与行内 `**` /
/// `==` 在光标落入时露出同一个口径。围栏必须紧贴正文：顶部那行把正文往下推一行，
/// 闭合那行画在编辑框多留的空档上（不额外占高度）。
#[test]
fn front_matter_edit_mode_reveals_fence_lines() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("---\ntitle: 测试\n---\n\n正文", None);
    app.home = false;
    app.editor.active = 2;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 新版元数据以卡片展示，不再把 yaml 源码/围栏直接铺在编辑区。
    assert!(
        shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == "文档元数据")),
        "Front Matter 应渲染为文档元数据卡片"
    );
    assert!(
        !shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text().trim() == "---")),
        "卡片模式不该露出围栏源码"
    );
    // 编辑按钮现在只有铅笔图标，不再有「编辑」文字：从元数据标题所在的
    // 卡片矩形 + 头部四个等大按钮的几何布局反推编辑按钮中心。
    let (title_center, card_rect) = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "文档元数据" => {
                let c = t.pos + t.galley.rect.center().to_vec2();
                let card = shapes
                    .iter()
                    .filter_map(|cs| match &cs.shape {
                        egui::Shape::Rect(r) if r.rect.contains(c) && r.rect.width() > 300.0 => {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .min_by(|a, b| (a.width() * a.height()).total_cmp(&(b.width() * b.height())))?;
                Some((c, card))
            }
            _ => None,
        })
        .expect("没找到文档元数据标题与卡片矩形");
    let at = egui::pos2(
        card_rect.right()
            - crate::render::YFM_TOOL_RIGHT_PAD
            - (crate::render::YFM_TOOL_BTN + crate::render::YFM_TOOL_GAP) * 3.0
            - crate::render::YFM_TOOL_BTN * 0.5,
        title_center.y,
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(at), pointer_button(at, true)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(at, false)]);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.yfm_modal.is_some(), "点击卡片编辑图标应打开元数据弹窗");
}

/// 元数据弹窗：点底部「插入元数据」必须真的提交并关闭弹窗。
#[test]
fn yfm_modal_save_button_inserts_and_closes() {
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("正文", None);
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    app.execute(Command::FrontMatter, &ctx);
    assert!(app.yfm_modal.is_some());
    let mut pos = None;
    for _ in 0..8 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        if let Some(p) = shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "插入元数据" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        }) {
            pos = Some(p);
            break;
        }
    }
    let p = pos.expect("弹窗底部应有「插入元数据」按钮");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.yfm_modal.is_none(), "提交后弹窗应关闭");
    assert!(
        app.doc.source().starts_with("---\ntitle: "),
        "应写入 Front Matter 到文档开头，实际 {:?}",
        app.doc.source()
    );
    assert!(app.doc.source().contains("正文"), "正文必须保留");
}

/// 点 `#锚点` 链接：跳到本文对应标题，并把目标块滚到视野顶部。
#[test]
fn open_link_jumps_to_heading_in_same_doc() {
    let mut app = test_app();
    app.doc = Document::new("# 开头\n\n正文\n\n# 结尾章\n\n收尾", None);
    app.home = false;
    app.open_link("#结尾章");
    assert_eq!(app.editor.active, 4, "应停在「结尾章」那一块");
    assert_eq!(app.editor.scroll_req, Some(4));
    assert!(app.editor.scroll_top, "锚点跳转对齐视口顶部");

    // 百分号编码（别处工具导出的写法）也要认。
    app.open_link("#%E7%BB%93%E5%B0%BE%E7%AB%A0");
    assert_eq!(app.editor.active, 4);

    // 找不到时给出明确提示，而不是静默无反应。
    app.open_link("#没有这一章");
    assert!(
        app.status.contains("没有锚点"),
        "未知锚点要提示：{}",
        app.status
    );
}

/// 跨文件锚点：`另一篇.md#标题` 打开那个标签页并跳到对应标题。
///
/// 这里直接往 tabs 里放一个已打开的标签，走的是「链接指向已打开文件」的分支——
/// 不经过 `open_file` 的读盘 + 写配置，测试不会碰到用户的 ~/.markd。
#[test]
fn open_link_opens_other_file_and_jumps() {
    let dir = std::env::temp_dir().join(format!("markd-anchor-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("临时目录");
    let a = dir.join("a.md");
    let b = dir.join("b.md");
    std::fs::write(&a, "# 甲\n\n正文").expect("写 a.md");
    std::fs::write(&b, "# 乙\n\n## 末章\n\n内容").expect("写 b.md");

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::open(std::fs::read_to_string(&a).unwrap(), Some(a.clone()));
    app.home = false;
    let bdoc = Document::open(std::fs::read_to_string(&b).unwrap(), Some(b.clone()));
    let outline = bdoc.outline();
    app.tabs = vec![
        Tab {
            uid: 1,
            kind: TabKind::Document,
            path: Some(a.clone()),
            seq: 0,
            state: None,
        },
        Tab {
            uid: 2,
            kind: TabKind::Document,
            path: Some(b.clone()),
            seq: 0,
            state: Some(TabState {
                doc: bdoc,
                editor: EditorState::default(),
                outline,
                stats: Default::default(),
            }),
        },
    ];
    app.active = 0;
    let _ = &ctx;

    app.open_link("b.md#末章");
    assert_eq!(app.doc.path.as_deref(), Some(b.as_path()), "应切到 b.md");
    assert_eq!(app.editor.active, 2, "应停在「末章」那一块");
    let _ = std::fs::remove_dir_all(&dir);
}

/// AI 面板：回车与「发送」按钮都能提交；Shift+Enter 仍保留换行。
#[test]
fn ai_panel_sends_on_enter_and_button() {
    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.ai_panel_open = true;
    app.ai_focus = true;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    // 回车发送：输入被清空，内容暂存在 ai_last_sent，文档不受影响。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("问题一".into())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.ai_input, "问题一");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![key(egui::Key::Enter, Default::default())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.ai_input, "", "回车发送后输入框应清空（不能留尾随换行）");
    assert_eq!(app.ai_last_sent, "问题一");

    // 独立发送按钮走同一条提交路径。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("问题二".into())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let send = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "↑" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("AI 面板应有「↑」发送按钮");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(send)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(send, true)]);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(send, false)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.ai_input, "");
    assert_eq!(app.ai_last_sent, "问题二");

    // Shift+Enter 还是换行，不该触发发送。按钮点击会让输入框失焦，先要回焦点。
    app.ai_focus = true;
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("第一行".into())],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![key(
            egui::Key::Enter,
            egui::Modifiers {
                shift: true,
                ..Default::default()
            },
        )],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("第二行".into())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.ai_input, "第一行\n第二行", "Shift+Enter 应插入换行");
    assert_eq!(app.ai_last_sent, "问题二", "换行不能被当成发送");
}

#[test]
fn palette_ai_actions_open_markd_ai_with_workspace_prompt() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("# 标题\n\n第一段正文。", None);
    app.editor = EditorState::default();
    app.editor.active = 0;
    app.execute_palette_ai(
        markd_ui_features::features::PaletteAiAction::SummarizeDocument,
        &ctx,
    );
    assert!(
        app.tabs.iter().any(|t| t.kind == TabKind::MarkdAi),
        "命令面板 AI 动作应打开 MarkdAI 标签页"
    );
    assert!(
        app.markd_ai_input.contains("总结当前文档"),
        "输入框应预填总结指令：{}",
        app.markd_ai_input
    );
    assert!(app.markd_ai_focus);

    // 选区上下文会带入润色 / 解释指令。
    let prompt = crate::app::markd_ai::palette_ai_prompt(
        markd_ui_features::features::PaletteAiAction::PolishSelection,
        "这是需要润色的原句",
    );
    assert!(prompt.contains("> 这是需要润色的原句"), "{prompt}");
    let explain = crate::app::markd_ai::palette_ai_prompt(
        markd_ui_features::features::PaletteAiAction::ExplainSelection,
        "复杂概念",
    );
    assert!(
        explain.contains("解释") && explain.contains("> 复杂概念"),
        "{explain}"
    );
}

#[test]
fn palette_continue_uses_copilot_ghost_or_falls_back_to_markd_ai() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("第一段内容", None);
    app.editor = EditorState::default();
    app.editor.active = 0;
    // 测试默认禁用续写通道：回退到 MarkdAI 对话并预填续写指令。
    app.execute_palette_ai(
        markd_ui_features::features::PaletteAiAction::ContinueWriting,
        &ctx,
    );
    assert!(
        app.tabs.iter().any(|t| t.kind == TabKind::MarkdAi),
        "无续写通道时应回退打开 MarkdAI"
    );
    assert!(
        app.markd_ai_input.contains("续写"),
        "{}",
        app.markd_ai_input
    );

    // 配好 MarkdAI 兜底后：命令面板「续写」直接进入写作副驾驶，不切走文档。
    let mut app = test_app();
    app.home = false;
    app.tabs.clear();
    app.active = 0;
    app.doc = Document::new("第一段内容", None);
    app.editor = EditorState::default();
    app.editor.active = 0;
    let buf = crate::editor::active_block_buffer(&app.doc.blocks[0], &app.editor, 0);
    app.editor.last_cursor = buf.chars().count();
    let mut svc = completion::CompletionService::with_config_path(
        std::env::temp_dir().join(format!("markd-copilot-test-{}.json", std::process::id())),
    );
    svc.set_markd_ai_api_fallback(Some(completion::CompletionApiConfig {
        base_url: "https://example.invalid/v1".into(),
        api_key: "sk-test".into(),
        model: "markd-ai-model".into(),
    }));
    app.completion = svc;
    app.execute_palette_ai(
        markd_ui_features::features::PaletteAiAction::ContinueWriting,
        &ctx,
    );
    assert!(
        !app.tabs.iter().any(|t| t.kind == TabKind::MarkdAi),
        "有续写通道时应在当前文档内联续写，不应切到 MarkdAI"
    );
    assert!(app.status.contains("写作副驾驶"), "{}", app.status);
    assert_eq!(app.editor.caret_req, Some((0, buf.chars().count())));
}

#[test]
fn outline_ai_continue_and_polish_include_only_the_section() {
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new(
        "# 第一节\n\n内容甲。\n\n## 子节\n\n内容乙。\n\n# 第二节\n\n内容丙。",
        None,
    );
    app.outline = app.doc.outline();
    let first = app.outline[0].block;
    app.execute_outline_ai(Some(first), markd_ai::OutlineAiAction::ContinueSection);
    assert!(
        app.tabs.iter().any(|t| t.kind == TabKind::MarkdAi),
        "大纲 AI 动作应打开 MarkdAI"
    );
    let prompt = app.markd_ai_input.clone();
    assert!(
        prompt.contains("第一节") && prompt.contains("内容甲") && prompt.contains("内容乙"),
        "{prompt}"
    );
    assert!(
        !prompt.contains("内容丙"),
        "续写第一节不应带入下一节内容：{prompt}"
    );

    // 背景右键（没有具体标题块）时，只允许总结全文。
    let mut app = test_app();
    app.home = false;
    app.tabs.clear();
    app.active = 0;
    app.doc = Document::new("# 甲\n\n正文", None);
    app.outline = app.doc.outline();
    app.execute_outline_ai(None, markd_ai::OutlineAiAction::ContinueSection);
    assert!(app.tabs.is_empty(), "没有标题块时不应打开对话");
    assert!(app.status.contains("右键"), "{}", app.status);
    app.execute_outline_ai(None, markd_ai::OutlineAiAction::SummarizeDocument);
    assert!(
        app.markd_ai_input.contains("总结当前文档"),
        "{}",
        app.markd_ai_input
    );
}
