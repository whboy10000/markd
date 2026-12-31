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

/// 回归：代码块紧接标题、中间没有空行时，单击块间间隙不能把光标落进标题
/// （旧实现会把光标放到下一块行首，紧贴标题上方，按回车才补出空行）；
/// 双击该间隙才自动插入一行空段落并把光标放进去。
#[allow(deprecated)]
#[test]
fn blank_click_gap_between_code_block_and_heading_requires_double_click() {
    fn rect_of(state: &EditorState, i: usize) -> egui::Rect {
        let (l, t, r, b) = state
            .last_block_rects
            .iter()
            .find(|(k, _)| *k == i)
            .map(|(_, r)| *r)
            .expect("块矩形");
        egui::Rect::from_min_max(egui::pos2(l, t), egui::pos2(r, b))
    }
    let run = |ctx: &egui::Context,
               doc: &mut Document,
               state: &mut EditorState,
               theme: &Theme,
               images: &mut ImageCache,
               actions: &mut Vec<crate::render::Action>,
               events: Vec<egui::Event>| {
        run_editor_frame(ctx, doc, state, theme, images, actions, events);
    };
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let ctx = egui::Context::default();
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let src = "```rust\nfn main() {}\n```\n# 标题";
    let heading_zero = Document::new(src, None).blocks.len();
    assert_eq!(heading_zero, 2, "源码应为代码块紧跟标题两个块");
    let mut doc = Document::new(src, None);
    let mut state = EditorState::default();
    for _ in 0..4 {
        run(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
    }
    let code_rect = rect_of(&state, 0);
    let heading_rect = rect_of(&state, 1);
    assert!(
        heading_rect.top() - code_rect.bottom() > 2.0,
        "代码块与标题之间应有可点击的间隙：code={code_rect:?} heading={heading_rect:?}"
    );
    // 取靠近标题上沿 1.5px 的位置：旧实现会按「离下一块更近」把光标落到标题行首。
    let pos = egui::pos2(code_rect.center().x, heading_rect.top() - 1.5);
    let before_active = state.active;
    let before_cursor = state.last_cursor;
    let before_len = doc.blocks.len();

    // 单击间隙：不激活、不改文档、不移动光标。
    click_blank(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        pos,
    );
    assert_eq!(doc.blocks.len(), before_len, "单击间隙不应插入空行");
    assert_eq!(state.active, before_active, "单击间隙不应切换活动块");
    assert_eq!(state.last_cursor, before_cursor, "单击间隙不应移动光标");

    // 同一位置快速再点一次（双击）：在代码块与标题之间插入一行空段。
    click_blank(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        pos,
    );
    assert_eq!(doc.blocks.len(), before_len + 1, "双击间隙应自动插入一行");
    assert!(
        matches!(doc.blocks[1], Block::Blank { .. }),
        "新插入的空行应位于代码块与标题之间，实际 {:?}",
        doc.blocks[1]
    );
    assert_eq!(state.active, 1, "光标应落在新插入的空行");
    assert_eq!(state.last_cursor, 0, "新空行光标应在行首");
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 1, 1))),
        "新空行的 TextEdit 必须立即持有焦点"
    );
}

/// 点击两块之间已有的 Markdown 分隔空行：单击不响应（只是排版留白），
/// 双击才点亮这一行并出现光标，不改文档块数。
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
    let before_active = state.active;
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
    assert_eq!(
        state.active, before_active,
        "单击纯 Markdown 分隔空行不应激活/移动光标"
    );
    assert_ne!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 1, blank_idx))),
        "单击分隔空行不应抢焦点"
    );
    // 同一位置快速再点一次（双击）：点亮该空行。
    click_blank(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        rect.center(),
    );
    assert_eq!(state.active, blank_idx, "双击应激活被点击的空行块");
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 1, blank_idx))),
        "空行的 TextEdit 必须立即持有焦点"
    );
    assert_eq!(state.last_cursor, 0, "空行光标应在行首");
}

