use super::harness::*;
use super::*;

/// 加粗按钮：源码用标准 Markdown 的 ** 标记（即时渲染态由 inline_job
/// 隐藏标记、显示粗体），不再写 <strong>。
#[test]
fn bold_button_writes_markdown_stars() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("加粗这段文字", None);
    app.editor.last_sel = Some((0, 2, 6)); // 选中「这段文字」
    app.execute(Command::Bold, &ctx);
    assert_eq!(app.doc.source(), "加粗**这段文字**");
}

/// 即时渲染态：inline_job 把 **...** 的内容渲染为粗体、标记隐藏。
#[test]
fn inline_job_renders_stars_as_bold() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let job = crate::render::inline_job("**粗体**", &theme, 16.0, theme.text, 400.0, None, None);
    assert!(
            job.sections.iter().any(|sec| {
                matches!(&sec.format.font_id.family, egui::FontFamily::Name(n) if n.as_ref() == "markd-bold")
            }),
            "双星号内容应以粗体字体渲染: {job:?}"
        );
}

/// 选中文字快捷栏：真实拖选后出现、锚在选区上方；点「加粗」按钮直接作用到
/// 拖选的文字上，且不会把选区丢掉。
#[test]
fn selbar_appears_on_drag_selection_and_bold_click_applies() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("加粗这段文字", None);
    app.home = false;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (pos, size) = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text().contains("加粗这段文字") && t.pos.y > EDITOR_TOP =>
            {
                Some((t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("应渲染普通段落");
    let start = pos + egui::vec2(2.0, size.y * 0.5);
    let end = pos + egui::vec2(size.x - 2.0, size.y * 0.5);
    drag_select(&ctx, &mut app, &mut frame, start, end);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let bar = app
        .selbar
        .last_bar_rect
        .expect("拖选后应显示选中文字快捷栏");
    assert!(bar.height() > 40.0, "快捷栏应有完整高度: {bar:?}");
    // 最左侧是「清除格式」（宽 50）与分隔线；「加粗」位于它们之后，按钮 40×42。
    let bold_center = egui::pos2(bar.left() + 137.0, bar.top() + 5.0 + 21.0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(bold_center)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    click_at(&ctx, &mut app, &mut frame, bold_center);
    assert!(
        app.doc.source().contains("**加粗这段文字**"),
        "点快捷栏加粗应把选中文字包成 **…**: {}",
        app.doc.source()
    );
}

/// 在代码块里拖选一段代码时不弹出行内格式快捷工具栏（快捷栏按钮对纯代码无意义）。
#[test]
fn selbar_hidden_when_selecting_code_inside_code_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("```rust\nlet alpha = 1;\n```", None);
    app.home = false;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (pos, size) = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text().contains("let alpha") && t.pos.y > EDITOR_TOP =>
            {
                Some((t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("应渲染代码块文本");
    let start = pos + egui::vec2(2.0, size.y * 0.5);
    let end = pos + egui::vec2(size.x - 2.0, size.y * 0.5);
    drag_select(&ctx, &mut app, &mut frame, start, end);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.editor.selbar_anchor.is_none(),
        "代码块选区不应生成快捷栏锚点"
    );
    assert!(
        app.selbar.last_bar_rect.is_none(),
        "在代码块里选中代码不应弹出快捷工具栏"
    );
}

/// 行内代码选区也要弹出快捷格式栏：浮条里的「清除格式」可以把行内代码退化成普通文字。
#[test]
fn selbar_shown_when_selecting_inline_code() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("前文 `let alpha = 1;` 后文", None);
    app.home = false;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (a, z) = app.doc.blocks[0]
        .inline_code_ranges()
        .into_iter()
        .next()
        .expect("应识别出行内代码范围");
    assert!(a + 1 < z, "行内代码应至少两字符宽: {a}..{z}");
    app.editor.cross_sel = Some((0, a + 1, 0, z - 1));
    app.editor.last_sel = Some((0, a + 1, z - 1));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.selbar.last_bar_rect.is_some(),
        "行内代码选区应弹出快捷工具栏，供「清除格式」使用"
    );
    assert!(app.selbar_anchor.is_some(), "行内代码选区应生成快捷栏锚点");
}

/// 先选正文弹出快捷栏、再改选代码块时，快捷栏必须立即消失，不能残留旧锚点。
#[test]
fn selbar_hidden_after_switching_from_text_to_code_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("正文段落\n\n```rust\nlet beta = 2;\n```", None);
    app.home = false;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    app.editor.cross_sel = Some((0, 0, 0, 2));
    app.editor.last_sel = Some((0, 0, 2));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.selbar.last_bar_rect.is_some(), "先选正文应显示快捷栏");
    let code_bi = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Code { .. }))
        .expect("应解析出代码块");
    app.editor.cross_sel = Some((code_bi, 0, code_bi, 3));
    app.editor.last_sel = Some((code_bi, 0, 3));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.selbar.last_bar_rect.is_none(),
        "改选代码块后旧快捷栏必须立即消失"
    );
    assert!(app.selbar_anchor.is_none(), "代码块选区不应保留快捷栏锚点");
}

/// 快捷栏「上标 / 下标」按钮把选区包成 <sup>/<sub>，再点一次取消。
#[test]
fn selbar_superscript_and_subscript_toggle_selection() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("水分子 x2", None);
    app.home = false;
    app.editor.focus_req = Some(0);
    app.editor.cross_sel = Some((0, 0, 0, 3));
    app.apply_selbar_action(markd_ui_selbar::Action::Superscript, &ctx);
    assert_eq!(app.doc.source(), "<sup>水分子</sup> x2");
    app.editor.cross_sel = Some((0, 0, 0, 3));
    app.apply_selbar_action(markd_ui_selbar::Action::Superscript, &ctx);
    assert_eq!(app.doc.source(), "水分子 x2");
    app.editor.cross_sel = Some((0, 4, 0, 6));
    app.apply_selbar_action(markd_ui_selbar::Action::Subscript, &ctx);
    assert_eq!(app.doc.source(), "水分子 <sub>x2</sub>");
    // 活动块编辑态：选区只含可见文字（缓冲区下标 5..8），再点「上标」应取消。
    app.doc = Document::new("<sup>水分子</sup> x2", None);
    app.editor.cross_sel = None;
    app.editor.active = 0;
    app.editor.sel = Some((5, 8));
    app.editor.last_sel = Some((0, 5, 8));
    app.apply_selbar_action(markd_ui_selbar::Action::Superscript, &ctx);
    assert_eq!(app.doc.source(), "水分子 x2");
}

