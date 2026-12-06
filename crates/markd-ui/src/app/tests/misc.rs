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
        assert!(
            app.doc.source().starts_with("---\ntitle: 未命名\n---"),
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
    let fences = |shapes: &[egui::epaint::ClippedShape]| -> Vec<(egui::Pos2, egui::Vec2)> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text().trim() == "---" => {
                    Some((t.pos, t.galley.size()))
                }
                _ => None,
            })
            .collect()
    };
    assert!(
        fences(&shapes).is_empty(),
        "渲染态不该露出围栏，实际画了 {:?}",
        fences(&shapes)
    );

    // 点 yaml 正文进入编辑态
    let at = point_of_key(&shapes, "title", EDITOR_TOP, 0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(at), pointer_button(at, true)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(at, false)]);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.editor.active, 0, "点 yaml 正文应进入 Front Matter 块");
    let mut fs = fences(&shapes);
    fs.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    assert_eq!(fs.len(), 2, "编辑态应露出上下两条围栏，实际 {fs:?}");
    // 三行必须严丝合缝：围栏底 = 正文顶、正文底 = 闭合围栏顶，行高一致。
    let (body_at, body) = editor_galley(&shapes, "title", EDITOR_TOP);
    assert!(
        (fs[0].0.y + fs[0].1.y - body_at.y).abs() < 1.0,
        "顶部围栏底缘应贴住正文顶：围栏 {:?}，正文顶 {}",
        fs[0],
        body_at.y
    );
    assert!(
        (fs[1].0.y - (body_at.y + body.size().y)).abs() < 1.0,
        "闭合围栏顶缘应贴住正文底：围栏 {:?}，正文底 {}",
        fs[1],
        body_at.y + body.size().y
    );
    assert!(
        (fs[0].1.y - body.size().y).abs() < 0.5,
        "围栏与正文行高必须一致：围栏 {}，正文 {}",
        fs[0].1.y,
        body.size().y
    );

    // 在编辑区打字：写回后源码仍是一对围栏（只读标记不能污染缓冲）
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("!".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        "---\n!title: 测试\n---\n\n正文",
        "编辑态打字应只改 yaml 正文，围栏由写回补回、不重复，实际 {:?}",
        app.doc.source()
    );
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
            path: Some(a.clone()),
            seq: 0,
            state: None,
        },
        Tab {
            uid: 2,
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
            egui::Shape::Text(t) if t.galley.text() == "发送" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("AI 面板应有「发送」按钮");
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

/// 右上角把手必须完整让开垂直滚动条，不能压在滚动条上。
#[test]
fn right_edge_handle_clears_scrollbar() {
    let bounds = egui::Rect::from_min_size(egui::pos2(100.0, 200.0), egui::vec2(800.0, 500.0));
    let scroll_width = 14.0; // 条宽 + 内外边距的合成值
    let (left, right) = super::ui::edge_handle_pos(bounds, scroll_width);
    let size = egui::vec2(25.0, 46.0);
    let right_rect = egui::Rect::from_min_size(right, size);

    assert_eq!(left, bounds.min, "左把手仍贴左上角");
    assert!(
        right_rect.right() <= bounds.right() - scroll_width + 0.01,
        "右把手右缘不得进入滚动条区域：{right_rect:?}"
    );
    // 与 editor::scroll_bar_zone 同口径：从 right-2 起向右占一整条。
    let bar_zone = egui::Rect::from_min_max(
        egui::pos2(bounds.right() - 2.0, bounds.top()),
        egui::pos2(bounds.right() + scroll_width, bounds.bottom()),
    );
    assert!(!right_rect.intersects(bar_zone), "右把手不应与滚动条重叠");
}