/// 复现用户截图：`---` 分隔线 → 空行 → `## 6. 后端接口设计`。
/// 标题上方紧邻的留白/分隔空行单击必须无反应，不出现光标、不改变活动块；
/// 不能把光标落到标题上方，输入时才突然重排。
#[allow(deprecated)]
#[test]
fn blank_click_above_heading_separator_does_nothing() {
    let mut doc = Document::new("---\n\n## 6. 后端接口设计", None);
    assert_eq!(doc.blocks.len(), 3, "应为 分隔线 + 空行 + 标题");
    assert!(matches!(doc.blocks[0], Block::Rule { .. }));
    assert!(matches!(doc.blocks[1], Block::Blank { .. }));
    assert!(matches!(doc.blocks[2], Block::Heading { .. }));
    let mut state = EditorState::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    for _ in 0..4 {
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
    let rect_of = |i: usize| -> egui::Rect {
        let (l, t, r, b) = state
            .last_block_rects
            .iter()
            .find(|(k, _)| *k == i)
            .map(|(_, r)| *r)
            .expect("块矩形");
        egui::Rect::from_min_max(egui::pos2(l, t), egui::pos2(r, b))
    };
    let blank_rect = rect_of(1);
    let heading_rect = rect_of(2);
    assert!(
        heading_rect.top() - blank_rect.bottom() > 2.0,
        "空行与标题之间应有标题段前距：blank={blank_rect:?} heading={heading_rect:?}"
    );
    let gap_pos = egui::pos2(heading_rect.center().x, heading_rect.top() - 1.5);
    let before_active = state.active;
    let before_cursor = state.last_cursor;
    let before_len = doc.blocks.len();
    let before_src = doc.source();
    for pos in [gap_pos, blank_rect.center()] {
        click_blank(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            pos,
        );
        assert_eq!(doc.blocks.len(), before_len, "单击不应插入/删除空行");
        assert_eq!(doc.source(), before_src, "单击不应改动文档源码");
        assert_eq!(state.active, before_active, "单击不应切换活动块");
        assert_eq!(state.last_cursor, before_cursor, "单击不应移动光标");
        assert_ne!(
            state.active, 2,
            "单击标题上方留白不应把标题激活成紧贴留白的光标行"
        );
        // 两次点击间隔过久不是双击：重新点一次保持单击口径。
    }
}

/// 回归：点击两段之间已有的 Markdown 分隔空行时，空行立即按完整段落高度展开，
/// 光标落在段落行中心；输入文字变回普通段落时块顶与下方内容都不再跳动。
#[allow(deprecated)]
#[test]
fn clicking_existing_blank_separator_expands_before_typing_without_jump() {
    let mut doc = Document::new("第一段\n\n第二段", None);
    let mut state = EditorState::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        run_editor_frame(&ctx, &mut doc, &mut state, &theme, &mut images, &mut actions, vec![]);
    }
    let blank_idx = doc
        .blocks
        .iter()
        .position(|b| matches!(b, Block::Blank { .. }))
        .expect("两段之间应有一个空行块");
    let next_idx = blank_idx + 1;
    let rect_of = |state: &EditorState, i: usize| {
        state
            .last_block_rects
            .iter()
            .find(|(k, _)| *k == i)
            .map(|(_, r)| egui::Rect::from_min_max(egui::pos2(r.0, r.1), egui::pos2(r.2, r.3)))
            .unwrap_or_else(|| panic!("缺少块 {i} 的矩形: {:?}", state.last_block_rects))
    };
    let caret_rect = |shapes: &[egui::epaint::ClippedShape]| -> egui::Rect {
        let color = egui::Color32::from_rgb(0x7c, 0x5c, 0xff);
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) if r.fill == color && r.rect.width() <= 2.5 => Some(r.rect),
                _ => None,
            })
            .expect("编辑态应画出自定义光标")
    };
    let before_blank = rect_of(&state, blank_idx);
    assert!(
        before_blank.height() < theme.blank_edit_height() * 0.6,
        "未激活的 Markdown 分隔空行应保持紧凑占位：{before_blank:?}"
    );

    let before_active = state.active;
    click_blank(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        before_blank.center(),
    );
    assert_eq!(
        state.active, before_active,
        "单击纯分隔空行不应激活/展开空行"
    );
    // 再点一次（双击）才点亮并展开成完整段落空行。
    click_blank(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        before_blank.center(),
    );
    assert_eq!(state.active, blank_idx, "双击后应激活空行块");
    let expanded = rect_of(&state, blank_idx);
    assert!(
        (expanded.height() - theme.blank_edit_height()).abs() <= 1.0,
        "点击空行后应立即占用完整段落行高，而不是 9px 紧凑占位：{expanded:?} 期望 {:.1}",
        theme.blank_edit_height()
    );
    let before_shapes =
        run_editor_frame_shapes(&ctx, &mut doc, &mut state, &theme, &mut images, &mut actions, vec![]);
    let before_caret = caret_rect(&before_shapes);
    assert!(
        before_caret.top() >= expanded.top() - 1.0 && before_caret.bottom() <= expanded.bottom() + 1.0,
        "光标应完整落在展开后的空行块内，不能溢出到上下两块之间：caret={before_caret:?} block={expanded:?}"
    );
    let next_top_before_typing = rect_of(&state, next_idx).top();

    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::Text("新段落".into())],
    );
    for _ in 0..2 {
        run_editor_frame(&ctx, &mut doc, &mut state, &theme, &mut images, &mut actions, vec![]);
    }
    assert!(
        matches!(doc.blocks.get(blank_idx), Some(Block::Paragraph { .. })),
        "落字后空行应变成普通段落：{:?}",
        doc.blocks.get(blank_idx)
    );
    let after_shapes =
        run_editor_frame_shapes(&ctx, &mut doc, &mut state, &theme, &mut images, &mut actions, vec![]);
    let after_caret = caret_rect(&after_shapes);
    let after_block = rect_of(&state, blank_idx);
    assert!(
        (after_block.top() - expanded.top()).abs() <= 1.0,
        "落字时块顶不能跳动：before={expanded:?} after={after_block:?}"
    );
    assert!(
        (after_caret.center().y - before_caret.center().y).abs() <= 1.0,
        "落字时光标不能上下跳：before={before_caret:?} after={after_caret:?}"
    );
    assert!(
        (rect_of(&state, next_idx).top() - next_top_before_typing).abs() <= 1.0,
        "落字时下方段落不能被顶下去：before={next_top_before_typing:.1} after={:.1}",
        rect_of(&state, next_idx).top()
    );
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

