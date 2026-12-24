//! 标题 H1–H6 编辑态行首 `#` 的露出规则：
//! 只有光标落在标题文字首位（字符下标 0）时，井号才作为左侧浮层出现；
//! 点击标题正文其它位置不显示井号，也不允许标题文字发生横向跳动。

use super::*;

fn text_shape(
    shapes: &[egui::epaint::ClippedShape],
    want: &str,
) -> Option<(egui::Pos2, egui::Vec2)> {
    shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text() == want => {
            // 居中 / 右对齐时 TextShape.pos 是 galley 的对齐锚点（中心 / 右缘），
            // 真实文字起点要加上 galley.rect.left()（Left=0、Center=-w/2、Right=-w）。
            Some((
                egui::pos2(t.pos.x + t.galley.rect.left(), t.pos.y),
                t.galley.size(),
            ))
        }
        _ => None,
    })
}

fn marker_rects(
    shapes: &[egui::epaint::ClippedShape],
    level: u8,
) -> Vec<egui::Rect> {
    let marker = "#".repeat(level as usize);
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == marker => {
                Some(egui::Rect::from_min_size(t.pos, t.galley.size()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn heading_marker_only_shows_at_text_start_without_shifting_text() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    for level in 1..=6u8 {
        let src = format!("{} 标题正文内容", "#".repeat(level as usize));
        let mut doc = Document::new(&src, None);
        let mut state = EditorState::default();
        let mut images = ImageCache::new();
        let mut actions: Vec<crate::render::Action> = Vec::new();
        let ctx = egui::Context::default();

        // 渲染态基准：记录标题文字起点，并让字体 / 排版缓存先热起来。
        let rendered = run_editor_frame_shapes(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
        let (rendered_pos, rendered_size) =
            text_shape(&rendered, "标题正文内容").expect("渲染态应有标题文字");
        assert!(
            marker_rects(&rendered, level).is_empty(),
            "H{level}: 渲染态不应画行首井号"
        );

        // 模拟从渲染态点击标题中部进入编辑：app 层会设置 active / focus_req /
        // pending_caret（偏移落在文字中部，而不是行首）。
        state.active = 0;
        state.focus_req = Some(0);
        state.pending_caret = Some(egui::vec2(
            rendered_size.x * 0.65,
            rendered_size.y * 0.5,
        ));
        let _ = run_editor_frame_shapes(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
        let mid_shapes = run_editor_frame_shapes(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
        assert!(
            state.last_cursor > 0,
            "H{level}: 点击标题中部后光标应落在文字中间，实际 {}",
            state.last_cursor
        );
        assert!(
            marker_rects(&mid_shapes, level).is_empty(),
            "H{level}: 光标不在标题首位时不应露出井号"
        );
        let (mid_pos, _) =
            text_shape(&mid_shapes, "标题正文内容").expect("编辑态应有标题文字");
        assert!(
            (mid_pos.x - rendered_pos.x).abs() <= 1.0,
            "H{level}: 点击标题进入编辑后文字不应横向跳动：渲染 {:.2} → 编辑 {:.2}",
            rendered_pos.x,
            mid_pos.x
        );
        assert!(
            (mid_pos.y - rendered_pos.y).abs() <= 1.5,
            "H{level}: 点击标题进入编辑后文字不应纵向跳动：渲染 {:.2} → 编辑 {:.2}",
            rendered_pos.y,
            mid_pos.y
        );

        // 把光标移到标题文字首位：井号应在左侧留白露出，正文位置保持不变。
        state.caret_req = Some((0, 0));
        let _ = run_editor_frame_shapes(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
        let zero_shapes = run_editor_frame_shapes(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
        assert_eq!(state.last_cursor, 0, "H{level}: 光标应停到标题文字首位");
        let markers = marker_rects(&zero_shapes, level);
        assert_eq!(
            markers.len(),
            1,
            "H{level}: 光标在标题首位时应露出 {level} 个井号，实际 {markers:?}"
        );
        let (zero_pos, _) =
            text_shape(&zero_shapes, "标题正文内容").expect("编辑态应有标题文字");
        assert!(
            (zero_pos.x - mid_pos.x).abs() <= 0.5,
            "H{level}: 露出井号不能让标题文字横向跳动：{:.2} → {:.2}",
            mid_pos.x,
            zero_pos.x
        );
        let marker = markers[0];
        assert!(
            marker.right() <= zero_pos.x - 4.0 && marker.right() >= zero_pos.x - 14.0,
            "H{level}: 井号应紧贴标题文字左侧的留白里，marker={marker:?} text_x={:.2}",
            zero_pos.x
        );
        assert!(
            marker.left() >= 0.0,
            "H{level}: 井号不应被视口左缘裁掉，marker={marker:?}"
        );
    }
}

#[test]
fn heading_marker_tracks_centered_and_right_aligned_text() {
    for align in [
        crate::theme::HeadingAlign::Center,
        crate::theme::HeadingAlign::Right,
    ] {
        let mut theme = Theme::get(crate::theme::ThemeKind::Light);
        theme.heading_styles[2].align = align;
        let mut doc = Document::new("### 标题正文内容", None);
        let mut state = EditorState::default();
        let mut images = ImageCache::new();
        let mut actions: Vec<crate::render::Action> = Vec::new();
        let ctx = egui::Context::default();

        let rendered = run_editor_frame_shapes(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
        let (rendered_pos, rendered_size) =
            text_shape(&rendered, "标题正文内容").expect("渲染态应有标题文字");

        state.active = 0;
        state.focus_req = Some(0);
        state.pending_caret = Some(egui::vec2(
            rendered_size.x * 0.65,
            rendered_size.y * 0.5,
        ));
        let mid_shapes = run_editor_frame_shapes(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
        let (mid_pos, _) =
            text_shape(&mid_shapes, "标题正文内容").expect("编辑态应有标题文字");
        assert!(
            (mid_pos.x - rendered_pos.x).abs() <= 1.5,
            "{align:?}: 进入编辑态后标题文字应保持对齐位置：渲染 {:.2} → 编辑 {:.2}",
            rendered_pos.x,
            mid_pos.x
        );
        assert!(
            marker_rects(&mid_shapes, 3).is_empty(),
            "{align:?}: 光标不在首位时不应露出井号"
        );

        state.caret_req = Some((0, 0));
        let _ = run_editor_frame_shapes(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
        let zero_shapes = run_editor_frame_shapes(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
        let (zero_pos, _) =
            text_shape(&zero_shapes, "标题正文内容").expect("编辑态应有标题文字");
        assert!(
            (zero_pos.x - mid_pos.x).abs() <= 0.5,
            "{align:?}: 露出井号不应移动标题文字"
        );
        let markers = marker_rects(&zero_shapes, 3);
        assert_eq!(markers.len(), 1, "{align:?}: 首位应露出 ###");
        let marker = markers[0];
        assert!(
            marker.right() <= zero_pos.x - 4.0 && marker.right() >= zero_pos.x - 14.0,
            "{align:?}: 井号应紧贴标题文字左侧，marker={marker:?} text_x={:.2}",
            zero_pos.x
        );
        assert!(marker.left() >= 0.0, "{align:?}: 井号不应被裁掉");
    }
}
