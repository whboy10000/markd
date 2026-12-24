use super::*;

/// 新建空白文档后，无论点多少次、点哪块空白，光标都应回到第一行并保持闪烁。
/// 之前只在块自身矩形内处理点击，点正文下方没有任何控件命中，焦点就丢了。
#[allow(deprecated)]
#[test]
fn blank_click_refocuses_first_line() {
    let mut doc = Document::new("", None);
    let mut state = EditorState::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    // 第一帧建立布局
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );

    // 正文下方、左右页边距、页面中部：反复点，每次都必须落回第一行。
    // 最右那一点取 760 而不是 790：这里覆盖页面中部与左侧空白点击；
    // 已显形滚动条的右缘点击由 `scrollbar::clicking_the_visible_scrollbar_is_not_a_blank_click` 管着。
    for (i, pos) in [
        egui::pos2(400.0, 800.0),
        egui::pos2(20.0, 400.0),
        egui::pos2(760.0, 400.0),
        egui::pos2(400.0, 300.0),
        egui::pos2(400.0, 800.0),
    ]
    .into_iter()
    .enumerate()
    {
        click_blank(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            pos,
        );
        assert_eq!(state.active, 0, "第 {} 次点空白后应回到第一个块", i + 1);
        assert_eq!(
            ctx.memory(|m| m.focused()),
            Some(egui::Id::unique(("block_edit", 1, 0))),
            "第 {} 次点空白后第一行的 TextEdit 必须持有键盘焦点",
            i + 1
        );
        assert_eq!(
            state.last_cursor,
            0,
            "第 {} 次点空白后光标应停在第一行行首",
            i + 1
        );
    }
}

/// 真实面板结构下点空白：焦点必须回到第一行（复现用户报告的 bug）。
#[test]
fn blank_click_refocuses_in_app_like_layout() {
    let mut doc = Document::new("", None);
    let mut state = EditorState::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    run_app_like_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let pos = egui::pos2(600.0, 500.0);
    run_app_like_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    run_app_like_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    // 给「请求焦点 + 设置光标」两帧的落地时间
    for _ in 0..2 {
        run_app_like_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
    }
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 1, 0))),
        "真实面板结构下点空白也必须把焦点还给第一行"
    );
}

/// 多块文档点正文下方空白：立即在下方插入一个空段落并把光标放进去，
/// 而不是把光标甩回旧块末尾；再点页边/空白不会反复堆空块。
#[allow(deprecated)]
#[test]
fn blank_click_below_content_inserts_caret_in_blank_area() {
    let mut doc = Document::new("a\n\nb", None);
    let mut state = EditorState::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );

    let before = doc.blocks.len();
    click_blank(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        egui::pos2(400.0, 800.0),
    );
    assert_eq!(
        doc.blocks.len(),
        before + 1,
        "正文下方空白点击应补出一个空段落作为编辑区"
    );
    let target = doc.blocks.len() - 1;
    assert!(
        matches!(doc.blocks[target], Block::Blank { .. }),
        "新补出的块应是空行/空段落，实际 {:?}",
        doc.blocks[target]
    );
    assert_eq!(state.active, target, "焦点块应是新补出的空段落");
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 1, target))),
        "新空段的 TextEdit 必须立即持有键盘焦点"
    );
    assert_eq!(state.last_cursor, 0, "新空段光标应在行首");

    // 已有最后一块是空行时，再点空白复用它，不继续插新块。
    let len = doc.blocks.len();
    click_blank(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        egui::pos2(20.0, 300.0),
    );
    assert_eq!(doc.blocks.len(), len, "已存在空行时不应重复插入空块");
    assert_eq!(state.active, target);
    assert_eq!(state.last_cursor, 0);
}