/// 快捷栏的字体颜色按钮：点开调色板、点色块后给选中文字套上
/// `<span style="color:#…">`，调色板随即关闭。
#[test]
fn selbar_color_palette_applies_text_color() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("给这段文字上色", None);
    app.home = false;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (pos, size) = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text().contains("给这段文字上色") && t.pos.y > EDITOR_TOP =>
            {
                Some((t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("应渲染普通段落");
    drag_select(
        &ctx,
        &mut app,
        &mut frame,
        pos + egui::vec2(2.0, size.y * 0.5),
        pos + egui::vec2(size.x - 2.0, size.y * 0.5),
    );
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let bar = app.selbar.last_bar_rect.expect("拖选后应显示快捷栏");
    // P1 在浮条最左侧新增「✦ AI」按钮（宽 50 + 间隔 2），后续按钮整体右移 52。
    let color_center = egui::pos2(bar.left() + 529.0 + 52.0 + 25.0, bar.top() + 26.0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(color_center)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    click_at(&ctx, &mut app, &mut frame, color_center);
    assert_eq!(app.selbar.palette, Some(markd_ui_selbar::Palette::Color));
    let pal = app.selbar.last_pal_rect.expect("字体颜色调色板应已打开");
    let swatch = egui::pos2(pal.left() + 10.0 + 12.5, pal.top() + 41.5);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(swatch)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    click_at(&ctx, &mut app, &mut frame, swatch);
    assert!(
        app.doc.source().contains("<span style=\"color:#1f2937\">"),
        "点第一个色块应写出墨黑颜色 span: {}",
        app.doc.source()
    );
    assert!(app.selbar.palette.is_none(), "选色后调色板应关闭");
}

/// 选中文字后移动鼠标，快捷栏必须停在原位，不能跟着指针漂移。
#[test]
fn selbar_stays_put_when_pointer_moves_after_selection() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("选中这段文字后移动鼠标快捷栏不能跟跑", None);
    app.home = false;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (pos, size) = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text().contains("选中这段文字") && t.pos.y > EDITOR_TOP =>
            {
                Some((t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("应渲染普通段落");
    let y = pos.y + size.y * 0.5;
    drag_select(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(pos.x + 2.0, y),
        egui::pos2(pos.x + size.x * 0.62, y),
    );
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let before = app.selbar.last_bar_rect.expect("拖选后应显示快捷栏");
    // 松手后在段落里四处移动鼠标（不能点，只移动）。
    for x in [pos.x + 12.0, pos.x + size.x * 0.45, pos.x + size.x * 0.82] {
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(egui::pos2(x, y))],
        );
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        let now = app.selbar.last_bar_rect.expect("鼠标移动不应收起快捷栏");
        assert!(
            (now.min - before.min).length() < 0.01,
            "鼠标移动后快捷栏不应漂移：before={before:?}, now={now:?}"
        );
    }
}

/// 回归：已有正文选区时点击工具条选项卡或下方功能按钮，快捷格式栏必须收起，
/// 不能在松手后重新冒出来盖住工具条。
#[test]
fn selbar_dismisses_when_clicking_toolbar_tabs_and_function_buttons() {
    fn text_pos(
        shapes: &[egui::epaint::ClippedShape],
        label: &str,
        min_y: f32,
        max_y: f32,
    ) -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    (p.y >= min_y && p.y <= max_y).then_some(p)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("未找到文字「{label}」"))
    }
    fn select_paragraph(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame) {
        for _ in 0..3 {
            run_real_frame_stable_ext(ctx, app, frame, vec![]);
        }
        let (shapes, _) = run_real_frame_stable_ext(ctx, app, frame, vec![]);
        let (pos, size) = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text().contains("加粗这段文字") && t.pos.y > EDITOR_TOP =>
                {
                    Some((t.pos, t.galley.size()))
                }
                _ => None,
            })
            .expect("应渲染普通段落");
        let y = pos.y + size.y * 0.5;
        drag_select(
            ctx,
            app,
            frame,
            egui::pos2(pos.x + 2.0, y),
            egui::pos2(pos.x + size.x - 2.0, y),
        );
        for _ in 0..4 {
            run_real_frame_stable_ext(ctx, app, frame, vec![]);
        }
        let bar = app.selbar.last_bar_rect.expect("拖选文字后应先显示快捷栏");
        assert!(bar.width() > 100.0, "快捷栏尺寸异常：{bar:?}");
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("加粗这段文字", None);
    app.home = false;
    app.config.show_toolbar = true;
    app.toolbar_tab = ToolbarTab::Start;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();

    // 1) 点击顶部选项卡「视图」。
    select_paragraph(&ctx, &mut app, &mut frame);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let view_tab = text_pos(
        &shapes,
        "视图",
        TITLEBAR_HEIGHT,
        TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT,
    );
    click_at(&ctx, &mut app, &mut frame, view_tab);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.toolbar_tab, ToolbarTab::View);
    assert!(
        app.selbar.last_bar_rect.is_none(),
        "点击顶部选项卡后快捷栏不应重新出现：{:?}",
        app.selbar.last_bar_rect
    );

    // 2) 切回「开始」，重新拖选，再点底部功能按钮「引用」。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let start_tab = text_pos(
        &shapes,
        "开始",
        TITLEBAR_HEIGHT,
        TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT,
    );
    click_at(&ctx, &mut app, &mut frame, start_tab);
    assert_eq!(app.toolbar_tab, ToolbarTab::Start);
    select_paragraph(&ctx, &mut app, &mut frame);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let quote_btn = text_pos(&shapes, "引用", TOOLBOX_AREA_TOP, TOP_BARS_HEIGHT);
    click_at(&ctx, &mut app, &mut frame, quote_btn);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.selbar.last_bar_rect.is_none(),
        "点击底部功能按钮后快捷栏不应重新出现：{:?}",
        app.selbar.last_bar_rect
    );
    assert!(
        app.doc.source().trim_start().starts_with('>'),
        "点击「引用」应照常作用于选区，源码：{}",
        app.doc.source()
    );

    // 3) 再选中文字，点击行内格式按钮「加粗」：操作照常生效，快捷栏仍保持收起。
    select_paragraph(&ctx, &mut app, &mut frame);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let bold_btn = text_pos(&shapes, "加粗", TOOLBOX_AREA_TOP, TOP_BARS_HEIGHT);
    click_at(&ctx, &mut app, &mut frame, bold_btn);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.selbar.last_bar_rect.is_none(),
        "点击行内格式按钮后快捷栏不应重新出现：{:?}",
        app.selbar.last_bar_rect
    );
    assert!(
        app.doc.source().contains("**加粗这段文字**"),
        "点击「加粗」应把选区包成 **…**，源码：{}",
        app.doc.source()
    );
}

