use super::harness::*;
use super::*;

fn long_code_line(marker_len: usize) -> String {
    format!("let LONG_LINE_MARKER = \"{}\";", "x".repeat(marker_len))
}

fn code_doc(marker_len: usize) -> String {
    format!("顶部段落\n\n```rust\n{}\n```", long_code_line(marker_len))
}

struct CodeShape {
    pos: egui::Pos2,
    galley: std::sync::Arc<egui::Galley>,
}

fn code_shape(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<CodeShape> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) && t.pos.y > EDITOR_TOP => {
                Some(CodeShape {
                    pos: t.pos,
                    galley: t.galley.clone(),
                })
            }
            _ => None,
        })
        .next_back()
}

fn text_rows(galley: &egui::Galley) -> usize {
    galley
        .rows
        .iter()
        .filter(|r| r.char_count_excluding_newline().0 > 0)
        .count()
}

fn wheel_event(pos: egui::Pos2, delta: egui::Vec2) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(pos),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Default::default(),
        },
    ]
}

/// 自动换行已从功能栏移入代码块设置浮层：渲染态 / 编辑态功能栏都不再画换行按钮，
/// 但全局偏好仍然同步到编辑器并影响代码排版。
#[test]
fn wrap_button_removed_from_toolbar_pref_still_syncs() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(&code_doc(40), None);
    app.home = false;
    app.config.code_wrap = true;
    app.editor.code_wrap = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.editor.code_wrap, "配置中的换行偏好应同步到编辑器");
}

/// 渲染态代码块：关闭换行时长行保持单行且可横向滚动；开启后折行、横向滚轮不再移动正文。
#[test]
fn rendered_long_code_scrolls_horizontally_only_when_wrap_off() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(&code_doc(220), None);
    app.home = false;
    app.editor.active = 0;
    app.config.code_wrap = false;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let plain = code_shape(&shapes, "LONG_LINE_MARKER").expect("渲染态应画出代码正文");
    assert_eq!(text_rows(&plain.galley), 1, "关闭换行时长行必须保持单行");
    assert!(
        plain.galley.rect.width() > 1000.0,
        "长行 galley 应保持完整行宽，实际 {}",
        plain.galley.rect.width()
    );

    // 指针移到代码上滚滚轮（横向）：内容应向左滚动。
    let p = plain.pos + egui::vec2(100.0, 10.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        wheel_event(p, egui::vec2(-160.0, 0.0)),
    );
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let scrolled = code_shape(&shapes, "LONG_LINE_MARKER").expect("滚动后仍应画出代码正文");
    assert!(
        scrolled.pos.x < plain.pos.x - 20.0,
        "关闭换行时横向滚动应让长行左移：滚动前 x={}，滚动后 x={}",
        plain.pos.x,
        scrolled.pos.x
    );

    // 打开换行：长行折行，横向滚轮不再让正文左右移动。
    app.config.code_wrap = true;
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let wrapped = code_shape(&shapes, "LONG_LINE_MARKER").expect("换行后仍应画出代码正文");
    assert!(
        text_rows(&wrapped.galley) > 1,
        "开启换行后长行应折成多行（实际 {} 行）",
        text_rows(&wrapped.galley)
    );
    let p = wrapped.pos + egui::vec2(100.0, 10.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        wheel_event(p, egui::vec2(-160.0, 0.0)),
    );
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let after = code_shape(&shapes, "LONG_LINE_MARKER").expect("仍应画出代码正文");
    assert!(
        (after.pos.x - wrapped.pos.x).abs() < 1.0,
        "开启换行后不应再有横向滚动：前 x={}，后 x={}",
        wrapped.pos.x,
        after.pos.x
    );
}

/// 编辑态代码块：关闭换行时编辑框撑出内容宽度并可横向滚动；开启后折行且不横滚。
#[test]
fn editing_long_code_scrolls_horizontally_only_when_wrap_off() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(&code_doc(220), None);
    app.home = false;
    app.editor.active = 1;
    app.config.code_wrap = false;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let plain = code_shape(&shapes, "LONG_LINE_MARKER").expect("编辑态应画出代码正文");
    assert_eq!(
        text_rows(&plain.galley),
        1,
        "关闭换行时编辑态长行必须保持单行"
    );
    assert!(
        plain.galley.rect.width() > 1000.0,
        "编辑态长行 galley 应保持完整行宽，实际 {}",
        plain.galley.rect.width()
    );

    let p = plain.pos + egui::vec2(100.0, 10.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        wheel_event(p, egui::vec2(-160.0, 0.0)),
    );
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let scrolled = code_shape(&shapes, "LONG_LINE_MARKER").expect("编辑态滚动后仍应画出代码正文");
    assert!(
        scrolled.pos.x < plain.pos.x - 20.0,
        "编辑态关闭换行时横向滚动应让长行左移：滚动前 x={}，滚动后 x={}",
        plain.pos.x,
        scrolled.pos.x
    );

    app.config.code_wrap = true;
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let wrapped = code_shape(&shapes, "LONG_LINE_MARKER").expect("编辑态换行后仍应画出代码正文");
    assert!(
        text_rows(&wrapped.galley) > 1,
        "编辑态开启换行后长行应折成多行（实际 {} 行）",
        text_rows(&wrapped.galley)
    );
    let p = wrapped.pos + egui::vec2(100.0, 10.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        wheel_event(p, egui::vec2(-160.0, 0.0)),
    );
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let after = code_shape(&shapes, "LONG_LINE_MARKER").expect("仍应画出代码正文");
    assert!(
        (after.pos.x - wrapped.pos.x).abs() < 1.0,
        "编辑态开启换行后不应再有横向滚动：前 x={}，后 x={}",
        wrapped.pos.x,
        after.pos.x
    );
}