/// 点击两块之间已有的空行：直接点亮这一行并出现光标，不改文档块数。
#[allow(deprecated)]
#[test]
fn blank_click_on_existing_blank_line_activates_it() {
    let mut doc = Document::new("第一段\n\n第二段", None);
    let mut state = EditorState::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let blank_idx = doc
        .blocks
        .iter()
        .position(|b| matches!(b, Block::Blank { .. }))
        .expect("两段之间应有一个空行块");
    let rect = state
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == blank_idx)
        .map(|(_, r)| egui::Rect::from_min_max(egui::pos2(r.0, r.1), egui::pos2(r.2, r.3)))
        .expect("空行块应有布局矩形");
    let len = doc.blocks.len();
    click_blank(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        rect.center(),
    );
    assert_eq!(doc.blocks.len(), len, "点击已有空行不应改文档块数");
    assert_eq!(state.active, blank_idx, "应激活被点击的空行块");
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 1, blank_idx))),
        "空行的 TextEdit 必须立即持有焦点"
    );
    assert_eq!(state.last_cursor, 0, "空行光标应在行首");
}

/// 表格在文末时点表格下方空白：立即在表格后出现新空段并聚焦，
/// 不再把光标留在表格单元格里没有反应。
#[allow(deprecated)]
#[test]
fn blank_click_below_table_inserts_editable_paragraph() {
    let mut doc = Document::new("| 标题 | 标题 |\n| --- | --- |\n| hhh |  |", None);
    let mut state = EditorState::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    for _ in 0..3 {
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
    let bottom = state
        .last_block_rects
        .iter()
        .map(|(_, r)| r.3)
        .fold(0.0f32, f32::max);
    let len = doc.blocks.len();
    click_blank(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        egui::pos2(400.0, bottom + 80.0),
    );
    assert_eq!(doc.blocks.len(), len + 1, "表格下方点击应补出一个空段落");
    let target = doc.blocks.len() - 1;
    assert!(matches!(doc.blocks[target], Block::Blank { .. }));
    assert_eq!(state.active, target);
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 1, target))),
        "表格下方新空段必须立即拿到焦点"
    );
    assert_eq!(state.last_cursor, 0);
}

/// 源码模式：点编辑框外的空白，光标跳到文档末尾（最后一行）并重新聚焦。
#[test]
fn source_mode_blank_click_focuses_document_end() {
    let mut doc = Document::new("a\nb", None);
    let mut state = EditorState::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    let outline = doc.outline();
    let mut src_frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 900.0),
            )),
            events,
            ..Default::default()
        };
        let outline = &outline;
        let mut out = ctx.run_ui(input, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let _ = show_editor(
                    ui,
                    &mut doc,
                    &mut state,
                    &theme,
                    &ctx,
                    &mut images,
                    None,
                    outline,
                    true,
                    false,
                    false,
                    false,
                    1,
                    &mut actions,
                );
            });
        });
        out.textures_delta.clear();
    };
    src_frame(vec![]);
    let pos = egui::pos2(400.0, 800.0);
    src_frame(vec![
        egui::Event::PointerMoved(pos),
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
    ]);
    src_frame(vec![egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Default::default(),
    }]);
    for _ in 0..2 {
        src_frame(vec![]);
    }
    let id = egui::Id::unique(("source_editor", 1));
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(id),
        "源码模式点空白后源码编辑器必须持有键盘焦点"
    );
    let caret = egui::TextEdit::load_state(&ctx, id)
        .and_then(|ts| ts.cursor.char_range())
        .map(|r| r.primary.index.0);
    assert_eq!(caret, Some(3), "光标应停在文档末尾（最后一行）");
}

/// 终端持有键盘焦点时（read_only），编辑区不得处理回车：
/// 否则在终端里按回车，编辑区的段落会跟着换行。
#[test]
fn enter_is_ignored_when_read_only() {
    let mut doc = Document::new("第一段\n\n第二段", None);
    let blocks_before = doc.blocks.len();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut state = EditorState::default();
    state.active = doc.blocks.len() - 1;
    state.read_only = true;
    state.focus_req = Some(state.active);

    let ctx = egui::Context::default();
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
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
        blocks_before,
        "read_only 时回车不应拆分块"
    );
}