/// 拖入/打开一篇有内容的文章（哪怕开头带空行）时，左侧当前行小圆点不能
/// 自动出现在文章开头或中间；标记点只服务新建空白页/空白文章的占行参考。
#[allow(deprecated)]
#[test]
fn opened_article_with_leading_blank_does_not_show_blank_marker() {
    let mut doc = Document::new("\n\n这是拖入的文章第一段\n\n第二段", None);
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
    assert_eq!(state.blank_marker, None, "有内容的文章不应登记初始空行标记");
    let shapes = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let marker_color = render::table_palette(&theme).primary;
    let has_marker = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Circle(c) => (c.radius - 2.6).abs() < 0.1 && c.fill == marker_color,
        _ => false,
    });
    assert!(!has_marker, "有内容的文章不应在开头/中间绘制空行标记点");
}

/// 即使旧状态里残留了指向文章中间空行的标记下标，也绝不能把圆点画出来；
/// 只有末尾空行可以显示（此时它才是文档最新的续写位置）。
#[allow(deprecated)]
#[test]
fn blank_marker_in_middle_of_article_is_not_drawn() {
    let mut doc = Document::new("第一段\n\n\n\n第二段", None);
    let middle_blank = doc
        .blocks
        .iter()
        .enumerate()
        .find(|(i, b)| *i + 1 < doc.blocks.len() && matches!(b, Block::Blank { .. }))
        .map(|(i, _)| i)
        .expect("文章中间应有空行块");
    let mut state = EditorState::default();
    state.active = middle_blank;
    state.blank_marker = Some(middle_blank);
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
    let marker_color = render::table_palette(&theme).primary;
    let has_marker = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Circle(c) => (c.radius - 2.6).abs() < 0.1 && c.fill == marker_color,
        _ => false,
    });
    assert!(!has_marker, "圆点标记不能画在文章中间的空行上");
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
    let caret_y = band.center().y;
    assert!(
        (marker_y - caret_y).abs() < 0.6,
        "标记点应和光标垂直居中对齐：marker_y={marker_y}, caret_y={caret_y}, band={band:?}"
    );
    assert!(
        (marker_y - band.center().y).abs() < 0.6,
        "标记点应位于当前行高亮带中心：marker_y={marker_y}, band={band:?}"
    );
}

/// 内容提示的当前行浅蓝高亮带必须从图标盒右侧的正文首列开始铺，
/// 不能顶到卡片最左边盖住图标小盒子，也不能随光标左右移动而伸缩。
#[test]
fn callout_line_highlight_starts_at_content_column() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut doc = Document::new("> [!NOTE]\n> 正文内容", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    for _ in 0..4 {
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
    let band_and_text = |shapes: &[egui::epaint::ClippedShape]| -> (egui::Rect, egui::Rect) {
        let band = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) if r.fill == theme.line_highlight() => Some(r.rect),
                _ => None,
            })
            .expect("内容提示编辑态应绘制当前行高亮带");
        let text_rect = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text().contains("正文内容") => {
                    Some(egui::Rect::from_min_size(t.pos, t.galley.size()))
                }
                _ => None,
            })
            .expect("内容提示编辑态应绘制正文");
        (band, text_rect)
    };
    let shapes = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let (band, text) = band_and_text(&shapes);
    assert!(
        (band.left() - text.left()).abs() < 1.0,
        "内容提示高亮带应从正文首列开始：band={band:?}, text={text:?}"
    );
    let block_rect = state
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 0)
        .map(|(_, r)| egui::Rect::from_min_max(egui::pos2(r.0, r.1), egui::pos2(r.2, r.3)))
        .expect("应有内容提示块矩形");
    assert!(
        band.left() >= block_rect.left() + 30.0,
        "高亮带不能顶到内容提示卡片最左边盖住图标盒：block={block_rect:?}, band={band:?}"
    );

    // 把光标移到正文末尾，高亮带左缘仍固定在正文首列。
    state.caret_req = Some((0, 4));
    state.last_cursor = 4;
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
    let shapes2 = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let (band2, _) = band_and_text(&shapes2);
    assert!(
        (band2.left() - band.left()).abs() < 0.5,
        "光标移动时内容提示高亮带左缘不能跟着移动：before={band:?}, after={band2:?}"
    );
}

/// 行号栏显隐切换时，活动代码块 / 代码组的文字起点必须完全一致（编辑光标不横跳）。
#[test]
fn code_gutter_width_does_not_shift_edit_caret_when_line_numbers_toggled() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    for (label, src) in [
        ("代码块", "```rust\nabcdef\n```"),
        (
            "代码组",
            "````code-group\n```java\nabcdef\n```\n```python\nxyz\n```\n````",
        ),
    ] {
        let mut caret_x = Vec::new();
        for show_line_numbers in [false, true] {
            let mut doc = Document::new(src, None);
            let mut state = EditorState {
                active: 0,
                focus_req: Some(0),
                caret_req: Some((0, 3)),
                ..Default::default()
            };
            let mut images = ImageCache::new();
            let mut actions: Vec<crate::render::Action> = Vec::new();
            let ctx = egui::Context::default();
            crate::render::set_code_prefs(
                &ctx,
                crate::render::CodePrefs {
                    show_line_numbers,
                    ..Default::default()
                },
            );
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
            let caret = shapes
                .iter()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Rect(r) if r.fill == egui::Color32::from_rgb(0x7c, 0x5c, 0xff) => {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{label} 行号={show_line_numbers} 应绘制自定义光标"));
            caret_x.push(caret.center().x);
        }
        assert!(
            (caret_x[0] - caret_x[1]).abs() < 0.5,
            "{label} 光标 x 随行号开关横跳：隐藏={} 显示={}",
            caret_x[0],
            caret_x[1]
        );
    }
}