/// 快捷栏只属于主编辑区：点标题栏「主界面」或切到别的标签后必须立刻收起，
/// 并且不能从首页回到带旧选区的标签时自己弹回来；重新拖选后才再次出现。
#[test]
fn selbar_hidden_on_home_and_tab_switch() {
    fn title_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label && t.pos.y < TITLEBAR_HEIGHT => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("标题栏上应有「{label}」"))
    }
    fn drag_select_text(
        ctx: &egui::Context,
        app: &mut MarkdApp,
        frame: &mut eframe::Frame,
        needle: &str,
    ) {
        for _ in 0..3 {
            run_real_frame_stable_ext(ctx, app, frame, vec![]);
        }
        let (shapes, _) = run_real_frame_stable_ext(ctx, app, frame, vec![]);
        let (pos, size) = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text().contains(needle) && t.pos.y > EDITOR_TOP =>
                {
                    Some((t.pos, t.galley.size()))
                }
                _ => None,
            })
            .expect("应渲染测试段落");
        let y = pos.y + size.y * 0.5;
        drag_select(
            ctx,
            app,
            frame,
            egui::pos2(pos.x + 2.0, y),
            egui::pos2(pos.x + size.x - 2.0, y),
        );
        for _ in 0..4 {
            run_real_frame_stable_ext(ctx, app, frame, vec![]);
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.new_document(); // 新建标签页一
    app.new_document(); // 新建标签页二
    app.switch_tab(0);
    app.doc = Document::new("加粗这段文字", None);
    app.editor.focus_req = Some(0);
    app.config.show_toolbar = true;

    drag_select_text(&ctx, &mut app, &mut frame, "加粗这段文字");
    let bar = app.selbar.last_bar_rect.expect("拖选正文后应先显示快捷栏");
    assert!(
        bar.top() >= TOP_BARS_HEIGHT - 2.0,
        "快捷栏必须落在主编辑区内（工具条下方），实际 {bar:?}"
    );

    // 1) 切到另一个标签：快捷栏不能跟过去，也不能停在标题栏下方。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let tab2 = title_pos(&shapes, "新建标签页二");
    click_at(&ctx, &mut app, &mut frame, tab2);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.active, 1, "应切到第二个标签");
    assert!(
        app.selbar.last_bar_rect.is_none(),
        "切换标签后快捷栏不应显示：{:?}",
        app.selbar.last_bar_rect
    );

    // 2) 点标题栏「主界面」：快捷栏不能留在标题栏 / 首页上。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let home = title_pos(&shapes, "主界面");
    click_at(&ctx, &mut app, &mut frame, home);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.home, "应已回到主界面");
    assert!(
        app.selbar.last_bar_rect.is_none(),
        "主界面上不应显示快捷栏：{:?}",
        app.selbar.last_bar_rect
    );

    // 3) 从主界面点回原来带旧选区的标签：旧选区不能把快捷栏带回来。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let tab1 = title_pos(&shapes, "新建标签页一");
    click_at(&ctx, &mut app, &mut frame, tab1);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(!app.home && app.active == 0, "应回到第一个标签");
    assert!(
        app.selbar.last_bar_rect.is_none(),
        "回到带旧选区的标签时快捷栏不应自己弹出：{:?}",
        app.selbar.last_bar_rect
    );

    // 4) 用户重新拖选同一段文字（选区坐标不变）后仍应正常弹出。
    drag_select_text(&ctx, &mut app, &mut frame, "加粗这段文字");
    assert!(
        app.selbar.last_bar_rect.is_some(),
        "重新拖选正文后快捷栏应恢复显示"
    );
}

/// 活动块内用键盘 / 原生选区选中行内代码：缓冲下标与 plain 下标错位时仍应
/// 显示快捷栏（清除格式支持行内代码）；改选后面的普通文字同样正常显示。
#[test]
fn selbar_shown_for_inline_code_selection_in_active_edit() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("前文 **加粗** `code_here` 后文", None);
    app.home = false;
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    let buf = crate::editor::block_buffer(&app.doc.blocks[0]);
    let (a, z) = crate::ast::inline_code_ranges_in_source(&buf)
        .into_iter()
        .next()
        .expect("编辑缓冲里应识别出行内代码");
    let (pa, pz) = app.doc.blocks[0]
        .inline_code_ranges()
        .into_iter()
        .next()
        .expect("plain 里应识别出行内代码");
    assert_ne!(
        (a, z),
        (pa, pz),
        "测试文本应让编辑缓冲下标与 plain 下标错位（含 ** 与反引号）"
    );

    app.editor.select_req = Some((0, a, z));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.editor.last_sel.is_some(),
        "select_req 应在活动块里建立原生选区"
    );
    assert!(
        app.selbar.last_bar_rect.is_some(),
        "选中行内代码应弹出快捷栏：{:?}",
        app.selbar.last_bar_rect
    );
    assert!(app.selbar_anchor.is_some(), "行内代码选区应保留快捷栏锚点");

    // 改选行内代码后的普通文字：不能被误判成代码。
    let tail_start = buf.chars().count() - 2; // 「后文」
    app.editor.select_req = Some((0, tail_start, tail_start + 2));
    for _ in 0..5 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.selbar.last_bar_rect.is_some(),
        "选中行内代码之后的普通文字应恢复快捷栏：{:?}",
        app.selbar.last_bar_rect
    );
}