/// 行尾空白点击链路验证：
/// 1) 编辑态直接点击行尾空白 —— TextEdit 应把光标钳到该行最后一个字符
///    之后，且持有焦点（光标闪烁的前提）；
/// 2) 渲染态点击非活动块行尾空白 —— 产生 Caret 动作进入编辑态后，
///    pending_caret 传入的超宽 x 也要钳到行末。
#[test]
fn click_row_blank_puts_caret_at_line_end_with_focus() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();

    // ---- 1) 编辑态：点 TextEdit 内文字右侧的空白 ----
    let mut doc = Document::new("短文字", None);
    let mut state = EditorState::default(); // active=0 → 块 0 编辑态
    let ctx = egui::Context::default();
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    // 页宽 720 居中（pad 40），文字只有三个字：点击点 (400, 20) 在
    // TextEdit 之内、文字 galley 之外的空白区。
    let pos = egui::pos2(400.0, 20.0);
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    let id = egui::Id::unique(("block_edit", 1, 0));
    let caret = egui::TextEdit::load_state(&ctx, id)
        .and_then(|ts| ts.cursor.char_range())
        .map(|r| r.primary.index.0);
    assert_eq!(
        caret,
        Some(3),
        "编辑态点行尾空白，光标应落在最后一个字符之后，实际 {caret:?}"
    );
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(id),
        "点击后 TextEdit 必须持有焦点（否则光标不闪烁）"
    );

    // ---- 2) 渲染态点击非活动块行尾空白 → Caret 动作 → 进入编辑 ----
    let mut doc = Document::new("短文字\n\n第二段", None);
    let mut state = EditorState::default();
    let ctx = egui::Context::default();
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    // 第三块（"第二段"）是渲染态。先模拟渲染态块点击行尾空白产生的
    // Caret 动作：app.rs 会设置 active / focus_req / pending_caret。
    // local 偏移故意给一个超出文字宽度的 x，编辑态必须钳到行末。
    let id2 = egui::Id::unique(("block_edit", 1, 2));
    state.active = 2;
    state.focus_req = Some(2);
    state.pending_caret = Some(egui::vec2(400.0, 2.0));
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let caret = egui::TextEdit::load_state(&ctx, id2)
        .and_then(|ts| ts.cursor.char_range())
        .map(|r| r.primary.index.0);
    assert_eq!(
        caret,
        Some(3),
        "渲染态点行尾空白进入编辑后，光标应钳到行末，实际 {caret:?}"
    );
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(id2),
        "Caret 动作后块必须获得焦点（光标闪烁）"
    );
}

#[test]
fn outline_jump_sets_active_block_and_consumes_scroll_request() {
    let mut text = String::new();
    for i in 0..40 {
        text.push_str(&format!("段落 {i}\n\n"));
    }
    text.push_str("# 目标标题\n\n结尾段落\n");

    let mut doc = Document::new(&text, None);
    let outline = doc.outline();
    let target = outline.last().expect("应有标题").block;
    assert!(target > 30, "标题应位于文档后部，实际 block={target}");

    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut state = EditorState::default();
    state.active = target;
    state.scroll_req = Some(target);

    frame(800.0, |ui| {
        let ctx = ui.ctx().clone();
        let _ = show_editor(
            ui,
            &mut doc,
            &mut state,
            &theme,
            &ctx,
            &mut images,
            None,
            &outline,
            false,
            false,
            false,
            false,
            1,
            &mut actions,
        );
    });

    assert_eq!(state.active, target);
    assert!(
        state.scroll_req.is_none(),
        "滚动请求应被 show_editor 消费，否则点大纲不会滚动"
    );
}

/// 空白编辑区/连续回车后的空行当前行要有小圆点标记，方便看出最新一行在哪。
#[allow(deprecated)]
#[test]
fn blank_active_line_draws_caret_line_marker() {
    let mut doc = Document::new("", None);
    let mut state = EditorState::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    for _ in 0..3 {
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
    let shapes = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let has_marker = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Circle(c) => {
            (c.radius - 2.6).abs() < 0.1 && c.fill == render::table_palette(&theme).primary
        }
        _ => false,
    });
    assert!(has_marker, "空白编辑区当前行左侧应绘制主色小圆点标记");
}

