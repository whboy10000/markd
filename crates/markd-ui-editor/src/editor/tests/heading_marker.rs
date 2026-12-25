//! 标题 H1–H6 编辑态行首 `#` 的露出规则：
//! 只有光标落在标题文字首位（字符下标 0）时，井号才出现在光标之后、
//! 标题文字之前，标题文字整体右移让位，绝不溢出到编辑区左侧；
//! 点击标题正文其它位置不显示井号，也不允许标题文字发生横向跳动。

use super::*;

fn text_shape(
    shapes: &[egui::epaint::ClippedShape],
    want: &str,
) -> Option<(egui::Pos2, egui::Vec2)> {
    shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text() == want => {
            // 居中 / 右对齐时 TextShape.pos 是 galley 的对齐锚点（中心 / 右缘），
            // 真实文字起点要加上 galley.rect.left()（Left=0、Center=-w/2、Right=-w）；
            // 标题首位露出 `#` 时首行有前导空间，文字起点还要加上首个字形的 x 偏移。
            let lead = t
                .galley
                .rows
                .first()
                .and_then(|r| r.glyphs.first())
                .map(|g| g.pos.x)
                .unwrap_or(0.0);
            Some((
                egui::pos2(t.pos.x + t.galley.rect.left() + lead, t.pos.y),
                t.galley.size(),
            ))
        }
        _ => None,
    })
}

fn caret_rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::Rect> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if (r.rect.width() - 2.0).abs() < 0.6 && r.rect.height() > 8.0 => {
                Some(r.rect)
            }
            _ => None,
        })
        .collect()
}