/// 跨块拖选落在行内代码上时也显示快捷栏；选行内代码或代码后的普通文字都应
/// 正常显示（缓冲下标 / plain 下标错位时不能漏弹）。
#[test]
fn selbar_plain_cross_selection_handles_inline_code_offsets() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("前文 **加粗** `code_here` 后文", None);
    app.home = false;
    app.editor.focus_req = Some(0);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let ranges = app.doc.blocks[0].inline_code_ranges();
    let (a, z) = ranges
        .first()
        .copied()
        .expect("应识别出行内代码 plain 区间");
    app.editor.cross_sel = Some((0, a, 0, z));
    app.editor.last_sel = Some((0, a, z));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.selbar.last_bar_rect.is_some(),
        "跨块选区落在行内代码上时应弹出快捷栏：{:?}",
        app.selbar.last_bar_rect
    );

    let len = app.doc.blocks[0].plain().chars().count();
    app.editor.cross_sel = Some((0, len - 2, 0, len));
    app.editor.last_sel = Some((0, len - 2, len));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.selbar.last_bar_rect.is_some(),
        "选中行内代码之后的普通文字不应被误判为代码：{:?}",
        app.selbar.last_bar_rect
    );
}

/// 代码组里选中代码同样不弹出快捷栏。
#[test]
fn selbar_hidden_when_selecting_code_group() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("段落", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.execute(Command::CodeGroup, &ctx);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let bi = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::CodeGroup { .. }))
        .expect("应插入代码组");
    app.editor.cross_sel = Some((bi, 0, bi, 4));
    app.editor.last_sel = Some((bi, 0, 4));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.selbar.last_bar_rect.is_none(),
        "选中代码组不应弹出快捷栏：{:?}",
        app.selbar.last_bar_rect
    );
    assert!(app.selbar_anchor.is_none(), "代码组选区不应保留快捷栏锚点");
}

/// 选中图片块（单/多图段落、`<figure>` 图注块）时不弹出文字格式快捷栏；
/// 改选回正文后仍应正常恢复。
#[test]
fn selbar_hidden_when_selecting_image_blocks() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new(
        "正文段落\n\n![示例图片](imgs/a.png)\n\n<figure style=\"text-align: center\">\n<img src=\"imgs/b.png\" alt=\"图\" />\n<figcaption>图注</figcaption>\n</figure>",
        None,
    );
    app.home = false;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    // 前置条件：先选正文，快捷栏正常出现。
    app.editor.cross_sel = Some((0, 0, 0, 2));
    app.editor.last_sel = Some((0, 0, 2));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.selbar.last_bar_rect.is_some(),
        "选中正文应正常显示快捷栏"
    );

    let image_bi = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Paragraph { .. }) && b.is_image_only())
        .expect("应解析出图片段落");
    let figure_bi = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Div { .. }) && b.is_image_only())
        .expect("应解析出 figure 图注块");

    // 图片段落选区：锚点与快捷栏都必须消失。
    app.editor.active = image_bi;
    app.editor.cross_sel = Some((image_bi, 0, image_bi, 4));
    app.editor.last_sel = Some((image_bi, 0, 4));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.editor.selbar_anchor.is_none(),
        "选中图片段落不应生成快捷栏锚点"
    );
    assert!(
        app.selbar.last_bar_rect.is_none(),
        "选中图片段落不应弹出快捷栏"
    );

    // 活动块编辑态直接选中图片源码（Ctrl+A / Shift+方向键）：同样不弹。
    app.editor.cross_sel = None;
    app.editor.sel = Some((0, 8));
    app.editor.last_sel = Some((image_bi, 0, 8));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.editor.selbar_anchor.is_none(),
        "编辑态选中图片源码不应生成快捷栏锚点"
    );
    assert!(
        app.selbar.last_bar_rect.is_none(),
        "编辑态选中图片源码不应弹出快捷栏"
    );

    // figure 图注块：选区经过它同样不弹。
    app.editor.sel = None;
    app.editor.active = figure_bi;
    app.editor.cross_sel = Some((figure_bi, 0, figure_bi, 4));
    app.editor.last_sel = Some((figure_bi, 0, 4));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.editor.selbar_anchor.is_none() && app.selbar.last_bar_rect.is_none(),
        "选中 figure 图注块不应弹出快捷栏"
    );

    // 改选回正文：快捷栏恢复，确认不是永久禁用。
    app.editor.active = 0;
    app.editor.cross_sel = Some((0, 0, 0, 2));
    app.editor.last_sel = Some((0, 0, 2));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.selbar.last_bar_rect.is_some(),
        "改选回正文后快捷栏应恢复显示"
    );
}