/// 代码块 / 代码组的当前行浅蓝高亮带固定从代码正文首字母列开始铺，
/// 不能从卡片最左边一路盖过来，也不能随光标在行内移动而左右伸缩。
#[test]
fn code_edit_line_highlight_stays_at_code_start() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    for (label, src) in [
        ("代码块", "```rust\nabcdef\n```"),
        (
            "代码组",
            "````code-group\n```java\nabcdef\n```\n```python\nxyz\n```\n````",
        ),
    ] {
        let mut bands = Vec::new();
        let mut carets = Vec::new();
        for caret_idx in [0usize, 3, 6] {
            let mut doc = Document::new(src, None);
            assert!(
                matches!(
                    doc.blocks.first(),
                    Some(Block::Code { .. } | Block::CodeGroup { .. })
                ),
                "{label} 应解析为代码类块"
            );
            let mut state = EditorState {
                active: 0,
                focus_req: Some(0),
                caret_req: Some((0, caret_idx)),
                ..Default::default()
            };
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
            let band = shapes
                .iter()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Rect(r) if r.fill == theme.line_highlight() => Some(r.rect),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{label} 应绘制当前行高亮带"));
            let caret = shapes
                .iter()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Rect(r) if r.fill == egui::Color32::from_rgb(0x7c, 0x5c, 0xff) => {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{label} 应绘制自定义光标"));
            bands.push(band);
            carets.push(caret);
        }
        let first = bands[0];
        for (i, band) in bands.iter().enumerate().skip(1) {
            assert!(
                (band.left() - first.left()).abs() < 0.5,
                "{label} 光标移到第 {i} 个位置时高亮带左缘不应移动：first={first:?}, now={band:?}"
            );
        }
        assert!(
            (first.left() - carets[0].center().x).abs() < 1.0,
            "{label} 高亮带应从代码首字母处开始：band={first:?}, caret0={:?}",
            carets[0]
        );
        for (i, caret) in carets.iter().enumerate() {
            let band = bands[i];
            assert!(
                band.left() <= caret.center().x + 1.0 && band.right() > caret.center().x + 20.0,
                "{label} 不同光标位置都应落在同一条高亮带内：band={band:?}, caret={caret:?}"
            );
        }
    }
}

/// 空行进入编辑态时，自定义光标必须与当前行高亮带上下严格齐平：
/// 空块的 galley 行高为 0，不能拿行顶直接当光标中心（会整体偏上约半个行距）。
#[test]
fn caret_aligns_with_line_highlight_on_blank_rows() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    for (label, active) in [("中间空行", 1usize), ("末尾空行", 2usize)] {
        let mut doc = Document::new("Hello world\n\n", None);
        let mut state = EditorState::default();
        state.active = active;
        state.focus_req = Some(active);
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
        let band = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) if r.fill == theme.line_highlight() => Some(r.rect),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{label} 应绘制当前行高亮带"));
        let caret = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) if r.fill == egui::Color32::from_rgb(0x7c, 0x5c, 0xff) => {
                    Some(r.rect)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{label} 应绘制自定义光标"));
        assert!(
            (caret.top() - band.top()).abs() < 0.6 && (caret.bottom() - band.bottom()).abs() < 0.6,
            "{label} 光标应与高亮带上下齐平：caret={caret:?}, band={band:?}"
        );
    }
}

/// 回车在当前段后新建一段时，新空段落必须按参考页段落外边距（11px）排版，
/// 不能把当前行高亮带/光标压在上一段文字底部；同时空段落内光标与高亮带上下齐平。
#[test]
fn enter_new_blank_block_keeps_reference_paragraph_gap_and_caret_aligned() {
    let mut doc = Document::new("dsjdjjs\n\nnext", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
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
    state.last_cursor = "dsjdjjs".chars().count();
    let enter = vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }];
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        enter,
    );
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
    assert_eq!(state.active, 1, "回车后光标应落在新生成的空段落上");
    let rect_of = |i: usize| {
        state
            .last_block_rects
            .iter()
            .find(|(idx, _)| *idx == i)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("缺少块 {i} 的矩形"))
    };
    let prev = rect_of(0);
    let new_blank = rect_of(1);
    // 上块底到新空段落顶的距离必须等于参考页段落间距 11px，留出呼吸空间。
    let gap = new_blank.1 - prev.3;
    assert!(
        (gap - theme.paragraph.spacing).abs() < 0.6,
        "上一段底到新段落顶应为 {:.1}px，实际 {:.1}px（prev={prev:?}, blank={new_blank:?}）",
        theme.paragraph.spacing,
        gap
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
    let band = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill == theme.line_highlight() => Some(r.rect),
            _ => None,
        })
        .expect("新空段落应绘制当前行高亮带");
    let caret = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill == egui::Color32::from_rgb(0x7c, 0x5c, 0xff) => {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("新空段落应绘制自定义光标");
    assert!(
        band.top() >= prev.3,
        "当前行高亮带不能压到上一段：prev_bottom={:.1}, band={band:?}",
        prev.3
    );
    assert!(
        (caret.top() - band.top()).abs() < 0.6 && (caret.bottom() - band.bottom()).abs() < 0.6,
        "新空段落光标应与高亮带上下齐平：caret={caret:?}, band={band:?}"
    );
}

