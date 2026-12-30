use super::harness::*;
use super::*;

/// 插入页点「标签」：默认紫罗兰标签写入的是孤立 `#`，弹窗必须持续开着等用户
/// 输入正文/选背景色，不能因为暂时认不出空标签而闪一下就自动关闭。
#[test]
fn toolbar_tag_popup_stays_open_for_fresh_default_violet_tag() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("正文", None);
    app.on_changed();
    app.editor.active = 0;
    app.editor.last_cursor = 2;
    app.config.tag_color = "violet".to_string();
    app.toolbar_tab = ToolbarTab::Insert;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = toolbar_pos_for_test(&shapes, "标签");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..10 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (_shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.doc.source(), "正文#", "默认色标签应写成裸 #");
    assert!(
        app.tag_pop.is_open(),
        "标签弹窗应保持打开，不能闪一下就退出"
    );
}

/// 行尾标签后面点右侧空白：补一个尾随空格并把光标移到标签胶囊外，
/// 继续输入的文字要落在标签外，不能继续粘进标签内容里。
#[test]
fn blank_click_right_of_tag_moves_caret_outside_with_trailing_space() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("#哈哈哈哈", None);
    app.on_changed();
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (origin, g) = editor_galley(&shapes, "#哈哈哈哈", EDITOR_TOP);
    let p = egui::pos2(origin.x + g.size().x + 40.0, origin.y + g.size().y * 0.5);
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        "#哈哈哈哈 ",
        "点标签右侧空白应提交 tag 并补一个尾随空格"
    );
    assert_eq!(
        app.editor.last_cursor,
        "#哈哈哈哈 ".chars().count(),
        "光标应落到空格之后（标签胶囊外）"
    );
    // 继续打字应进入标签外的正文，而不是变成 `#哈哈哈哈后续`。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("后续".to_string())],
    );
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.doc.source(), "#哈哈哈哈 后续");
}

/// 渲染态点击行尾标签右侧留白：必须补尾随空格提交标签，光标落到胶囊外，
/// 继续输入正文不会粘进标签内容里（原来右缘 ~16px 的死区会把点击吞进标签）。
#[test]
fn rendered_tag_right_click_commits_with_trailing_space() {
    for off in [0.0f32, 4.0, 8.0, 16.0] {
        // 每个距离都用独立 Context，避免连续快速点击被 egui 判成双击。
        let ctx = egui::Context::default();
        let mut frame = eframe::Frame::_new_kittest();
        let mut app = test_app();
        app.home = false;
        app.doc = Document::new("#哈哈哈哈\n\n正文", None);
        app.on_changed();
        app.editor.active = 2;
        for _ in 0..4 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let tag_end = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text().contains("哈哈哈") => {
                    Some(t.pos.x + t.galley.rect.right())
                }
                _ => None,
            })
            .expect("渲染态应显示标签文字");
        let p = egui::pos2(tag_end + off, 176.0);
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
        }
        for _ in 0..4 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        assert_eq!(
            app.doc.source(),
            "#哈哈哈哈 \n\n正文",
            "点标签右侧 {off}px 应补尾随空格"
        );
        assert_eq!(app.editor.active, 0);
        assert_eq!(app.editor.last_cursor, 6, "光标应落到空格之后");
        assert!(!app.tag_pop.is_open(), "点出标签应关闭配色弹窗");

        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::Text("后续".to_string())],
        );
        for _ in 0..3 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        assert_eq!(
            app.doc.source(),
            "#哈哈哈哈 后续\n\n正文",
            "继续输入应落在标签外"
        );
    }
}

/// 点击标签内部仍要弹出配色窗并把光标放进标签，不能被右侧收紧的命中区误伤。
#[test]
fn rendered_tag_interior_click_still_opens_color_popup() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("#哈哈哈哈\n\n正文", None);
    app.on_changed();
    app.editor.active = 2;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let tag_end = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("哈哈哈") => {
                Some(t.pos.x + t.galley.rect.right())
            }
            _ => None,
        })
        .expect("渲染态应显示标签文字");
    let p = egui::pos2(tag_end - 20.0, 176.0);
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 0);
    assert!(app.tag_pop.is_open(), "点标签内部应打开配色弹窗");
    assert_eq!(app.doc.source(), "#哈哈哈哈\n\n正文", "不应补空格");
}