/// 引用块内拖选一段文字后点快捷栏「加粗」：选区被包成 `**…**`，
/// 且只有加粗片段切到 markd-bold 字族（引用正文基础字重是常规体，不能整段预先加粗，
/// 否则点加粗在视觉上看不出任何变化）。
#[test]
fn quote_bold_from_selbar_actually_turns_selected_text_bold() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("> 引用文字测试", None);
    app.home = false;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (pos, size) = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text().contains("引用文字测试") && t.pos.y > EDITOR_TOP =>
            {
                for sec in &t.galley.job.sections {
                    assert!(
                        !is_bold_family(&sec.format.font_id.family),
                        "引用正文基础字重不应是粗体: {:?}",
                        t.galley.job
                    );
                }
                Some((t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("应渲染引用文字");
    let start = pos + egui::vec2(2.0, size.y * 0.5);
    let end = pos + egui::vec2(size.x * 0.55, size.y * 0.5);
    drag_select(&ctx, &mut app, &mut frame, start, end);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let bar = app
        .selbar
        .last_bar_rect
        .expect("拖选后应显示选中文字快捷栏");
    let bold_center = egui::pos2(bar.left() + 137.0, bar.top() + 5.0 + 21.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(bold_center)],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    click_at(&ctx, &mut app, &mut frame, bold_center);
    assert_eq!(
        app.doc.source(),
        "> **引用文**字测试",
        "加粗应只包裹选中的引用文字"
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let mut bold_text = String::new();
    let mut regular_text = String::new();
    for cs in &shapes {
        if let egui::Shape::Text(t) = &cs.shape
            && t.galley.text().contains("引用文")
            && t.pos.y > EDITOR_TOP
        {
            for sec in &t.galley.job.sections {
                let r = sec.byte_range.start.0..sec.byte_range.end.0;
                let seg = &t.galley.job.text[r];
                if is_bold_family(&sec.format.font_id.family) {
                    bold_text.push_str(seg);
                } else {
                    regular_text.push_str(seg);
                }
            }
        }
    }
    assert_eq!(bold_text, "引用文", "被选中的引用文字应切到粗体字族");
    assert!(
        regular_text.contains("字测试"),
        "未选中的引用文字保持常规字重: {regular_text:?}"
    );
}

fn is_bold_family(family: &egui::FontFamily) -> bool {
    matches!(family, egui::FontFamily::Name(n) if n.as_ref() == "markd-bold")
}

/// 引用块编辑态点快捷栏「高亮」选色：写入 `<span style="background:#…">` 后，
/// 引用编辑态必须把 span 标签隐藏并真正铺出高亮底色（之前普通 inline_job
/// 会把标签当源码露出、不铺底色，看起来像点高亮没有任何反应）。
#[test]
fn quote_highlight_palette_renders_background_in_edit_state() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("> 引用文字测试", None);
    app.home = false;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (pos, size) = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text().contains("引用文字测试") && t.pos.y > EDITOR_TOP =>
            {
                Some((t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("应渲染引用文字");
    let start = pos + egui::vec2(2.0, size.y * 0.5);
    let end = pos + egui::vec2(size.x * 0.55, size.y * 0.5);
    drag_select(&ctx, &mut app, &mut frame, start, end);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    app.apply_highlight_rgb([255, 235, 130]);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        "> <span style=\"background:#ffeb82\">引用文</span>字测试",
        "高亮颜色应包住选中的引用文字"
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let yellow = egui::Color32::from_rgb(255, 235, 130);
    let mut highlighted = String::new();
    let mut visible_source = String::new();
    for cs in &shapes {
        if let egui::Shape::Text(t) = &cs.shape
            && t.galley.text().contains("引用文")
            && t.pos.y > EDITOR_TOP
        {
            for sec in &t.galley.job.sections {
                let r = sec.byte_range.start.0..sec.byte_range.end.0;
                let seg = &t.galley.job.text[r];
                let visible = sec.format.font_id.size >= 1.0 && sec.format.color.a() > 0;
                if !visible {
                    continue;
                }
                visible_source.push_str(seg);
                if sec.format.background == yellow {
                    highlighted.push_str(seg);
                }
            }
        }
    }
    assert_eq!(
        highlighted, "引用文",
        "选中文字应铺上高亮底色，实际可见文本: {visible_source:?}"
    );
    assert_eq!(
        visible_source, "引用文字测试",
        "span 标签必须隐藏，不能当源码露在引用正文里"
    );
}

/// 回归：列表项里的行内代码在编辑态也要保留行内代码芯片，并把光标落到代码
/// 正文首字之前时露出反引号（部分源码模式）；此前列表编辑缓冲把反引号剥掉，
/// 点击首字看不到源码。
#[test]
fn list_inline_code_reveals_ticks_before_first_char() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("- 前缀`代码块`后缀", None);
    app.home = false;
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..5 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let visible_list_text = |shapes: &[egui::epaint::ClippedShape]| {
        let mut out = String::new();
        for cs in shapes {
            if let egui::Shape::Text(t) = &cs.shape
                && t.galley.text().contains("代码块")
                && t.pos.y > EDITOR_TOP
            {
                for sec in &t.galley.job.sections {
                    let r = sec.byte_range.start.0..sec.byte_range.end.0;
                    if sec.format.font_id.size >= 1.0 && sec.format.color.a() > 0 {
                        out.push_str(&t.galley.job.text[r]);
                    }
                }
                break;
            }
        }
        out
    };
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let before = visible_list_text(&shapes);
    assert_eq!(
        before, "前缀代码块后缀",
        "进入列表编辑态后行内代码仍应按芯片显示、反引号隐藏"
    );
    // 点击「代码块」首字左侧的插入点：进入部分源码模式，一对反引号露出。
    let (pos, g) = editor_galley(&shapes, "代码块", EDITOR_TOP);
    let code_start = char_index_of(g, "代码块");
    let first_char = g.pos_from_cursor(egui::text::CCursor::new(code_start));
    let click_pos = egui::pos2(
        pos.x + first_char.left() + 1.0,
        pos.y + first_char.center().y,
    );
    click_at(&ctx, &mut app, &mut frame, click_pos);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let after = visible_list_text(&shapes);
    assert_eq!(
        after, "前缀`代码块`后缀",
        "光标落在代码首字之前时应露出成对反引号"
    );
    // 再点进代码正文内部：反引号收起，保持芯片渲染、不跳版。
    let (pos, g) = editor_galley(&shapes, "代码块", EDITOR_TOP);
    let inside_idx = char_index_of(g, "代码块") + 2;
    let inside = g.pos_from_cursor(egui::text::CCursor::new(inside_idx));
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(pos.x + inside.center().x, pos.y + inside.center().y),
    );
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        visible_list_text(&shapes),
        "前缀代码块后缀",
        "点击代码正文内部应恢复芯片渲染、反引号隐藏"
    );
}

/// 回归：引用块内带颜色的文字，点击正文内部必须保持富文本渲染（span 标签
/// 隐藏、版式不跳）；只有点击正文首字之前的插入点才进入部分源码模式露出标签。
#[test]
fn quote_color_click_inside_body_keeps_span_tags_hidden() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let src = "> jd<span style=\"color:#47d45b\">sdjsjddjdj</span>";
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..5 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let visible_quote = |shapes: &[egui::epaint::ClippedShape]| {
        let mut out = String::new();
        for cs in shapes {
            if let egui::Shape::Text(t) = &cs.shape
                && t.galley.text().contains("sdjsj")
                && t.pos.y > EDITOR_TOP
            {
                for sec in &t.galley.job.sections {
                    let r = sec.byte_range.start.0..sec.byte_range.end.0;
                    if sec.format.font_id.size >= 1.0 && sec.format.color.a() > 0 {
                        out.push_str(&t.galley.job.text[r]);
                    }
                }
                break;
            }
        }
        out
    };
    // 点进彩色正文中间：保持富文本，标签不露出。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (pos, g) = editor_galley(&shapes, "sdjsj", EDITOR_TOP);
    let body_idx = char_index_of(g, "sdjsj") + 2;
    let inside_pos = pos
        + g.pos_from_cursor(egui::text::CCursor::new(body_idx))
            .center()
            .to_vec2();
    click_at(&ctx, &mut app, &mut frame, inside_pos);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let visible = visible_quote(&shapes);
    assert!(
        !visible.contains("<span") && !visible.contains("</span>"),
        "点击彩色正文内部不应露出 span 标签: {visible:?}"
    );
    assert_eq!(visible, "jdsdjsjddjdj", "正文应保持完整富文本显示");
    // 再点正文首字之前的边界插入点：此时才露出成对标签（部分源码模式）。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (pos, g) = editor_galley(&shapes, "sdjsj", EDITOR_TOP);
    let open_end = char_index_of(g, "sdjsj");
    let boundary_pos = pos
        + g.pos_from_cursor(egui::text::CCursor::new(open_end))
            .left_center()
            .to_vec2()
        + egui::vec2(0.5, 0.0);
    click_at(&ctx, &mut app, &mut frame, boundary_pos);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let visible = visible_quote(&shapes);
    assert!(
        visible.contains("<span") && visible.contains("</span>"),
        "点击正文首字之前的边界插入点应露出 span 标签: {visible:?}"
    );
}

/// 回归：引用块里给文字加字体颜色后，光标落到正文首字之前的插入点进入部分
/// 源码模式（露出 `<span …>` / `</span>`），在开标签上拖选（即使按在 `<` 的
/// 右半边）再按退格，必须精确删掉整段 HTML 标签源码，不能把选区错映射到正文、
/// 把正文删掉。

/// 回归：行内公式在光标落到首字前的边界后进入部分源码模式（`$E = mc^2$`
/// 的定界符露出），左侧 `$` 必须和公式内容一起参与拖选/删除。此前 `$` 被
/// `glyph_flags` 当成隐藏标记、按 plain 坐标换算，拖选蓝底从 `E` 才开始，
/// 左侧 `$` 选不中；光标不在边界时定界符本身应保持隐藏（由 inline_job 单测钉住）。
#[test]
fn inline_math_left_dollar_is_selectable_and_deletable() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let src = "$E = mc^2$";
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..5 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    // 默认光标不在公式首字前，`$` 定界符隐藏；先把光标落到首字前（开 `$`
    // 之后的插入点）进入部分源码模式，再验证露出的源码可以整段拖选删除。
    app.editor.caret_req = Some((0, 1));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (pos, g) = editor_galley(&shapes, "$E = mc^2$", EDITOR_TOP);
    let len = src.chars().count();
    let y = pos.y + g.size().y * 0.5;
    // 起点落在最左侧 `$` 的字符格内（右半边也算），终点拖到公式末尾之后。
    let start = egui::pos2(
        g.pos_from_cursor(egui::text::CCursor::new(0)).left() + pos.x + 1.0,
        y,
    );
    let end = egui::pos2(
        g.pos_from_cursor(egui::text::CCursor::new(len)).left() + pos.x + 1.0,
        y,
    );
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.editor.cross_sel, None,
        "可见行内公式源码的拖选应交给原生缓冲区选区，不能按 plain 坐标丢掉 `$`"
    );
    assert_eq!(
        app.editor.sel,
        Some((0, len)),
        "选区必须完整覆盖 `$E = mc^2$`（含最左侧 `$`），实际 {:?}",
        app.editor.sel
    );
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    for _ in 0..3 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        "",
        "退格应删除包含左侧 `$` 的整段行内公式源码，实际 {:?}",
        app.doc.source()
    );
}