/// 文档末尾输入一段文字后直接回车：新空段落也应保留完整段落间距与行高，
/// 不能紧贴上一行，等开始输入才恢复正常。
#[test]
fn enter_at_document_end_keeps_full_blank_gap_before_typing() {
    let mut doc = Document::new("哈哈哈哈", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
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
    state.last_cursor = "哈哈哈哈".chars().count();
    let enter = vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }];
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        enter,
    );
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
    assert_eq!(
        state.active,
        1,
        "回车后光标应落在新空段落上：{:?}",
        doc.source()
    );
    let rect_of = |i: usize| {
        state
            .last_block_rects
            .iter()
            .find(|(idx, _)| *idx == i)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("缺少块 {i} 的矩形：{:?}", state.last_block_rects))
    };
    let prev = rect_of(0);
    let blank = rect_of(1);
    let gap = blank.1 - prev.3;
    let shapes = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let band = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill == theme.line_highlight() => Some(r.rect),
            _ => None,
        })
        .expect("新空段落应绘制当前行高亮带");
    assert!(
        band.top() >= prev.3 + theme.paragraph.spacing + 1.5,
        "新空段落高亮带与上一段之间应有完整段距加行距留白：prev_bottom={:.1}, band={band:?}",
        prev.3
    );
    assert!(
        (gap - theme.paragraph.spacing).abs() < 0.6,
        "上一段底到新段落顶应为 {:.1}px，实际 {:.1}px（prev={prev:?}, blank={blank:?}）",
        theme.paragraph.spacing,
        gap
    );
}

/// 工具条「换行」在段尾插出的空行，还没输入文字时当前行高亮带/光标
/// 不能贴着上一行墨迹：高亮带按文字实际行框上下内缩，留出行距呼吸空间；
/// 开始输入文字后高亮带位置与高度保持完全不变，不能落字一下又跳回去。
#[test]
fn toolbar_line_break_trailing_empty_line_has_breathing_gap_and_no_jump_on_typing() {
    let mut doc = Document::new("哈哈哈哈", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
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
    state.last_cursor = "哈哈哈哈".chars().count();
    assert!(insert_line_break(&mut doc, &mut state));
    assert_eq!(doc.source(), "哈哈哈哈\n");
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
    let band_of = |shapes: &[egui::epaint::ClippedShape]| -> egui::Rect {
        let mut bands: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) if r.fill == theme.line_highlight() => Some(r.rect),
                _ => None,
            })
            .collect();
        bands.sort_by(|a, b| a.top().total_cmp(&b.top()));
        *bands.last().expect("应画出当前行高亮带")
    };
    let shapes = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let band = band_of(&shapes);
    let full_h = theme.paragraph.size * theme.paragraph.lh;
    // 高亮带不再铺满整行行框：上下各留出约半个行距，带高明显小于 24px。
    assert!(
        band.height() <= full_h - 3.0 && band.height() >= full_h * 0.7,
        "换行空行高亮带应按文字实际行框内缩，实际 {:.1}px（整行 {:.1}px）",
        band.height(),
        full_h
    );
    // 空行在段落第二行：高亮带顶边必须离开第一行（顶=8、行高 24）底边一段距离。
    let first_row_bottom = state
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 0)
        .map(|(_, r)| r.1 + full_h)
        .expect("应有首段矩形");
    assert!(
        band.top() >= first_row_bottom + 2.0,
        "换行后的空行高亮带不能贴着上一行：first_row_bottom={:.1}, band={band:?}",
        first_row_bottom
    );
    let caret = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill == egui::Color32::from_rgb(0x7c, 0x5c, 0xff) => {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("应绘制自定义光标");
    assert!(
        (caret.top() - band.top()).abs() < 0.6 && (caret.bottom() - band.bottom()).abs() < 0.6,
        "空行光标应与内缩后的高亮带上下齐平：caret={caret:?}, band={band:?}"
    );

    // 在第二行落字后，高亮带几何保持不变（不因为已有文字而上跳/变高）。
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::Text("哈".to_owned())],
    );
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
    assert_eq!(doc.source(), "哈哈哈哈\n哈");
    let shapes2 = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let band2 = band_of(&shapes2);
    assert!(
        (band2.top() - band.top()).abs() < 0.6 && (band2.height() - band.height()).abs() < 0.6,
        "落字后当前行高亮带不应跳动：before={band:?}, after={band2:?}"
    );
}

/// 普通 Markdown 分隔空行不能把段落间距撑大：段落净距应等于参考页 11px。
#[test]
fn paragraph_gap_through_separator_blank_matches_reference_margin() {
    let mut doc = Document::new("第一段abc\n\n第二段def", None);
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
    let rect_of = |i: usize| {
        state
            .last_block_rects
            .iter()
            .find(|(idx, _)| *idx == i)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("缺少块 {i} 的矩形"))
    };
    let first = rect_of(0);
    let second = rect_of(2);
    let gap = second.1 - first.3;
    assert!(
        (gap - theme.paragraph.spacing).abs() < 0.6,
        "段落分隔空行后的净距应为 {:.1}px，实际 {:.1}px（first={first:?}, second={second:?}）",
        theme.paragraph.spacing,
        gap
    );
}

