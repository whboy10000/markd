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
    // 第一个按钮「加粗」：容器左 6 + 上下 5，按钮 40×42。
    let bold_center = egui::pos2(bar.left() + 6.0 + 20.0, bar.top() + 5.0 + 21.0);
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
    // 第 9 个按钮「字体颜色」：按 6 个 40 宽 + 3 个 50 宽 + 间距/分隔线推算。
    let color_center = egui::pos2(bar.left() + 411.0, bar.top() + 26.0);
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
