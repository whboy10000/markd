//! 文档内查找与替换浮层测试。
use super::super::harness::*;
use super::super::*;

#[test]
fn find_panel_compact_options_toggle_and_close() {
    fn text_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("alpha beta", None);
    app.execute(Command::Find, &ctx);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        text_pos(&shapes, "Aa").is_some(),
        "查找条应有 Aa 区分大小写选项"
    );
    assert!(
        text_pos(&shapes, "ab").is_some(),
        "查找条应有 ab 全字匹配选项"
    );
    assert!(text_pos(&shapes, ".*").is_some(), "查找条应有 .* 正则选项");
    assert!(
        text_pos(&shapes, "功能").is_none(),
        "不应再出现旧版「功能」标签"
    );
    assert!(
        text_pos(&shapes, "内容").is_none(),
        "不应再出现旧版「内容」标签"
    );

    let aa = text_pos(&shapes, "Aa").unwrap();
    click_at(&ctx, &mut app, &mut frame, aa);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.find.case, "点 Aa 应打开区分大小写");

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    assert!(!app.find.open, "Esc 应关闭查找条");
}
#[test]
fn find_and_replace_input_text_is_vertically_centered() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("alpha beta", None);
    app.find.open_for(true);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in ["查找", "替换"] {
        let text_rect = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("应显示输入框占位文字「{label}」"));
        let field_rect = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Rect(r)
                    if r.rect.height().clamp(30.0, 34.0) == r.rect.height()
                        && r.rect.contains(text_rect.center())
                        && r.rect.width() > 120.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .min_by(|a, b| a.width().total_cmp(&b.width()))
            .unwrap_or_else(|| panic!("应找到「{label}」所在输入框"));
        let delta = text_rect.center().y - field_rect.center().y;
        assert!(
            delta.abs() <= 2.0,
            "「{label}」输入框文字应垂直居中：文字中心 y={:.1} 输入框中心 y={:.1} 偏差 {delta:.1}",
            text_rect.center().y,
            field_rect.center().y
        );
    }
}
#[test]
fn typing_in_find_query_does_not_move_editor() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("第一段 alpha\n\n第二段 alpha\n\n第三段 alpha", None);
    app.editor.active = 2;
    app.execute(Command::Find, &ctx);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let baseline_active = app.editor.active;
    let baseline_scroll = app.editor.scroll_req;
    let baseline_select = app.editor.select_req;

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("alpha".to_string())],
    );
    assert_eq!(app.find.query, "alpha", "输入应进入查找框");
    assert_eq!(app.find.hits.len(), 3, "命中数量应实时更新");
    assert_eq!(
        app.editor.active, baseline_active,
        "输入查找内容不应切换活动块"
    );
    assert_eq!(
        app.editor.scroll_req, baseline_scroll,
        "输入查找内容不应请求滚动主编辑区"
    );
    assert_eq!(
        app.editor.select_req, baseline_select,
        "输入查找内容不应选中/跳转命中"
    );
}
