use super::harness::*;
use super::*;

/// 悬停块 → 加号出现在六点手柄左侧 → 点击打开主题化快捷插入弹窗；
/// 弹窗里应列出常用块入口，再点同一个加号可收起。
#[test]
fn block_plus_opens_themed_menu_and_toggles_closed() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("第一段文字\n\n第二段文字", None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let text_pos = text_center(&shapes, "第一段文字").expect("应渲染第一段文字");
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(text_pos)],
    );
    let grip = app
        .editor
        .block_drag
        .hover_grip
        .expect("悬停块应显示左缘加号 + 手柄区域");
    let plus = egui::pos2(grip.left() + 5.0, grip.center().y);

    // 移动到加号并按下 → 打开弹窗。
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(plus), pointer_button(plus, true)],
    );
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(plus, false)],
    );
    assert!(app.block_plus.is_some(), "点击加号应打开块快捷弹窗");
    assert_eq!(
        app.block_plus.as_ref().map(|s| s.block),
        Some(0),
        "弹窗应绑定被点击的块 0"
    );

    // 再跑两帧让入场动画结束，并确认弹窗已绘制且包含常用入口。
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (menu_shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in [
        "插入内容",
        "正文",
        "一级标题",
        "六级标题",
        "无序列表",
        "引用",
    ] {
        assert!(
            text_center(&menu_shapes, label).is_some(),
            "快捷弹窗应显示「{label}」入口"
        );
    }
    for label in ["代码块", "代码组", "公式块", "表格", "分割线", "图片"] {
        assert!(
            text_center(&menu_shapes, label).is_some(),
            "快捷弹窗应显示「{label}」入口"
        );
    }

    // 点弹窗外部的编辑区 → 关闭。
    let outside = egui::pos2(900.0, text_pos.y);
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(outside),
            pointer_button(outside, true),
        ],
    );
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(outside, false)],
    );
    assert!(app.block_plus.is_none(), "点击弹窗外部应关闭弹窗");

    // 重新悬停块 → 移到加号点击打开 → 再悬停块并把鼠标移到同一个加号点一次 → 收起。
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(outside)],
    );
    let grip2 = app
        .editor
        .block_drag
        .hover_grip
        .expect("重新悬停块应再次显示加号");
    let plus2 = egui::pos2(grip2.left() + 5.0, grip2.center().y);
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(plus2)],
    );
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(plus2, true)],
    );
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(plus2, false)],
    );
    assert!(app.block_plus.is_some(), "再次点击加号应重新打开弹窗");

    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(outside)],
    );
    let grip3 = app
        .editor
        .block_drag
        .hover_grip
        .expect("弹窗打开时悬停块仍应显示加号");
    let plus3 = egui::pos2(grip3.left() + 5.0, grip3.center().y);
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(plus3)],
    );
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(plus3, true)],
    );
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(plus3, false)],
    );
    assert!(app.block_plus.is_none(), "再次点击同一个加号应收起弹窗");
}

/// 弹窗里点「二级标题」→ 在目标块下方新增一个二级标题块，并把焦点送进新块。
#[test]
fn block_plus_heading_inserts_new_block_below_target() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("第一段文字\n\n第二段文字", None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let text_pos = text_center(&shapes, "第一段文字").expect("应渲染第一段文字");
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(text_pos)],
    );
    let grip = app
        .editor
        .block_drag
        .hover_grip
        .expect("悬停后应显示左缘控件");
    let plus = egui::pos2(grip.left() + 5.0, grip.center().y);
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(plus), pointer_button(plus, true)],
    );
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(plus, false)],
    );
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (menu_shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let item = text_center(&menu_shapes, "二级标题").expect("弹窗里应有二级标题入口");
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(item), pointer_button(item, true)],
    );
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(item, false)],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    assert!(app.block_plus.is_none(), "选中条目后弹窗应关闭");
    // 原始文档为「段落 / 空行 / 段落」3 块；新增标题后插在第 1 位。
    assert_eq!(app.doc.blocks.len(), 4, "应在两段之间新增一个块");
    assert!(
        matches!(
            app.doc.blocks.get(1),
            Some(crate::ast::Block::Heading { level: 2, .. })
        ),
        "新增块应为二级标题: {:?}",
        app.doc.blocks
    );
    assert_eq!(app.editor.active, 1, "光标应落到新增的标题块");
    assert_eq!(app.doc.blocks[0].source().trim(), "第一段文字");
    assert_eq!(app.doc.blocks[3].source().trim(), "第二段文字");
}