/// 行内公式与标题 / 行内代码同口径：点击公式正文（光标在正文内部）时
/// `$` 定界符隐藏，不进入部分源码模式；只有光标落到公式首字之前的
/// 插入点才露出 `$…$` 源码，方便改公式。
#[test]
fn inline_math_delimiters_reveal_only_at_first_char_boundary() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("前 $x+y$ 后", None);
    app.home = false;
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..5 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let visible = |shapes: &[egui::epaint::ClippedShape]| {
        let mut out = String::new();
        for cs in shapes {
            if let egui::Shape::Text(t) = &cs.shape
                && t.galley.text().contains("x+y")
                && t.pos.y > EDITOR_TOP
            {
                for sec in &t.galley.job.sections {
                    let r = sec.byte_range.start.0..sec.byte_range.end.0;
                    if sec.format.font_id.size >= 1.0 && sec.format.color.a() > 0 {
                        out.push_str(&t.galley.job.text[r]);
                    }
                }
                break;
            }
        }
        out
    };
    // 光标在公式正文内部（`x` 之后）：不露出 `$`，正文保持可见。
    app.editor.caret_req = Some((0, 4));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let inside = visible(&shapes);
    assert_eq!(
        inside, "前 x+y 后",
        "光标在公式正文内部时定界符应隐藏，实际可见文本 {inside:?}"
    );
    // 光标落在公式首字 `x` 之前的插入点（开 `$` 之后）：露出 `$…$`。
    app.editor.caret_req = Some((0, 3));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let boundary = visible(&shapes);
    assert_eq!(
        boundary, "前 $x+y$ 后",
        "光标停在公式首字前时应进入部分源码模式，实际可见文本 {boundary:?}"
    );
    // 回到正文内部（`y` 之后）：定界符重新隐藏。
    app.editor.caret_req = Some((0, 6));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let back = visible(&shapes);
    assert_eq!(
        back, "前 x+y 后",
        "光标离开首字前边界后应恢复隐藏定界符，实际可见文本 {back:?}"
    );
}