/// 空行标记必须始终停在「最新创建的空行」上，而不是跟随光标/active：
/// 连续回车到新行后，再点上一行，标记不能跟着回到上一行。
#[allow(deprecated)]
#[test]
fn blank_marker_stays_on_latest_line_after_clicking_previous_line() {
    let mut doc = Document::new("", None);
    let mut state = EditorState::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    for _ in 0..3 {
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
    // 回车新建下一行（最新空行）。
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
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let latest = doc.blocks.len() - 1;
    assert!(latest >= 1, "回车后应至少有上一行和最新空行两块");
    assert_eq!(state.blank_marker, Some(latest), "标记应登记在最新空行");

    // 点击上一行，让光标/active 回到上一行。
    let prev_rect = state
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 0)
        .map(|(_, (l, t, r, b))| egui::Rect::from_min_max(egui::pos2(*l, *t), egui::pos2(*r, *b)))
        .expect("上一行应有布局矩形");
    let pos = egui::pos2(prev_rect.left() + 120.0, prev_rect.center().y);
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    assert!(
        state.active < latest || state.active == 0,
        "点击上一行后 active 应离开最新行"
    );
    assert_eq!(
        state.blank_marker,
        Some(latest),
        "点击上一行后标记仍应停在最新空行，而不是跟随光标"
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
    let marker_y = shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Circle(c)
            if (c.radius - 2.6).abs() < 0.1 && c.fill == render::table_palette(&theme).primary =>
        {
            Some(c.center.y)
        }
        _ => None,
    });
    let (_, (_, lt, _, lb)) = state
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == latest)
        .copied()
        .expect("最新空行应有布局矩形");
    let marker_y = marker_y.expect("应绘制最新空行的标记点");
    assert!(
        (marker_y - (lt + lb) * 0.5).abs() < 6.0,
        "标记点应画在最新空行上，而不是上一行"
    );
}

/// 设置关闭「显示空行标记点」后，编辑区不再绘制紫色小圆点；默认开启。
#[allow(deprecated)]
#[test]
fn blank_marker_can_be_hidden_by_setting() {
    let mut doc = Document::new("", None);
    let mut state = EditorState::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    for _ in 0..3 {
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
    let marker_color = render::table_palette(&theme).primary;
    let has_marker = |shapes: &[egui::epaint::ClippedShape]| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Circle(c) => (c.radius - 2.6).abs() < 0.1 && c.fill == marker_color,
            _ => false,
        })
    };
    let shown = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    assert!(has_marker(&shown), "默认应显示空行标记点");

    state.blank_marker_hidden = true;
    let hidden = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    assert!(!has_marker(&hidden), "关闭设置后不应再绘制空行标记点");
}

/// 文档末尾空行进入编辑态时，光标与当前行高亮按「落字后的整行」铺开，
/// 左侧小圆点标记必须跟光标垂直居中，不能贴在块自身 9px 矩形的中心（高亮左上角）。
#[allow(deprecated)]
#[test]
fn blank_marker_centers_on_trailing_caret_line() {
    let mut doc = Document::new("正文一\n\n", None);
    let mut state = EditorState::default();
    let last = doc.blocks.len() - 1;
    state.active = last;
    state.blank_marker = Some(last);
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        run_editor_frame(&ctx, &mut doc, &mut state, &theme, &mut images, &mut actions, vec![]);
    }
    let shapes = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let marker_y = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Circle(c) if (c.radius - 2.6).abs() < 0.1 => Some(c.center.y),
            _ => None,
        })
        .expect("末尾空行应绘制小圆点标记");
    let band = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill == theme.line_highlight() => Some(r.rect),
            _ => None,
        })
        .expect("活动空行应绘制当前行高亮带");
    let caret_y = band.top() + theme.blank_edit_height() * 0.5;
    assert!(
        (marker_y - caret_y).abs() < 0.6,
        "标记点应和光标垂直居中对齐：marker_y={marker_y}, caret_y={caret_y}, band={band:?}"
    );
    assert!(
        (marker_y - band.center().y).abs() < 0.6,
        "标记点应位于当前行高亮带中心：marker_y={marker_y}, band={band:?}"
    );
}