/// 设置里的「块间距」属性：调节后段落之间、段落与标题等块之间的垂直距离实时跟随。
#[test]
fn block_spacing_setting_scales_paragraph_and_heading_gaps() {
    let mut theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut doc = Document::new("第一段abc\n\n第二段def\n\n## 标题\n\n正文", None);
    let mut state = EditorState::default();
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    let run = |doc: &mut Document,
               state: &mut EditorState,
               theme: &Theme,
               images: &mut ImageCache,
               actions: &mut Vec<crate::render::Action>| {
        for _ in 0..4 {
            run_editor_frame(&ctx, doc, state, theme, images, actions, vec![]);
        }
    };
    run(&mut doc, &mut state, &theme, &mut images, &mut actions);
    let rect_of = |state: &EditorState, i: usize| {
        state
            .last_block_rects
            .iter()
            .find(|(idx, _)| *idx == i)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("缺少块 {i} 的矩形"))
    };
    let p1 = rect_of(&state, 0);
    let p2 = rect_of(&state, 2);
    let h = rect_of(&state, 4);
    let base_para_gap = p2.1 - p1.3;
    let base_heading_gap = h.1 - p2.3;
    assert!((base_para_gap - 12.0).abs() < 0.6, "默认段落间距 12px");
    assert!(
        (base_heading_gap - 26.0).abs() < 1.0,
        "默认标题段前距 24px + 块内留白 2px 应为 26px，实际 {base_heading_gap:.1}px"
    );

    theme.paragraph.spacing = 25.0;
    run(&mut doc, &mut state, &theme, &mut images, &mut actions);
    let p1 = rect_of(&state, 0);
    let p2 = rect_of(&state, 2);
    let h = rect_of(&state, 4);
    let para_gap = p2.1 - p1.3;
    let heading_gap = h.1 - p2.3;
    assert!(
        (para_gap - 25.0).abs() < 0.6,
        "块间距调到 25px 后段落净距应为 25px，实际 {para_gap:.1}px"
    );
    // 标题使用自己的段前距 / 段后距，不再随全局「块间距」一起伸缩。
    assert!(
        (heading_gap - base_heading_gap).abs() < 1.0,
        "调整段落块间距不应改变标题段前距：base={base_heading_gap:.1}, now={heading_gap:.1}"
    );

    // 调小到 0：段落间距收紧到 Markdown 分隔空行（9+1px）的最小占位，不能出现负间距重叠。
    theme.paragraph.spacing = 0.0;
    run(&mut doc, &mut state, &theme, &mut images, &mut actions);
    let p1 = rect_of(&state, 0);
    let p2 = rect_of(&state, 2);
    let para_gap = p2.1 - p1.3;
    assert!(
        para_gap >= -0.6 && para_gap <= 10.6,
        "块间距调到 0 后段落净距应收紧到最小占位且不重叠，实际 {para_gap:.1}px"
    );
}

/// 1–6 级标题与普通段落之间的上下间距要收紧且由标题自己控制；
/// 同时标题「行距」设置改动后，编辑区里标题块高度要实时跟随。
#[test]
fn heading_margins_are_compact_and_line_spacing_applies_live() {
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    // 每个级别：文本矩形之间的视觉距离（px）。上方隔着 Markdown 分隔空行，
    // 最小占 10px 再叠块内留白；下方没有空行时直接是标题下边距 + 块内留白。
    let expected = [
        (1u8, 26.0, 18.0),
        (2, 26.0, 18.0),
        (3, 25.5, 17.5),
        (4, 25.5, 17.5),
        (5, 25.5, 17.5),
        (6, 25.5, 17.5),
    ];
    for (level, want_above, want_below) in expected {
        let heading = format!("{} 标题{}", "#".repeat(level as usize), level);
        let src = format!("上一段abc\n\n{heading}\n下一段def");
        let mut doc = Document::new(&src, None);
        let mut state = EditorState::default();
        let mut theme = Theme::get(crate::theme::ThemeKind::Light);
        let run = |doc: &mut Document,
                   state: &mut EditorState,
                   theme: &Theme,
                   images: &mut ImageCache,
                   actions: &mut Vec<crate::render::Action>| {
            for _ in 0..4 {
                run_editor_frame(&ctx, doc, state, theme, images, actions, vec![]);
            }
        };
        run(&mut doc, &mut state, &theme, &mut images, &mut actions);
        let rect_of = |state: &EditorState, i: usize| {
            state
                .last_block_rects
                .iter()
                .find(|(idx, _)| *idx == i)
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("缺少块 {i} 的矩形"))
        };
        let prev = rect_of(&state, 0);
        let h = rect_of(&state, 2);
        let next = rect_of(&state, 3);
        let above = h.1 - prev.3;
        let below = next.1 - h.3;
        assert!(
            (above - want_above).abs() < 1.0,
            "H{level} 上方间距应收到 {want_above}px，实际 {above:.1}px"
        );
        assert!(
            (below - want_below).abs() < 1.0,
            "H{level} 下方间距应收到 {want_below}px，实际 {below:.1}px"
        );
        let h_before = h.3 - h.1;
        theme.heading_styles[(level - 1) as usize].lh = 2.4;
        run(&mut doc, &mut state, &theme, &mut images, &mut actions);
        let h_after = rect_of(&state, 2);
        let h_after_h = h_after.3 - h_after.1;
        assert!(
            h_after_h > h_before + 5.0,
            "H{level} 行距调到 2.4 后标题块应明显变高：before={h_before:.1}, after={h_after_h:.1}"
        );

        // 标题自己的段前距 / 段后距改动后，画面上的上下间距实时跟随。
        let idx = (level - 1) as usize;
        theme.heading_styles[idx].space_before = 40.0;
        theme.heading_styles[idx].space_after = 30.0;
        run(&mut doc, &mut state, &theme, &mut images, &mut actions);
        let prev = rect_of(&state, 0);
        let h = rect_of(&state, 2);
        let next = rect_of(&state, 3);
        let above2 = h.1 - prev.3;
        let below2 = next.1 - h.3;
        assert!(
            (above2 - (want_above + 16.0)).abs() < 1.0,
            "H{level} 段前距调到 40px 后上方间距应加 16px：before={want_above:.1}, now={above2:.1}"
        );
        assert!(
            (below2 - (want_below + 14.0)).abs() < 1.0,
            "H{level} 段后距调到 30px 后下方间距应加 14px：before={want_below:.1}, now={below2:.1}"
        );
    }
}