#[test]
fn quote_visible_span_tag_can_be_selected_and_deleted() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let src = "> jd<span style=\"color:#47d45b\">sdjsjddjdj</span>";
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..5 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    // 把光标放到彩色正文首字之前的插入点，进入部分源码模式：成对 span 标签露出。
    // （点击正文保持富文本、点首字前才露出由 quote_inline_job 单测与边界光标口径
    // 共同保证；这里直接落光标，避免紧接着的拖选被 egui 当成双击选词。）
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (_, g) = editor_galley(&shapes, "sdjsj", EDITOR_TOP);
    let open_end = char_index_of(g, "sdjsj");
    app.editor.caret_req = Some((0, open_end));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    // 拖选整个 `<span …>` 开标签：起点故意落在 `<` 的右半边，验证尖括号也会被纳入。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (pos, g) = editor_galley(&shapes, "<span", EDITOR_TOP);
    let idx0 = char_index_of(g, "<span");
    let idx1 = char_index_of(g, ">sdjsj") + 1;
    let y = pos.y + g.size().y * 0.5;
    let start = egui::pos2(
        g.pos_from_cursor(egui::text::CCursor::new(idx0)).left() + pos.x + 1.0,
        y,
    );
    let end = pos
        + g.pos_from_cursor(egui::text::CCursor::new(idx1))
            .center()
            .to_vec2();
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let open_len = "<span style=\"color:#47d45b\">".chars().count();
    assert_eq!(
        app.editor.cross_sel, None,
        "可见 HTML span 标签的拖选应交给原生缓冲区选区，不能按 plain 坐标错映射"
    );
    assert_eq!(
        app.editor.sel,
        Some((idx0, idx0 + open_len)),
        "原生选区必须完整覆盖开标签（含最左边的 `<`）"
    );
    // 退格删除：只删掉选中的开标签源码，正文与闭标签原样保留。
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    for _ in 0..3 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        "> jdsdjsjddjdj</span>",
        "应精确删除选中的 HTML 开标签源码，不能误删正文"
    );
}

#[test]
fn selbar_ai_is_leftmost_and_clear_format_clears_selection() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("**加粗文字**", None);
    app.home = false;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (pos, size) = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text().contains("加粗文字") && t.pos.y > EDITOR_TOP =>
            {
                Some((t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("应渲染普通段落");
    drag_select(
        &ctx,
        &mut app,
        &mut frame,
        pos + egui::vec2(2.0, size.y * 0.5),
        pos + egui::vec2(size.x - 2.0, size.y * 0.5),
    );
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let bar = app
        .selbar
        .last_bar_rect
        .expect("拖选后应显示选中文字快捷栏");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let ai_x = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text().contains("AI")
                    && t.pos.x >= bar.left()
                    && t.pos.x <= bar.right()
                    && t.pos.y >= bar.top()
                    && t.pos.y <= bar.bottom() =>
            {
                Some(t.pos.x)
            }
            _ => None,
        })
        .expect("浮条应渲染「✦ AI」按钮");
    let clear_x = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "清除格式" => Some(t.pos.x),
            _ => None,
        })
        .expect("浮条应渲染「清除格式」按钮");
    let bold_x = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "加粗" && t.pos.y > TOOLBOX_AREA_TOP => {
                Some(t.pos.x)
            }
            _ => None,
        })
        .expect("浮条应渲染「加粗」按钮");
    assert!(
        ai_x < clear_x && clear_x < bold_x,
        "「✦ AI」必须排在最左侧，其后是「清除格式」与「加粗」：ai={ai_x}, clear={clear_x}, bold={bold_x}"
    );
    // 左侧第一个「✦ AI」宽 50、间隔 2 之后是「清除格式」（宽 50、高 42）。
    let clear_center = egui::pos2(bar.left() + 6.0 + 50.0 + 2.0 + 25.0, bar.top() + 5.0 + 21.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(clear_center)],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    click_at(&ctx, &mut app, &mut frame, clear_center);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        "加粗文字",
        "点击最左侧「清除格式」应去掉选区内的加粗"
    );
}

/// 整段只有显式锚点标签时，回车拆出新段后锚点标记不能从画面上消失：
/// 之前它变成渲染态的零宽隐藏节点，整行直接变白，看起来像回车没反应。
#[test]
fn enter_on_anchor_only_paragraph_keeps_marker_visible() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let tag = "<a id=\"JSON-INDEXING\"></a>";
    app.doc = Document::new(&format!("{tag}\n\n正文"), None);
    app.home = false;
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    app.editor.last_cursor = tag.chars().count();
    for _ in 0..6 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![enter]);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 1, "回车后光标应落到新空段落");
    assert!(
        app.doc.source().starts_with(&format!("{tag}\n")),
        "回车后锚点标签应原样留在原行，实际：{:?}",
        app.doc.source()
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let marker = shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t)
            if t.galley.text().contains(tag) && t.pos.y > EDITOR_TOP && t.pos.y < 700.0 =>
        {
            Some(t.pos)
        }
        _ => None,
    });
    assert!(
        marker.is_some(),
        "锚点所在的独立段落即使不在编辑态也必须保持可见，不能整行消失"
    );

    // 新段落拿到焦点后应能继续输入，且不改动上面的锚点。
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("新内容".into())],
    );
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        format!("{tag}\n新内容\n\n正文"),
        "锚点行下方应能正常输入新段落"
    );
}

/// 插入脚注后拖选整条脚注，按回车或退格都必须把脚注删掉；回车不能落到
/// 普通拆块分支去新起空段，否则看起来就是「选中脚注回车删不掉」。
#[test]
fn enter_or_backspace_deletes_selected_footnote() {
    for key in [egui::Key::Backspace, egui::Key::Enter] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let mut frame = eframe::Frame::_new_kittest();
        app.home = false;
        app.doc = Document::new("正文段落", None);
        for _ in 0..3 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        app.editor.active = 0;
        app.editor.focus_req = Some(0);
        let mut state = std::mem::take(&mut app.editor);
        crate::editor::insert_template(&mut app.doc, &mut state, "[^1]: 脚注内容");
        app.editor = state;
        for _ in 0..4 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let (pos, g) = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text().contains("脚注内容") && t.pos.y > EDITOR_TOP =>
                {
                    Some((t.pos, &*t.galley))
                }
                _ => None,
            })
            .expect("应渲染刚插入的脚注");
        let y = pos.y + 8.0;
        drag_select_fine(
            &ctx,
            &mut app,
            &mut frame,
            egui::pos2(pos.x + 1.0, y),
            egui::pos2(pos.x + g.size().x + 20.0, y),
        );
        for _ in 0..2 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        assert!(app.editor.cross_sel.is_some(), "拖选脚注应建立选区");
        let ev = egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![ev]);
        for _ in 0..2 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        assert!(
            !app.doc
                .blocks
                .iter()
                .any(|b| matches!(b, crate::ast::Block::Footnote { .. })),
            "选中脚注按 {key:?} 后脚注块应被删除: {:?}",
            app.doc.source()
        );
        assert!(
            !app.doc.source().contains("脚注内容"),
            "选中脚注按 {key:?} 后正文也不应残留: {:?}",
            app.doc.source()
        );
    }
}