/// 点「代码块」快捷入口：同样在目标块下方插入代码块，不转换原块。
#[test]
fn block_plus_code_block_inserts_below_target() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("第一段文字\n\n第二段文字", None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let text_pos = text_center(&shapes, "第一段文字").expect("应渲染第一段文字");
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(text_pos)],
    );
    let grip = app
        .editor
        .block_drag
        .hover_grip
        .expect("悬停后应显示左缘控件");
    let plus = egui::pos2(grip.left() + 5.0, grip.center().y);
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(plus), pointer_button(plus, true)],
    );
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(plus, false)],
    );
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (menu_shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let item = text_center(&menu_shapes, "代码块").expect("弹窗里应有代码块入口");
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(item), pointer_button(item, true)],
    );
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(item, false)],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    assert!(app.block_plus.is_none(), "选中条目后弹窗应关闭");
    assert_eq!(app.doc.blocks.len(), 4, "应在两段之间新增一个代码块");
    assert!(
        matches!(app.doc.blocks.get(1), Some(crate::ast::Block::Code { .. })),
        "新增块应为代码块: {:?}",
        app.doc.blocks
    );
    assert_eq!(app.editor.active, 1, "光标应落到新增代码块");
    assert_eq!(app.doc.blocks[0].source().trim(), "第一段文字");
    assert_eq!(app.doc.blocks[3].source().trim(), "第二段文字");
}

/// 阅读视图下不显示加号，也不弹快捷菜单；退出阅读视图后恢复。
#[test]
fn reading_view_hides_block_plus_menu() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("第一段文字\n\n第二段文字", None);
    app.home = false;
    app.config.reading_view = true;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let text_pos = text_center(&shapes, "第一段文字").expect("应渲染第一段文字");
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(text_pos)],
    );
    assert!(
        app.editor.block_drag.hover_grip.is_none(),
        "阅读视图不应显示块左侧加号/手柄"
    );
    assert!(app.block_plus.is_none(), "阅读视图不应保留快捷弹窗");

    // 即使残留了弹窗状态，阅读视图这一帧也应立刻清掉。
    app.block_plus = Some(crate::app::block_plus::BlockPlusMenuState::new(
        0,
        egui::Rect::from_min_size(egui::pos2(20.0, 200.0), egui::vec2(12.0, 32.0)),
        0.0,
    ));
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.block_plus.is_none(), "阅读视图应清掉残留的快捷弹窗");
}

/// 点「正文」：若目标块下方本来就有一条空行，直接聚焦它，不重复堆空行。
#[test]
fn block_plus_paragraph_reuses_existing_blank_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("第一段文字\n\n第二段文字", None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let text_pos = text_center(&shapes, "第一段文字").expect("应渲染第一段文字");
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(text_pos)],
    );
    let grip = app
        .editor
        .block_drag
        .hover_grip
        .expect("悬停后应显示左缘控件");
    let plus = egui::pos2(grip.left() + 5.0, grip.center().y);
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(plus), pointer_button(plus, true)],
    );
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(plus, false)],
    );
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (menu_shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let item = text_center(&menu_shapes, "正文").expect("弹窗里应有正文入口");
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(item), pointer_button(item, true)],
    );
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(item, false)],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.doc.blocks.len(), 3, "复用已有空行不应增加块数");
    assert_eq!(app.editor.active, 1, "光标应落到原空行块");
    assert!(matches!(
        app.doc.blocks.get(1),
        Some(crate::ast::Block::Blank { .. })
    ));
}

/// 新建标签页/空白文档首行：左侧加号 + 六点手柄的中心必须和空行光标中心对齐，
/// 不能因为块贴在滚动视口上缘被钳制到更靠下的位置（回车换行后正常，首行不正常）。
#[test]
fn new_tab_first_line_grip_aligns_with_caret_center() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("", None);
    app.editor = EditorState {
        focus_req: Some(0),
        ..Default::default()
    };
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let p = egui::pos2(120.0, EDITOR_TOP + 20.0);
    for _ in 0..9 {
        let _ = run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(p)],
        );
    }
    let grip = app
        .editor
        .block_drag
        .hover_grip
        .expect("空白首行应显示悬停手柄");
    let (_, (_, top, _, _)) = app
        .editor
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 0)
        .copied()
        .expect("应有首块矩形");
    let caret_center = top + app.theme.blank_edit_height() * 0.5;
    assert!(
        (grip.center().y - caret_center).abs() < 1.0,
        "空白页首行手柄中心应与光标中心对齐：grip={} caret={} rects={:?}",
        grip.center().y,
        caret_center,
        app.editor.last_block_rects
    );
}