/// 设置里的「块内行距」属性：长段落在块内换行时，行与行之间的距离随属性实时变化。
#[test]
fn block_inner_spacing_setting_changes_wrapped_line_height() {
    let mut theme = Theme::get(crate::theme::ThemeKind::Light);
    let text = "这是一段足够长的文字，用来测试同一块内换行时的行距调节效果，它应该会折成多行才能完整显示出来。".repeat(3);
    let mut doc = Document::new(&text, None);
    let mut state = EditorState::default();
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    let run = |doc: &mut Document,
               state: &mut EditorState,
               theme: &Theme,
               images: &mut ImageCache,
               actions: &mut Vec<crate::render::Action>| {
        for _ in 0..4 {
            run_editor_frame(&ctx, doc, state, theme, images, actions, vec![]);
        }
    };
    run(&mut doc, &mut state, &theme, &mut images, &mut actions);
    let h_default = state
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 0)
        .map(|(_, r)| r.3 - r.1)
        .expect("应有段落块");
    theme.paragraph.lh = 2.4;
    run(&mut doc, &mut state, &theme, &mut images, &mut actions);
    let h_loose = state
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 0)
        .map(|(_, r)| r.3 - r.1)
        .expect("应有段落块");
    assert!(
        h_loose > h_default + 4.0,
        "块内行距调大后段落高度应明显增加：default={h_default:.1}, loose={h_loose:.1}"
    );
    theme.paragraph.lh = 1.3;
    run(&mut doc, &mut state, &theme, &mut images, &mut actions);
    let h_tight = state
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 0)
        .map(|(_, r)| r.3 - r.1)
        .expect("应有段落块");
    assert!(
        h_tight < h_default - 4.0,
        "块内行距调小后段落高度应明显减小：default={h_default:.1}, tight={h_tight:.1}"
    );
}

/// 连续回车换行：每一次回车都是一个独立块，每个空块都占完整段落高度并保留块间距，
/// 不能在第二次回车后把前一个空块压回 9px 紧凑空行（那样多按几次也只有一丢丢距离）。
#[test]
fn consecutive_enter_creates_full_height_blank_blocks_with_block_gaps() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut doc = Document::new("hahaaha", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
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
    state.last_cursor = "hahaaha".chars().count();
    let enter = vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }];
    for _ in 0..3 {
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            enter.clone(),
        );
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
    }
    assert_eq!(state.active, 3, "三次回车后应停在第三个新空块");
    assert_eq!(doc.blocks.len(), 4, "原文段落 + 三个回车新建空块");
    let rect_of = |i: usize| {
        state
            .last_block_rects
            .iter()
            .find(|(idx, _)| *idx == i)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("缺少块 {i} 的矩形"))
    };
    let full_h = theme.blank_edit_height();
    for i in [1usize, 2, 3] {
        let r = rect_of(i);
        let h = r.3 - r.1;
        assert!(
            (h - full_h).abs() < 1.5,
            "第 {i} 个回车空块应占完整段落高度 {full_h:.1}px，实际 {h:.1}px"
        );
    }
    for i in [1usize, 2, 3] {
        let prev = rect_of(i - 1);
        let cur = rect_of(i);
        let gap = cur.1 - prev.3;
        assert!(
            (gap - theme.paragraph.spacing).abs() < 0.6,
            "块 {i} 与上一块之间应留块间距 {:.1}px，实际 {gap:.1}px（prev={prev:?}, cur={cur:?}）",
            theme.paragraph.spacing
        );
    }
}