/// 只删脚注正文的一部分时，剩余文字仍要留在脚注定义里，不能掉成普通段落。
#[test]
fn partial_footnote_selection_keeps_footnote_definition() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("正文段落\n\n[^1]: 脚注内容", None);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let fi = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Footnote { .. }))
        .expect("应解析出脚注块");
    app.editor.cross_sel = Some((fi, 2, fi, 4));
    let bs = egui::Event::Key {
        key: egui::Key::Backspace,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![bs]);
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        matches!(
            app.doc.blocks.get(fi),
            Some(crate::ast::Block::Footnote { .. })
        ),
        "删掉部分脚注正文后仍是脚注块: {:?}",
        app.doc.source()
    );
    assert!(
        app.doc.source().contains("[^1]: 脚注"),
        "应保留脚注前缀和剩余正文: {:?}",
        app.doc.source()
    );
}

/// 选中段落文字套字体颜色后，活动编辑态必须立即按富文本显示颜色，不能把
/// `<span …>` 源码原样露出来（此前普通编辑态用 inline_job，标签可见且正文没变色）。
#[test]
fn font_color_shows_immediately_in_active_paragraph() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("给这段文字上色", None);
    app.home = false;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (pos, size) = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text().contains("给这段文字上色") && t.pos.y > EDITOR_TOP =>
            {
                Some((t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("应渲染普通段落");
    drag_select(
        &ctx,
        &mut app,
        &mut frame,
        pos + egui::vec2(2.0, size.y * 0.5),
        pos + egui::vec2(size.x - 2.0, size.y * 0.5),
    );
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    app.apply_font_color_rgb([255, 0, 0]);
    assert!(
        app.doc.source().contains("<span style=\"color:#ff0000\">"),
        "应写出红色 span: {:?}",
        app.doc.source()
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let galley = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("给这段文字上色") => {
                Some(&*t.galley)
            }
            _ => None,
        })
        .expect("应渲染套色后的段落");
    let red = egui::Color32::from_rgb(255, 0, 0);
    assert!(
        galley.job.sections.iter().any(|s| s.format.color == red),
        "套色后的正文应立刻以红色绘制，而不是只露源码: {:?}",
        galley.job.sections
    );
    assert!(
        galley.job.text.contains("<span"),
        "缓冲仍保留源码标签供编辑使用"
    );
}

/// 回归：段落里有块引用 `[[文档#标题|文档]]`，后面又出现同一个词「文档」时，
/// 选中尾部「文档」套字体颜色必须只包住尾部那一个，不能因为块引用源码与所见
/// 文本长度不一致退回按内容搜索，把 `<span>` 包进 `[[...]]` 里去。
#[test]
fn font_color_on_duplicate_text_after_block_ref_colors_the_selected_occurrence() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("前文 [[文档#标题|文档]] 尾部的文档", None);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let plain: Vec<char> = app.doc.blocks[0].plain().chars().collect();
    let tail = plain
        .windows(2)
        .rposition(|w| w == ['文', '档'])
        .expect("段落里应有尾部「文档」");
    app.editor.cross_sel = Some((0, tail, 0, tail + 2));
    app.apply_font_color_rgb([255, 0, 0]);
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let src = app.doc.source();
    assert_eq!(
        src, "前文 [[文档#标题|文档]] 尾部的<span style=\"color:#ff0000\">文档</span>",
        "颜色应只包住所选的尾部「文档」，不能改动块引用里的同名字"
    );
    assert!(
        !src.contains("[[文档#标题|<span") && !src.contains("[[<span"),
        "span 不能插进块引用标记内部: {src}"
    );
}

/// 回归：点击渲染态脚注卡片进入编辑后，再选中脚注源码按退格必须能删掉。
/// 脚注卡片外层 Frame 响应不携带 inner clicked，pointer-down 上报的零长度
/// cross_sel 一度残留到松手后，导致原生选区被跨块选区分支吞掉、退格完全无效。
#[test]
fn backspace_deletes_footnote_selected_after_clicking_card() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("正文段落\n\n[^1]: 脚注内容", None);
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (pos, size) = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text().contains("脚注内容") && t.pos.y > EDITOR_TOP =>
            {
                Some((t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("应渲染脚注卡片");

    // 点击脚注卡片右侧进入编辑（此前会留下零长度 cross_sel）。
    let p = pos + egui::vec2(size.x - 2.0, size.y * 0.5);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, true)]);
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, false)]);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 2, "点击应激活脚注块");
    assert!(
        app.editor.cross_sel.is_none(),
        "单击脚注卡片不应残留零长度跨块选区: {:?}",
        app.editor.cross_sel
    );

    // 键盘选中整条脚注源码（End → Shift+Home），再按退格。
    let key = |key: egui::Key, modifiers: egui::Modifiers| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![key(egui::Key::End, egui::Modifiers::NONE)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![key(egui::Key::Home, egui::Modifiers::SHIFT)],
    );
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.editor.sel.is_some_and(|(a, b)| a == 0 && b == 10),
        "应选中整条脚注源码: {:?}",
        app.editor.sel
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![key(egui::Key::Backspace, egui::Modifiers::NONE)],
    );
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        !app.doc
            .blocks
            .iter()
            .any(|b| matches!(b, crate::ast::Block::Footnote { .. })),
        "选中脚注源码按退格后应删除脚注: {:?}",
        app.doc.source()
    );
    assert!(
        !app.doc.source().contains("脚注内容"),
        "脚注正文不应残留: {:?}",
        app.doc.source()
    );
}