fn marker_rects(shapes: &[egui::epaint::ClippedShape], level: u8) -> Vec<egui::Rect> {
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
fn heading_marker_sits_between_caret_and_text_without_left_overflow() {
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
        state.pending_caret = Some(egui::vec2(rendered_size.x * 0.65, rendered_size.y * 0.5));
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
        let (mid_pos, _) = text_shape(&mid_shapes, "标题正文内容").expect("编辑态应有标题文字");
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

        // 把光标移到标题文字首位：井号应出现在光标之后、标题文字之前，
        // 正文整体右移让位，且井号不能溢出到编辑区左侧。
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
        let (zero_pos, _) = text_shape(&zero_shapes, "标题正文内容").expect("编辑态应有标题文字");
        let marker = markers[0];
        assert!(
            zero_pos.x >= mid_pos.x + 8.0,
            "H{level}: 露出井号时标题文字应右移让位：mid={:.2} zero={:.2}",
            mid_pos.x,
            zero_pos.x
        );
        assert!(
            marker.right() <= zero_pos.x - 4.0 && marker.right() >= zero_pos.x - 12.0,
            "H{level}: 井号应位于光标与标题文字之间，marker={marker:?} text_x={:.2}",
            zero_pos.x
        );
        assert!(
            marker.left() >= rendered_pos.x - 1.5,
            "H{level}: 井号不应溢出到标题左侧的页边距/行号区：marker={marker:?} body_x={:.2}",
            rendered_pos.x
        );
        assert!(
            marker.left() >= 0.0,
            "H{level}: 井号不应被视口左缘裁掉，marker={marker:?}"
        );
        // 自定义插入光标应停在井号左侧：视觉顺序是「光标 → # → 标题文字」。
        let carets = caret_rects(&zero_shapes);
        assert!(
            carets
                .iter()
                .any(|c| (c.center().x - (marker.left() + 1.0)).abs() <= 1.5),
            "H{level}: 光标应位于井号前（光标在文字首位），carets={carets:?} marker={marker:?}"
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
        state.pending_caret = Some(egui::vec2(rendered_size.x * 0.65, rendered_size.y * 0.5));
        let mid_shapes = run_editor_frame_shapes(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
        let (mid_pos, _) = text_shape(&mid_shapes, "标题正文内容").expect("编辑态应有标题文字");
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
        let (zero_pos, _) = text_shape(&zero_shapes, "标题正文内容").expect("编辑态应有标题文字");
        // 居中标题：整个「### + 文字」组合居中，文字随前缀右移半个前缀宽度；
        // 右对齐标题：右缘固定，文字位置不变，井号占用文字左侧的前导空间。
        match align {
            crate::theme::HeadingAlign::Center => assert!(
                zero_pos.x > mid_pos.x + 0.5,
                "{align:?}: 居中标题露出井号时应为前缀让位右移：{:.2} → {:.2}",
                mid_pos.x,
                zero_pos.x
            ),
            crate::theme::HeadingAlign::Right => assert!(
                (zero_pos.x - mid_pos.x).abs() <= 0.5,
                "{align:?}: 右对齐标题露出井号时右缘/文字应保持原位：{:.2} → {:.2}",
                mid_pos.x,
                zero_pos.x
            ),
            _ => {}
        }
        let markers = marker_rects(&zero_shapes, 3);
        assert_eq!(markers.len(), 1, "{align:?}: 首位应露出 ###");
        let marker = markers[0];
        assert!(
            marker.right() <= zero_pos.x - 4.0 && marker.right() >= zero_pos.x - 12.0,
            "{align:?}: 井号应位于光标与标题文字之间，marker={marker:?} text_x={:.2}",
            zero_pos.x
        );
        assert!(
            marker.left() >= 0.0,
            "{align:?}: 井号不应溢出到编辑区左侧，marker={marker:?}"
        );
    }
}

#[test]
fn empty_heading_shows_marker_and_caret_inside_body() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut doc = Document::new("# ", None);
    doc.blocks[0] = Block::Heading {
        level: 1,
        content: vec![],
        source: "# ".into(),
    };
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    let _ = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let shapes = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let markers = marker_rects(&shapes, 1);
    assert_eq!(markers.len(), 1, "空标题首位应露出一个井号");
    let marker = markers[0];
    assert!(
        marker.left() >= 0.0 && marker.left() < marker.right(),
        "空标题的井号也应落在编辑区内，marker={marker:?}"
    );
    let carets = caret_rects(&shapes);
    assert!(
        carets
            .iter()
            .any(|c| (c.center().x - (marker.left() + 1.0)).abs() <= 1.5),
        "空标题光标应位于井号前，carets={carets:?} marker={marker:?}"
    );
}

/// 光标停在标题文字首位（`#` 之前）按回车：上方插入一个空行，当前标题
/// 原样留在下方，不能把 `##` 拆到上方空标题里、把原标题降级成普通段落。
#[test]
fn enter_at_heading_start_inserts_blank_above_and_keeps_heading() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut doc = Document::new("## 二、配置环境变量与初始化数据库", None);
    let mut state = EditorState::default();
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();

    state.active = 0;
    state.focus_req = Some(0);
    state.caret_req = Some((0, 0));
    for _ in 0..2 {
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
    }
    assert_eq!(state.last_cursor, 0, "光标应停在标题文字首位");

    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );

    assert_eq!(
        doc.blocks.len(),
        2,
        "回车应只新增上方一个空行: {:?}",
        doc.blocks
    );
    assert!(
        matches!(&doc.blocks[0], Block::Blank { .. }),
        "上方应是空段落，不能变成空标题: {:?}",
        doc.blocks[0]
    );
    assert_eq!(doc.blocks[0].source(), "", "上方空行不应带任何井号");
    assert!(
        matches!(&doc.blocks[1], Block::Heading { level: 2, .. }),
        "下方原标题应保持不变: {:?}",
        doc.blocks[1]
    );
    assert_eq!(
        doc.blocks[1].source(),
        "## 二、配置环境变量与初始化数据库",
        "标题源码不应被改写"
    );
    assert_eq!(
        doc.source(),
        "\n## 二、配置环境变量与初始化数据库",
        "文档应只在上方多出一个空行"
    );
    assert_eq!(state.active, 0, "光标应落进上方新空行");
    assert!(
        state.enter_blanks.contains(&0),
        "新空行应按完整段落高度显示"
    );
    assert_eq!(state.last_cursor, 0);
}
