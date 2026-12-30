//! 智能体自动补全的统一幽灵文字渲染：只叠加显示，不修改文档源码与布局。

use super::*;

fn has_text_shape(shapes: &[egui::epaint::ClippedShape], want: &str) -> bool {
    shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Text(t) => t.galley.text() == want,
        _ => false,
    })
}

#[test]
fn ghost_completion_is_painted_without_changing_document() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut doc = Document::new("你好世界", None);
    let mut state = EditorState::default();
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();

    // 进入编辑态并让活动块输入框拿到焦点。
    state.active = 0;
    state.focus_req = Some(0);
    state.caret_req = Some((0, 4));
    let _ = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    state.ghost_completion = Some(GhostCompletion {
        block: 0,
        cursor: state.last_cursor,
        doc_rev: doc.rev,
        text: "，继续写下去".into(),
    });
    let shapes = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    assert!(state.editor_focused, "测试前提：活动块输入框应持有焦点");
    assert!(
        has_text_shape(&shapes, "，继续写下去"),
        "获得焦点时应在光标处画出幽灵文字"
    );
    assert_eq!(doc.source(), "你好世界", "幽灵文字不能写入文档源码");
}

#[test]
fn ghost_completion_hides_when_cursor_or_revision_is_stale() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut doc = Document::new("你好世界", None);
    let mut state = EditorState::default();
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();

    state.active = 0;
    state.focus_req = Some(0);
    state.caret_req = Some((0, 4));
    let _ = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    state.ghost_completion = Some(GhostCompletion {
        block: 0,
        cursor: state.last_cursor,
        doc_rev: doc.rev + 1,
        text: "，旧补全".into(),
    });
    let shapes = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    assert!(
        !has_text_shape(&shapes, "，旧补全"),
        "文档版本过期时不应绘制幽灵文字"
    );
}

#[test]
fn ghost_completion_wraps_inside_editor_at_line_end() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let ghost_text = "轻轻剥开糖纸，甜味慢慢在舌尖化开，像昨天下午的阳光一样温柔。";
    // 找到刚好写到一行末尾附近的位置（最后一个字落在版心右缘前）。
    let mut chosen = None;
    for n in 40usize..70 {
        let ctx = egui::Context::default();
        let mut doc = Document::new(&"我".repeat(n), None);
        let mut state = EditorState::default();
        let mut images = ImageCache::new();
        let mut actions = Vec::new();
        state.active = 0;
        state.focus_req = Some(0);
        state.caret_req = Some((0, n));
        let _ = run_editor_frame_shapes(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
        let _ = run_editor_frame_shapes(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
        if let Some(anchor) = state.caret_anchor
            && anchor.right() > 725.0
            && anchor.right() < 740.0
        {
            chosen = Some(n);
            break;
        }
    }
    let n = chosen.expect("应能找到行尾位置");
    let ctx = egui::Context::default();
    let mut doc = Document::new(&"我".repeat(n), None);
    let mut state = EditorState::default();
    let mut images = ImageCache::new();
    let mut actions = Vec::new();
    state.active = 0;
    state.focus_req = Some(0);
    state.caret_req = Some((0, n));
    let _ = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let _ = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    state.ghost_completion = Some(GhostCompletion {
        block: 0,
        cursor: state.last_cursor,
        doc_rev: doc.rev,
        text: ghost_text.into(),
    });
    let shapes = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let mut joined = String::new();
    let mut max_x = f32::NEG_INFINITY;
    let mut parts = 0;
    for cs in &shapes {
        if let egui::Shape::Text(t) = &cs.shape {
            let text = t.galley.text();
            if !text.is_empty() && ghost_text.contains(text) {
                joined.push_str(text);
                max_x = max_x.max(t.visual_bounding_rect().max.x);
                parts += 1;
            }
        }
    }
    assert_eq!(joined, ghost_text, "幽灵文字应完整绘制且不丢字");
    let right_limit = 800.0 - state.applied_margin_right + 1.0;
    assert!(
        max_x <= right_limit,
        "幽灵文字不能横向溢出编辑区：max_x={max_x:.1} limit={right_limit:.1} parts={parts}"
    );
    assert!(parts >= 2, "行尾续写应换到下一行并分段绘制");
}