/// 连续回车后在最后一个空块里输入文字：前面由回车产生的空块仍保持完整段落高度与块间距，
/// 不能因为最后一个空块变成普通段落，前面的空块就塌回 9px 紧凑行。
#[test]
fn typing_after_consecutive_enter_keeps_earlier_blank_blocks_full_height() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut doc = Document::new("hahaaha", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    let idle = |doc: &mut Document,
                state: &mut EditorState,
                images: &mut ImageCache,
                actions: &mut Vec<crate::render::Action>| {
        for _ in 0..3 {
            run_editor_frame(&ctx, doc, state, &theme, images, actions, vec![]);
        }
    };
    idle(&mut doc, &mut state, &mut images, &mut actions);
    state.last_cursor = "hahaaha".chars().count();
    let enter = vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }];
    for _ in 0..3 {
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            enter.clone(),
        );
        idle(&mut doc, &mut state, &mut images, &mut actions);
    }
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::Text("x".to_string())],
    );
    idle(&mut doc, &mut state, &mut images, &mut actions);
    assert_eq!(doc.blocks.len(), 4);
    assert!(matches!(doc.blocks[3], Block::Paragraph { .. }));
    let rect_of = |i: usize| {
        state
            .last_block_rects
            .iter()
            .find(|(idx, _)| *idx == i)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("缺少块 {i} 的矩形"))
    };
    let full_h = theme.blank_edit_height();
    for i in [1usize, 2] {
        let r = rect_of(i);
        let h = r.3 - r.1;
        assert!(
            (h - full_h).abs() < 1.5,
            "落字后第 {i} 个回车空块仍应保持完整段落高度 {full_h:.1}px，实际 {h:.1}px"
        );
    }
    for i in [1usize, 2, 3] {
        let prev = rect_of(i - 1);
        let cur = rect_of(i);
        let gap = cur.1 - prev.3;
        assert!(
            (gap - theme.paragraph.spacing).abs() < 0.6,
            "块 {i} 与上一块间距应保持 {:.1}px，实际 {gap:.1}px",
            theme.paragraph.spacing
        );
    }
}

/// 新建空白文档首行显示「开始输入...」占位提示（不与正文同层、不写入文档）；
/// 用户敲下第一个字符的当帧就必须消失，且占位文字贴在正文左缘、与空行光标同中线。
#[allow(deprecated, clippy::too_many_arguments)]
#[test]
fn empty_document_shows_start_hint_and_hides_same_frame_on_first_input() {
    let mut doc = Document::new("", None);
    let mut state = EditorState::default();
    state.focus_req = Some(0);
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();

    let find_hint =
        |shapes: &[egui::epaint::ClippedShape]| -> Option<(egui::Pos2, egui::Color32, f32)> {
            shapes.iter().find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == "开始输入..." => {
                    Some((t.pos, t.fallback_color, t.galley.size().y))
                }
                _ => None,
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
    let (pos, color, height) =
        find_hint(&shown).expect("新建空白文档首行应绘制「开始输入...」占位提示");
    assert_eq!(color, theme.dim, "占位提示应是主题的浅灰次要色");
    assert!(doc.source().is_empty(), "占位提示只绘制，绝不能写进文档");
    let (_, (left, top, _, _)) = state
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 0)
        .copied()
        .expect("空白文档首块应有布局矩形");
    assert!(
        (pos.x - left).abs() < 0.6,
        "占位提示应贴正文左缘 {left:.1}，实际 x={:.1}",
        pos.x
    );
    let expected_cy = top + theme.blank_edit_height() * 0.5;
    assert!(
        ((pos.y + height * 0.5) - expected_cy).abs() < 0.8,
        "占位提示应与空行光标同中线 {expected_cy:.1}，实际中心 {:.1}",
        pos.y + height * 0.5
    );

    // 敲下第一个字符：同一帧占位提示必须消失（不能等下一帧文档写回后才藏）。
    let typed = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::Text("a".into())],
    );
    assert!(
        find_hint(&typed).is_none(),
        "输入第一个字符的当帧，「开始输入...」占位提示必须立即消失"
    );
    assert_eq!(
        doc.source(),
        "a",
        "输入的文字应正常写进文档，不被占位提示干扰"
    );

    // 后续帧文档已有内容，占位提示不再回闪。
    let after = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    assert!(
        find_hint(&after).is_none(),
        "已有内容的文档不应再显示占位提示"
    );
}

/// 回车新增第二块后占位提示消失；只读阅读视图下也不显示「开始输入...」。
#[allow(deprecated, clippy::too_many_arguments)]
#[test]
fn start_hint_hides_after_enter_or_in_read_only_view() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    let has_hint = |shapes: &[egui::epaint::ClippedShape]| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text() == "开始输入...",
            _ => false,
        })
    };

    let mut doc = Document::new("", None);
    let mut state = EditorState::default();
    state.focus_req = Some(0);
    let before = run_editor_frame_shapes(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    assert!(has_hint(&before), "回车前应显示占位提示");
    let after_enter = run_editor_frame_shapes(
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
    assert!(doc.blocks.len() >= 2, "空文档回车应产生第二个块");
    assert!(
        !has_hint(&after_enter),
        "回车出现第二块后整篇不再只有单个空块，占位提示应消失"
    );

    let mut read_doc = Document::new("", None);
    let mut read_state = EditorState::default();
    read_state.read_only = true;
    let reading = run_editor_frame_shapes(
        &ctx,
        &mut read_doc,
        &mut read_state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    assert!(
        !has_hint(&reading),
        "阅读视图只读不可编辑，不应显示「开始输入...」占位提示"
    );
}
