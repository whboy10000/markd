use super::harness::*;
use super::*;

/// 跨块拖选：鼠标选中某块的文字后点加粗，只加粗选中的文字，
/// 不碰光标所在的活动块（两者往往不是同一行）。
#[test]
fn bold_applies_to_cross_sel_not_active_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("光标行\n\n第二行选中文字结尾\n\n第三行", None);
    app.editor.active = 0; // 光标在第 0 块
    // 鼠标拖选的是第 2 块的「选中文字」（字符 3..7）
    app.editor.cross_sel = Some((2, 3, 2, 7));
    app.execute(Command::Bold, &ctx);
    assert_eq!(app.doc.blocks[0].source(), "光标行", "光标所在行不应被加粗");
    assert_eq!(app.doc.blocks[2].source(), "第二行**选中文字**结尾");
}

/// 跨多块选区：首块取选中片段、中间块整块、尾块取片段。
#[test]
fn bold_cross_sel_spans_multiple_blocks() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("甲甲乙丙丁\n\n第二块全文\n\n戊己庚辛", None);
    app.editor.active = 0;
    // 选区：块0 的 2..5（乙丙丁） → 块4 的 0..2（戊己）；0/4 是块下标
    app.editor.cross_sel = Some((0, 2, 4, 2));
    app.execute(Command::Bold, &ctx);
    assert_eq!(app.doc.blocks[0].source(), "甲甲**乙丙丁**");
    assert_eq!(app.doc.blocks[4].source(), "**戊己**庚辛");
}

/// 再次对已加粗的选区点加粗 → 取消加粗。
#[test]
fn bold_cross_sel_toggles_off() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("前缀粗体后缀", None);
    app.editor.cross_sel = Some((0, 2, 0, 4));
    app.execute(Command::Bold, &ctx);
    assert_eq!(app.doc.source(), "前缀**粗体**后缀");
    // 渲染态仍显示纯文本「前缀粗体后缀」，再次选中「粗体」应取消加粗
    app.editor.cross_sel = Some((0, 2, 0, 4));
    app.execute(Command::Bold, &ctx);
    assert_eq!(app.doc.source(), "前缀粗体后缀");
}

/// 标题 / 列表项的拖选加粗也要能取消：这类块的编辑缓冲已剥掉 `**`，
/// 只看缓冲区前后缀永远判不出「已加粗」。
#[test]
fn bold_cross_sel_toggles_off_in_heading_and_list() {
    for (src, bolded) in [
        ("# 标题文字", "# **标题文字**"),
        ("- 列表项文字", "- **列表项文字**"),
    ] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.doc = Document::new(src, None);
        let len = app.doc.blocks[0].plain().chars().count();
        app.editor.cross_sel = Some((0, 0, 0, len));
        app.execute(Command::Bold, &ctx);
        assert_eq!(app.doc.source(), bolded, "{src} 第一次点击应加粗");
        app.editor.cross_sel = Some((0, 0, 0, len));
        app.execute(Command::Bold, &ctx);
        assert_eq!(app.doc.source(), src, "{src} 第二次点击应取消加粗");
    }
}

/// 无跨块选区时，加粗仍作用于活动块（原有行为不变）。
#[test]
fn bold_without_cross_sel_uses_active_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("正文一段", None);
    app.editor.last_sel = Some((0, 2, 4));
    app.execute(Command::Bold, &ctx);
    assert_eq!(app.doc.source(), "正文**一段**");
}

/// 行内代码按钮：跨块拖选一段文字后点「行内代码」，先打开样式弹窗，
/// 确认样式后应只把选中文字包成 `<code>` 芯片，光标所在活动块不受影响。
#[test]
fn inline_code_applies_to_cross_sel() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("光标行\n\n第二行选中文字结尾", None);
    app.home = false;
    app.editor.active = 0;
    app.editor.cross_sel = Some((2, 3, 2, 7)); // 选中块2的「选中文字」
    app.execute(Command::Code, &ctx);
    assert!(
        app.inline_code_popup.is_active(),
        "普通文字上的行内代码命令应打开样式弹窗"
    );
    app.inline_code_popup.pending_enter = true;
    run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.doc.blocks[0].source(), "光标行", "光标行不应被改动");
    let wrapped = app.doc.blocks[2].source();
    assert!(
        wrapped.starts_with("第二行<code") && wrapped.ends_with("</code>结尾"),
        "应只把选中文字包成行内代码芯片，实际 {wrapped}"
    );
}

/// 手动链路验证：拖选跨块 → Cmd+C 复制剪贴板 → 退格合并 → Cmd+Z 撤销。
#[test]
fn cross_block_manual_flow() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段\n\n第二段\n\n第三段", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    // 抓"第二段"/"第三段"的文本锚点（块文字左上角）
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> egui::Pos2 {
        for cs in shapes {
            if let egui::Shape::Text(t) = &cs.shape {
                if t.galley.text() == name {
                    return t.pos;
                }
            }
        }
        panic!("{name} 未渲染");
    };
    let p2 = find(&shapes, "第二段");
    let p4 = find(&shapes, "第三段");
    println!(
        "[坐标] 第二段@({:.1},{:.1}) 第三段@({:.1},{:.1})",
        p2.x, p2.y, p4.x, p4.y
    );
    // 拖选点：起点在块 2 文字开头（字符 0），终点在块 4 行尾空白（钳到末尾）
    let start = egui::pos2(p2.x + 3.0, p2.y + 9.0);
    let end = egui::pos2(p4.x + 300.0, p4.y + 9.0);

    // 拖选：按下 → 移动 → 多帧保持（drag_started 晚一帧生效）→ 抬起
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(start),
            pointer_button(start, true),
        ],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(end)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(end)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(end, false)]);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let sel = app.editor.cross_sel.expect("拖选后应建立跨块选区");
    let (lo, hi) = (sel.0.min(sel.2), sel.0.max(sel.2));
    assert_eq!((lo, hi), (2, 4), "选区应覆盖第二段到第三段，实际 {sel:?}");

    // Cmd+C：egui-winit 会把它转成 Event::Copy（不产生 Key 事件），
    // 剪贴板应收到两段文本。
    let (_, copied) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Copy]);
    assert_eq!(copied, "第二段\n\n第三段", "Cmd+C 应把跨块选区复制进剪贴板");

    // 退格：删除选区（跨块合并）
    run_real_frame(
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
    let src = app.doc.source();
    assert!(
        !src.contains("第二段") && !src.contains("第三段"),
        "退格应删除选中的两段，实际 {src:?}"
    );
    assert!(src.contains("第一段"), "未选中的第一段必须保留：{src:?}");

    // Cmd+Z：撤销恢复
    let cmd_z = egui::Event::Key {
        key: egui::Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers {
            command: true,
            ..Default::default()
        },
    };
    let mods_cmd = egui::Event::ModifiersChanged(egui::Modifiers {
        command: true,
        mac_cmd: true,
        ..Default::default()
    });
    run_real_frame(&ctx, &mut app, &mut frame, vec![mods_cmd, cmd_z]);
    assert_eq!(
        app.doc.source(),
        "第一段\n\n第二段\n\n第三段",
        "Cmd+Z 应恢复被删除的两段"
    );
}

/// Cmd+X：跨块选区应先复制进剪贴板，再从文档里删除。
#[test]
fn cross_block_cut_shortcut_copies_and_deletes() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段\n\n第二段\n\n第三段", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    // 直接给一个跨块选区：第二段(2) 到第三段(4) 全选。
    app.editor.cross_sel = Some((2, 0, 4, 3));

    // egui-winit 把 Cmd+X 转成 Event::Cut（不产生 Key 事件）。
    let (_, copied) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Cut]);
    assert_eq!(copied, "第二段\n\n第三段", "Cmd+X 应把跨块选区复制进剪贴板");
    assert!(app.editor.cross_sel.is_none(), "剪切后选区应清除");
    let src = app.doc.source();
    assert!(
        !src.contains("第二段") && !src.contains("第三段"),
        "Cmd+X 应删除选中的两段，实际 {src:?}"
    );
    assert!(src.contains("第一段"), "未选中的第一段必须保留：{src:?}");
}

/// 真实 app 完整帧路径：新建文档后点编辑区空白，光标必须一直在第一行。
/// 这是用户报告 bug 的原始场景；驱动的是 `MarkdApp::ui`，不是仿真面板。
#[test]
fn real_app_blank_click_after_new_document() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();

    // 首页一帧，然后走「+ 新建」的真实路径
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    app.new_document();
    // 让 focus_req=Some(0) 落地：此时光标应已在第一行（用户确认的初始状态）
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let tab_key = app.tabs[app.active].uid;
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", tab_key, 0))),
        "新建文档后光标应默认在第一行"
    );

    // 反复点编辑区空白，每次点完光标都必须还在第一行：
    // 正文下方 / 左侧页边距 / 正文上方贴着的空白，全部覆盖。
    for (round, blank) in [
        (1, egui::pos2(600.0, 400.0)),
        (2, egui::pos2(240.0, 300.0)),
        // 工具条加高到 3.2 cm 后，130 已落在工具条里，正文上沿改成 175。
        (3, egui::pos2(600.0, 175.0)),
    ] {
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![
                egui::Event::PointerMoved(blank),
                pointer_button(blank, true),
            ],
        );
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![pointer_button(blank, false)],
        );
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        assert_eq!(
            ctx.memory(|m| m.focused()),
            Some(egui::Id::unique(("block_edit", tab_key, 0))),
            "第 {round} 次点空白后光标必须仍在第一行"
        );
        assert_eq!(
            app.editor.active, 0,
            "第 {round} 次点空白后活动块应为第一块"
        );
        assert_eq!(
            app.editor.last_cursor, 0,
            "第 {round} 次点空白后光标应在行首"
        );
    }
}

/// 单击正文块就应进入编辑并获得焦点，不能要求点第二次。
#[test]
fn real_app_single_click_focuses_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段\n\n第二段", None);
    app.home = false;
    for _ in 0..3 {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let pos = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "第二段" => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > EDITOR_TOP).then_some(p)
            }
            _ => None,
        })
        .expect("第二段未渲染");

    let _ = run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(pos)],
    );
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(pos, true)]);
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(pos, false)]);
    for _ in 0..2 {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    assert_eq!(app.editor.active, 2, "单击后活动块应切到第二段");
    let tab_key = app.tabs.get(app.active).map(|t| t.uid).unwrap_or(0);
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", tab_key, 2))),
        "单击一次后第二段就必须持有焦点（光标闪烁）"
    );
}

/// 空白处右键应记录菜单位置并保持打开；点别处后关闭。
#[test]
fn real_app_blank_secondary_click_opens_context_menu() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段\n\n第二段", None);
    app.home = false;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    let blank = egui::pos2(600.0, 500.0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(blank),
            egui::Event::PointerButton {
                pos: blank,
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    // egui 的 clicked/secondary_clicked 在松开时触发：按下帧只登记指针。
    assert!(
        app.editor.context_menu.is_none(),
        "按下右键不应提前打开菜单"
    );

    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: blank,
            button: egui::PointerButton::Secondary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    assert!(
        app.editor.context_menu.is_some(),
        "松开右键后应打开上下文菜单"
    );

    // Area 首帧是 sizing pass（不可见），下一帧才真正绘制。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn collect_texts<'a>(shape: &'a egui::Shape, out: &mut Vec<&'a str>) {
        match shape {
            egui::Shape::Text(t) => out.push(t.galley.text()),
            egui::Shape::Vec(v) => {
                for s in v {
                    collect_texts(s, out);
                }
            }
            _ => {}
        }
    }
    let mut texts = Vec::new();
    for cs in &shapes {
        collect_texts(&cs.shape, &mut texts);
    }
    for label in ["剪切", "拷贝", "粘贴", "段落", "格式", "插入"] {
        assert!(
            texts.contains(&label),
            "右键菜单应渲染「{label}」，实际：{texts:?}"
        );
    }
    assert!(
        app.editor.context_menu.is_some(),
        "没有点击外部时菜单应保持打开"
    );

    // 点「段落」→ 子菜单出现 → 点「一级标题」→ 当前块变成 H1。
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> egui::Pos2 {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            // 跳过菜单栏/标签栏里的同名文字，只取正文区域。
            .filter(|p| p.y > EDITOR_TOP)
            .last()
            .unwrap_or_else(|| panic!("未渲染：{name}"))
    };
    let paragraph = find(&shapes, "段落");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(paragraph, true)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(paragraph, false)],
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let h1 = find(&shapes, "一级标题");
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(h1, true)]);
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(h1, false)]);
    assert!(
        matches!(
            app.doc.blocks.first(),
            Some(crate::ast::Block::Heading { level: 1, .. })
        ),
        "点击「一级标题」应把当前块变成一级标题"
    );

    // 再验证一次「在正文块上右键」：块矩形通常占满整行，不应因此失效。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let body = find(&shapes, "第一段");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(body),
            egui::Event::PointerButton {
                pos: body,
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: body,
            button: egui::PointerButton::Secondary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    assert!(
        app.editor.context_menu.is_some(),
        "在正文块上右键也应稳定打开菜单"
    );
}

/// 回归：插入空代码块 → 点别处让它变成渲染态 → 再点代码区空白处，
/// 必须进入编辑并能输入。以前空代码块只把文字 label 当点击区，
/// 空白处命不中，active/focus 都不变，看起来就是「代码块不能输入」。
#[test]
fn clicking_rendered_empty_code_block_enters_edit() {
    let _trace = super::harness::TRACE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("上面段落", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.execute(Command::CodeBlock, &ctx);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos + egui::vec2(3.0, 5.0)),
            _ => None,
        })
    };
    // 点回上面的段落，让代码块退出编辑态（变成渲染态）。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let para = find(&shapes, "上面段落").expect("段落");
    for ev in [
        vec![egui::Event::PointerMoved(para)],
        vec![pointer_button(para, true)],
        vec![pointer_button(para, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 0);

    // 渲染态代码块的代码区（右上角悬浮操作盒左侧）：点它应重新进入编辑。
    let me = std::thread::current().id();
    let act = crate::render::CODE_ACT_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.2 == me)
        .map(|e| e.0)
        .expect("渲染态代码块应记录悬浮操作盒矩形");
    let p = egui::Pos2::new(act.left() - 200.0, act.center().y);
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 1, "点空代码块应进入编辑");
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 0, 1))),
        "应聚焦代码编辑框"
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("x".into())],
    );
    let blocks: Vec<String> = app
        .doc
        .blocks
        .iter()
        .map(|b| b.source().to_string())
        .collect();
    assert!(blocks[1].contains('x'), "输入应进入代码块：{blocks:?}");
}

/// 回归：刚插入空代码块、还没输入任何字时，鼠标移开再点代码区空白处
/// 也要能继续输入（不能因为「点击区只是文字宽度」而点不中）。
#[test]
fn moving_away_and_reclicking_empty_code_block_keeps_editing() {
    let _trace = super::harness::TRACE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("段落", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.execute(Command::CodeBlock, &ctx);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    // 鼠标离开代码块（只移动，不点击）。语言按钮默认隐藏在右下角热区，不能再靠
    // 文本「纯文本」找位置；用悬浮操作盒矩形定位代码卡片右侧、操作盒左侧的代码区。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(egui::pos2(900.0, 500.0))],
    );
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let me = std::thread::current().id();
    let act = crate::render::CODE_ACT_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.2 == me)
        .map(|e| e.0)
        .expect("代码块应记录悬浮操作盒矩形");
    let p = egui::Pos2::new(act.left() - 200.0, act.center().y);
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 1);
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 0, 1))),
        "点回代码区应重新聚焦"
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("x".into())],
    );
    let blocks: Vec<String> = app
        .doc
        .blocks
        .iter()
        .map(|b| b.source().to_string())
        .collect();
    assert!(blocks[1].contains('x'), "输入应进入代码块：{blocks:?}");
}

/// 点渲染态代码块的某个字符：光标要落在那里，不能跳到整段代码末尾。
/// 以前代码块不报 `Action::Caret`（只有文字块报），实测点第一行行首后
/// `last_cursor` 是 51（缓冲末尾），紧跟着按退格删掉的是最后一行的字符。
#[test]
fn clicking_code_block_char_places_caret_there() {
    let (ctx, mut app, mut frame) = code_doc_app();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 代码 galley 的下标与缓冲下标一致：CCursor(35) 就是第三行第 5 个字符。
    let p = code_char_pos(&shapes, "let ccc", LINE3 + 5);
    click_at(&ctx, &mut app, &mut frame, p);
    assert_eq!(app.editor.active, 2, "点代码块应进入该块编辑态");
    assert_eq!(
        app.editor.last_cursor,
        LINE3 + 5,
        "光标应落在第三行第 5 个字符（缓冲下标 {}），实际 {}",
        LINE3 + 5,
        app.editor.last_cursor
    );
}

/// 用户报的现场：光标在代码块第一行第一个字符，按退格不该退出代码块。
/// 真 app 帧驱动——先点第一行行首（光标落点由上一条测试钉住），再按退格。
#[test]
fn backspace_at_first_char_of_code_block_keeps_it_code() {
    let (ctx, mut app, mut frame) = code_doc_app();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = code_char_pos(&shapes, "let aaa", 0);
    click_at(&ctx, &mut app, &mut frame, p);
    assert_eq!(app.editor.last_cursor, 0, "夹具：光标应在第一行第一个字符");

    let before = app.doc.source();
    run_real_frame(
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

    assert_eq!(app.doc.source(), before, "退格不该改动文档一个字节");
    assert_eq!(app.doc.blocks.len(), 5, "代码块不该被并回上一块");
    assert!(
        matches!(app.doc.blocks[2], crate::ast::Block::Code { .. }),
        "第 2 块还得是代码块：{:?}",
        app.doc.blocks[2].source()
    );
    assert_eq!(app.editor.active, 2, "活动块不该跳走");
    assert_eq!(app.editor.last_cursor, 0, "光标应原地不动");
}

/// 真实鼠标复现：多块文档里点中段某段再点「换行」盒子，换行必须落在被点的那段，
/// 活动块不能被按钮点击甩回开头/末尾（“有时跳首页、有时不动”）。
#[test]
fn real_click_line_break_stays_on_clicked_paragraph() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    let src = (0..12)
        .map(|i| format!("第{i}段独立正文文字"))
        .collect::<Vec<_>>()
        .join("\n\n");
    app.doc = Document::new(&src, None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Insert;

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let target = body_text_center(&shapes, "第2段独立正文文字").expect("第 2 段一定在视口内");
    click(&ctx, &mut app, &mut frame, target);
    let clicked_active = app.editor.active;
    // 文档用 \n\n 连接会插入 Blank 块：第 2 段对应块下标 4
    assert_eq!(
        clicked_active, 4,
        "点第 2 段应让它成为活动块，实际 {clicked_active}"
    );

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "换行").expect("插入页应有「换行」盒子");
    click(&ctx, &mut app, &mut frame, p);

    assert_eq!(
        app.editor.active,
        clicked_active,
        "点换行后活动块应保持 4，实际 {}（doc={:?}）",
        app.editor.active,
        app.doc.source()
    );
    assert!(
        app.doc.blocks[clicked_active].source().contains('\n'),
        "换行应写进被点的第 2 段，实际各块：{:?}",
        app.doc
            .blocks
            .iter()
            .map(|b| b.source())
            .collect::<Vec<_>>()
    );
}

/// 没点进任何段落、活动块停在默认块 0 时点「换行」：不该凭空在开头改文档。
/// （用户报“点换行有时跳回首页”对应这种入口态）
#[test]
fn line_break_without_clicked_paragraph_is_refused() {
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    let src = (0..6)
        .map(|i| format!("第{i}段独立正文文字"))
        .collect::<Vec<_>>()
        .join("\n\n");
    app.doc = Document::new(&src, None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Insert;
    let before = app.doc.source();

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos_for_test(&shapes, "换行");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        before,
        "没点进段落时点换行不该改动开头那段：{:?}",
        app.doc.source()
    );
}

/// 回归：整行加下划线 / 加粗后光标视觉位置不动。
/// 标记插在行首会让缓冲区下标整体平移，旧实现直接把光标设到标记之后，
/// 用户看到的是「光标跳到行首」。
#[test]
fn whole_line_style_keeps_caret_visual_position() {
    for (cmd, open) in [
        (Command::Bold, "**"),
        // 下划线命令按设置里的默认颜色写出带 style 的标签（默认黑色 #111827）。
        (
            Command::Underline,
            "<u style=\"text-decoration-color:#111827\">",
        ),
        (Command::Italic, "<em>"),
        (Command::Strike, "~~"),
    ] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.doc = Document::new("一行需要加样式的文字", None);
        app.editor.active = 0;
        app.editor.last_cursor = 4; // 光标停在「需」前后
        app.execute(cmd.clone(), &ctx);
        assert_eq!(
            app.editor.last_cursor,
            4 + open.chars().count(),
            "光标在缓冲区里的下标应随行首标记一起平移"
        );
        // 再点一次取消：标记被移除，下标要平移回去，视觉位置仍是原来的第 4 个字符。
        app.execute(cmd, &ctx);
        assert_eq!(
            app.editor.last_cursor, 4,
            "取消样式后光标也应回到原来的视觉位置"
        );
    }
}

#[test]
fn italic_wraps_the_selected_repeated_occurrence() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let unit = "很长的段落内容";
    let body = unit.repeat(1400);
    // 前面垫一批短段落：长段落（≈1250pt 高，比视口高）才能被滚到中间，
    // 而它的块首留在视口上方——这正是旧 bug 会跳的条件。
    let mut parts: Vec<String> = (1..=30).map(|i| format!("第{i}段文字内容")).collect();
    parts.push(body.clone());
    parts.push("后记".to_string());
    app.doc = Document::new(&parts.join("\n\n"), None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let long_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| b.plain().starts_with(unit))
        .expect("长段落应在文档里");
    // 滚到长段落中段（不用到底：到底会因块高变化被 clamp，干扰偏移比较）。
    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -1500.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Default::default(),
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(egui::pos2(400.0, 400.0)), wheel],
    );
    for _ in 0..40 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let offset_before = app.editor.scroll_offset;
    assert!(
        offset_before > 0.0,
        "应确实滚动过（否则这条回归不成立），offset={offset_before}"
    );

    // 选第 861 次出现的「很长的段落内容」（plain 偏移 860*7..861*7）。
    let nth = 860;
    app.editor.cross_sel = Some((long_idx, nth * 7, long_idx, (nth + 1) * 7));
    app.execute(Command::Italic, &ctx);
    for _ in 0..8 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let offset_after = app.editor.scroll_offset;
    assert!(
        (offset_after - offset_before).abs() < 1.0,
        "选后面那次加斜体不应让视口跳走：offset {offset_before} → {offset_after}"
    );

    let src = app.doc.blocks[long_idx].source();
    let want = format!(
        "{}<em>{unit}</em>{}",
        unit.repeat(nth),
        unit.repeat(1400 - nth - 1)
    );
    assert_eq!(src, want, "应包裹第 {} 次出现的文字，而不是第一次", nth + 1);
    assert_eq!(app.editor.active, long_idx);
    assert_eq!(app.editor.last_cursor, nth * 7 + 4, "光标应落在选中片段前");
}

/// 回归（用户实际路径）：从编辑区剪切一段带格式的文字，再粘回编辑区，格式不能丢。
///
/// 剪贴板的「文本备选」以前写的是去掉标记的所见文本（`cross_sel_text`），而粘贴
/// 走的是文本格式（TextEdit 直接吃 `Event::Paste(文本)`），于是 `**`、`<em>`、
/// 反引号全被剥掉。现在文本备选写 Markdown 源码，粘回去还能解析回同样格式。
#[test]
fn cut_then_paste_keeps_inline_format() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let src = "**粗体**与<em>斜体</em>和`码`与~~删除~~与[链](https://e.com)尾";
    app.doc = Document::new(src, None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    // 整块选中，按 Ctrl+X（egui-winit 发的是 Event::Cut）。
    let len = app.doc.blocks[0].plain().chars().count();
    app.editor.cross_sel = Some((0, 0, 0, len));
    // 剪贴板内容从本帧的 CopyText 命令取：全局静态会被并行测试互相覆盖。
    let (_, copied) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Cut]);
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(copied, src, "剪贴板文本备选应是 Markdown 源码");
    assert!(
        app.doc.blocks[0].source().is_empty(),
        "剪切应把选中的文字删掉，实际 {:?}",
        app.doc.blocks[0].source()
    );

    // 粘回去（剪贴板的文本格式就是我们刚写的源码）。
    app.editor.active = 0;
    app.editor.last_cursor = 0;
    app.editor.cross_sel = None;
    assert!(crate::editor::paste_text(
        &mut app.doc,
        &mut app.editor,
        &copied
    ));
    assert_eq!(
        app.doc.blocks[0].source(),
        src,
        "粘回后源码应与剪切前一模一样（格式靠标记带回来）"
    );
}

/// 局部选区：只选「斜体」两个字剪切再粘回，斜体标记要跟着走，正文其余不变。
#[test]
fn cut_then_paste_partial_selection_keeps_markers() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let src = "前**粗**中<em>斜体</em>后";
    app.doc = Document::new(src, None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    // 所见文本：前0 粗1 中2 斜3 体4 后5 —— 选「斜体」(3..5)。
    app.editor.cross_sel = Some((0, 3, 0, 5));
    let (_, copied) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Cut]);
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(copied, "<em>斜体</em>", "局部选区也要带上行内标记");
    assert_eq!(app.doc.blocks[0].source(), "前**粗**中后");

    // 粘回剪切点（段落源码即缓冲区，找「中」之后的位置）。
    app.editor.active = 0;
    app.editor.cross_sel = None;
    let kept = app.doc.blocks[0].source();
    app.editor.last_cursor = kept.chars().position(|c| c == '中').unwrap_or(0) + 1;
    assert!(crate::editor::paste_text(
        &mut app.doc,
        &mut app.editor,
        &copied
    ));
    assert_eq!(app.doc.blocks[0].source(), src, "粘回原位应还原原文");
}

/// 用户反馈：选中一行文字删掉后按 Ctrl+Z，有时候「什么也不动」。
///
/// 退格删除若由活动块的 `TextEdit` 自己办理（键盘选区、双击选词），撤销走的是
/// 另一条链路——`maybe_record()` 写回 + `TextEdit` 自带的 `Undoer`。这里覆盖它。
#[test]
fn undo_after_textedit_deletes_selection_restores_text() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("一二三四五六七八\n\n尾段", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 点进第二个字之后，光标落在活动块里（TextEdit 拿焦点）
    let at = point_in_char(&shapes, "一二三四五六七八", EDITOR_TOP, 2, 0.1);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(at), pointer_button(at, true)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(at, false)]);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let shift = egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(shift),
            egui::Event::Key {
                key: egui::Key::End,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: shift,
            },
        ],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        app.editor.last_sel.is_some(),
        "Shift+End 后活动块内应有选区，实际 {:?}",
        app.editor.last_sel
    );
    // 退格：由 TextEdit 删除选区
    run_real_frame(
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
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.blocks[0].source(),
        "一二",
        "退格应删掉选中的后半行，实际 {:?}",
        app.doc.blocks[0].source()
    );
    // 停顿：跨过 TextEdit 内部 Undoer 的 stable_time（1s），它这份历史才会真的
    // 记下「删除后」的状态，从而在撤销时抢着再撤一次。
    for _ in 0..90 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    // Cmd+Z
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers {
                command: true,
                mac_cmd: true,
                ..Default::default()
            }),
            egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers {
                    command: true,
                    ..Default::default()
                },
            },
        ],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.blocks[0].source(),
        "一二三四五六七八",
        "Cmd+Z 应恢复被删掉的后半行，实际 {:?}",
        app.doc.blocks[0].source()
    );
}

/// 回归：光标在表格某行时点「− 行」，删掉该行后光标不能消失，
/// 要落到顶上来的那一行、同一列、同一格内位置继续闪烁。
#[test]
fn deleting_table_row_moves_caret_to_next_row() {
    let src = "| H0 | H1 | H2 | H3 | H4 |\n| --- | --- | --- | --- | --- |\n\
               | R1C0 | R1C1 | R1C2 | R1C3 | R1C4 |\n\
               | R2C0 | R2C1 | R2C2 | R2C3 | R2C4 |\n\
               | R3C0 | R3C1 | R3C2 | R3C3 | R3C4 |\n\
               | R4C0 | R4C1 | R4C2 | R4C3 | R4C4 |";
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos + egui::vec2(3.0, 3.0)),
            _ => None,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, true)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            run_real_frame(ctx, app, frame, vec![]);
        };

    // 点第三行第三列（含表头行下标 2）的格子，让光标落在那里。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let cell = find(&shapes, "R2C2").expect("编辑态应渲染该单元格");
    click(&ctx, &mut app, &mut frame, cell);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.editor.table_cell.map(|(b, r, c, _)| (b, r, c)),
        Some((0, 2, 2)),
        "光标应先落在待删除的那一格"
    );

    // 行列操作入口已收进单元格右键菜单：右键光标所在格，点「删除当前行」。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let cell = find(&shapes, "R2C2").expect("编辑态应渲染该单元格");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(cell)],
    );
    for pressed in [true, false] {
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: cell,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
    // 菜单 Area 首帧 sizing，下一帧才绘制菜单项。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let minus = find(&shapes, "删除当前行").expect("右键菜单应有「删除当前行」");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(minus)],
    );
    click(&ctx, &mut app, &mut frame, minus);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    assert!(
        !app.doc.source().contains("R2C2"),
        "该行应已被删除：{:?}",
        app.doc.source()
    );
    assert!(
        app.doc.source().contains("R3C2"),
        "下一行应前移：{:?}",
        app.doc.source()
    );
    assert_eq!(
        app.editor.table_cell.map(|(b, r, c, _)| (b, r, c)),
        Some((0, 2, 2)),
        "删除后光标应留在原来的行/列位置，由下一行顶上来的格子接住"
    );
    assert!(
        ctx.memory(|m| m.focused().is_some()),
        "删除行后必须有控件持有键盘焦点（光标在闪烁）"
    );
    assert_eq!(app.editor.table_focus_caret, None, "聚焦请求应已消费");
}

/// 回归：加行/减行/加列/减列之后光标都不能消失，要落到新格或顶上来的格。
#[test]
fn table_add_delete_ops_keep_caret_in_target_cell() {
    let src = "| H0 | H1 | H2 | H3 | H4 |\n| --- | --- | --- | --- | --- |\n\
               | R1C0 | R1C1 | R1C2 | R1C3 | R1C4 |\n\
               | R2C0 | R2C1 | R2C2 | R2C3 | R2C4 |\n\
               | R3C0 | R3C1 | R3C2 | R3C3 | R3C4 |\n\
               | R4C0 | R4C1 | R4C2 | R4C3 | R4C4 |";
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos + egui::vec2(3.0, 3.0)),
            _ => None,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![pointer_button(p, true)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            run_real_frame(ctx, app, frame, vec![]);
        };
    let click_named =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, name: &str| {
            let (shapes, _) = run_real_frame_ext(ctx, app, frame, vec![]);
            let p = find(&shapes, name).unwrap_or_else(|| panic!("未找到按钮/单元格：{name}"));
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            click(ctx, app, frame, p);
            for _ in 0..2 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };
    let caret_cell = |app: &MarkdApp| app.editor.table_cell.map(|(b, r, c, _)| (b, r, c));
    // 行列增删入口已收进单元格右键菜单，菜单项最终按 (row, col) 调用
    // apply_table_operation。这里以同一 origin 直接触发，既覆盖新增空行/空列
    // （没有可点击文本）时的光标落点，也避免重复验证菜单绘制（由
    // table_context_menu_* 测试覆盖）。
    let op_at = |ctx: &egui::Context,
                 app: &mut MarkdApp,
                 frame: &mut eframe::Frame,
                 op: editor::TableOp,
                 origin: (usize, usize)| {
        app.apply_table_operation(ctx, 0, op, Some(origin));
        for _ in 0..3 {
            run_real_frame(ctx, app, frame, vec![]);
        }
    };

    // 起点：第三行第三列
    click_named(&ctx, &mut app, &mut frame, "R2C2");
    assert_eq!(caret_cell(&app), Some((0, 2, 2)));

    // 加行：落到新插入的空行、同一列，光标在空开头。
    op_at(
        &ctx,
        &mut app,
        &mut frame,
        editor::TableOp::InsertRow(2),
        (2, 2),
    );
    assert_eq!(caret_cell(&app), Some((0, 3, 2)), "加行后光标应落在新行");
    assert_eq!(app.editor.table_cell.map(|(_, _, _, p)| p), Some(0));
    assert!(ctx.memory(|m| m.focused().is_some()), "加行后光标应还在闪");

    // 减行：把刚加的空行删掉，下一行顶上来，列不变。
    op_at(
        &ctx,
        &mut app,
        &mut frame,
        editor::TableOp::DeleteRow(3),
        (3, 2),
    );
    assert_eq!(
        caret_cell(&app),
        Some((0, 3, 2)),
        "减行后光标应被下一行接住"
    );
    assert!(
        app.doc.source().contains("R3C2"),
        "删掉的是光标所在的空行，下一行应仍在"
    );
    assert_eq!(app.doc.source().lines().count(), 6, "加的行应已被删掉");

    // 加列：落到新插入的空列、同一行。
    op_at(
        &ctx,
        &mut app,
        &mut frame,
        editor::TableOp::InsertCol(2),
        (3, 2),
    );
    assert_eq!(caret_cell(&app), Some((0, 3, 3)), "加列后光标应落在新列");
    assert_eq!(app.editor.table_cell.map(|(_, _, _, p)| p), Some(0));

    // 换个格子再减列：光标不在被删列时也不能丢。
    click_named(&ctx, &mut app, &mut frame, "R3C2");
    assert_eq!(caret_cell(&app), Some((0, 3, 2)));
    op_at(
        &ctx,
        &mut app,
        &mut frame,
        editor::TableOp::DeleteCol(2),
        (3, 2),
    );
    assert_eq!(
        caret_cell(&app),
        Some((0, 3, 2)),
        "减列后光标应被下一列接住"
    );
    assert!(ctx.memory(|m| m.focused().is_some()), "减列后光标应还在闪");
    assert!(
        app.doc.source().contains("R3C3"),
        "删的是第 2 列，后面的列应左移"
    );
}

fn cmd_a_events() -> Vec<egui::Event> {
    vec![
        egui::Event::ModifiersChanged(egui::Modifiers {
            command: true,
            mac_cmd: true,
            ..Default::default()
        }),
        egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                command: true,
                mac_cmd: true,
                ..Default::default()
            },
        },
    ]
}

fn collect_rect_fills(shape: &egui::Shape, out: &mut Vec<(egui::Rect, egui::Color32)>) {
    match shape {
        egui::Shape::Rect(r) => out.push((r.rect, r.fill)),
        egui::Shape::Vec(v) => {
            for s in v {
                collect_rect_fills(s, out);
            }
        }
        _ => {}
    }
}

/// 即时渲染模式下 Cmd/Ctrl+A 必须全选整篇文档（含空白行块），
/// 空行要有整行宽的选区底色，而不是只选中活动块或空行没有反馈。
#[test]
fn ctrl_a_selects_whole_document_including_blank_lines() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("第一段\n\n第二段\n\n第三段", None);
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 0u64, 0usize))),
        "活动块编辑框应先获得焦点"
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, cmd_a_events());
    let last = app.doc.blocks.len() - 1;
    let last_len = app.doc.blocks[last].plain().chars().count();
    assert_eq!(
        app.editor.cross_sel,
        Some((0, 0, last, last_len)),
        "Ctrl/Cmd+A 应建立覆盖整篇文档的跨块选区"
    );
    let overlay = {
        let c = app.theme.selection;
        egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 110)
    };
    let mut rects = Vec::new();
    for cs in &shapes {
        collect_rect_fills(&cs.shape, &mut rects);
    }
    let blank_bands = rects
        .iter()
        .filter(|(r, c)| *c == overlay && r.width() > 100.0 && r.height() > 5.0)
        .count();
    assert!(
        blank_bands >= 2,
        "两个空行块都应铺上整行宽的选区底色，实际 {blank_bands} 条: {rects:?}"
    );
}

/// 回归：整篇全选后退格应彻底清空文档，不能因为首块是标题 / 引用 / 代码块 /
/// 内容提示而残留 `#`、`>`、空围栏或提示框头。
#[test]
fn select_all_then_backspace_clears_document_without_residual_block_markers() {
    let cases = [
        "# 标题\n\n正文内容",
        "## 二级标题\n\n正文内容",
        "> 引用正文\n\n正文内容",
        "> [!NOTE]\n> **标题**\n> 正文内容\n\n正文内容",
        "```rust\nfn main() {}\n```\n\n正文内容",
        "- 列表项\n- 第二项\n\n正文内容",
    ];
    for src in cases {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let mut frame = eframe::Frame::_new_kittest();
        app.home = false;
        app.doc = Document::new(src, None);
        app.editor.active = 0;
        app.editor.focus_req = Some(0);
        for _ in 0..4 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, cmd_a_events());
        if src.starts_with("```") {
            // 代码块内第一次 Cmd/Ctrl+A 只全选当前代码，第二次才升级为整篇。
            let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, cmd_a_events());
        }
        let last = app.doc.blocks.len() - 1;
        let last_len = app.doc.blocks[last].plain().chars().count();
        assert_eq!(
            app.editor.cross_sel,
            Some((0, 0, last, last_len)),
            "{src:?} 应按 Ctrl/Cmd+A 建立整篇跨块选区"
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
        for _ in 0..2 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        assert!(
            app.doc.source().trim().is_empty(),
            "{src:?} 全选退格后应清空，实际残留 {:?}",
            app.doc.source()
        );
        assert!(
            app.doc.blocks.iter().all(|b| b.plain().trim().is_empty()),
            "{src:?} 不应残留带标记的空壳块: {:?}",
            app.doc
                .blocks
                .iter()
                .map(|b| b.source().to_string())
                .collect::<Vec<_>>()
        );
        assert!(
            app.editor.cross_sel.is_none(),
            "{src:?} 删除后跨块选区应清空"
        );
    }
}

/// 代码块里全选时，中间的空行同样要整行高亮（原生 TextEdit 选区原本只在
/// 行首画一条换行符宽度的小竖条）。
#[test]
fn ctrl_a_in_code_block_highlights_blank_line_full_width() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let code = "```rust\nfn a() {}\n\nfn b() {}\n```";
    app.doc = Document::new(code, None);
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, cmd_a_events());
    let len = app.doc.blocks[0].plain().chars().count();
    assert_eq!(
        app.editor.cross_sel, None,
        "代码块内第一次 Ctrl/Cmd+A 不应直接建立整篇跨块选区"
    );
    assert_eq!(
        app.editor.sel,
        Some((0, len)),
        "代码块内第一次 Ctrl/Cmd+A 应全选当前代码块内容"
    );
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 0u64, 0))),
        "第一次全选后应保留代码块 TextEdit 焦点，便于再按一次升级为全篇"
    );
    let overlay = app.theme.selection;
    let mut rects = Vec::new();
    for cs in &shapes {
        collect_rect_fills(&cs.shape, &mut rects);
    }
    assert!(
        rects
            .iter()
            .any(|(r, c)| { *c == overlay && r.width() > 100.0 && r.height() >= 8.0 }),
        "代码块空行应有一条整行宽的选区底色: {rects:?}"
    );
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, cmd_a_events());
    assert_eq!(
        app.editor.cross_sel,
        Some((0, 0, 0, len)),
        "代码块内再次 Ctrl/Cmd+A 应升级为整篇跨块选区"
    );
}

/// 光标在代码块里连续按两次 Ctrl/Cmd+A：第一次只选当前代码块，
/// 第二次才升级为全选整篇文章；周围段落不能在第一下就被带进选区。
#[test]
fn ctrl_a_in_code_block_selects_code_then_whole_document() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("前言\n\n```rust\nfn a() {}\n\nfn b() {}\n```\n\n结尾", None);
    let code_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Code { .. }))
        .expect("文档里应有代码块");
    let code_len = app.doc.blocks[code_idx].plain().chars().count();
    app.editor.active = code_idx;
    app.editor.focus_req = Some(code_idx);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let editor_id = egui::Id::unique(("block_edit", 0u64, code_idx));
    assert_eq!(ctx.memory(|m| m.focused()), Some(editor_id));
    run_real_frame_ext(&ctx, &mut app, &mut frame, cmd_a_events());
    assert_eq!(
        app.editor.sel,
        Some((0, code_len)),
        "第一次 Ctrl/Cmd+A 应只全选代码块内容"
    );
    assert_eq!(
        app.editor.cross_sel, None,
        "第一次 Ctrl/Cmd+A 不应选中代码块之外的段落"
    );
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(editor_id),
        "第一次全选后应保留焦点，才能继续按第二次"
    );
    let last = app.doc.blocks.len() - 1;
    let last_len = app.doc.blocks[last].plain().chars().count();
    run_real_frame_ext(&ctx, &mut app, &mut frame, cmd_a_events());
    assert_eq!(
        app.editor.cross_sel,
        Some((0, 0, last, last_len)),
        "第二次 Ctrl/Cmd+A 应升级为全选整篇文章"
    );
}

/// 代码组里第一次 Ctrl/Cmd+A 只全选当前可见标签页的代码，第二次升级为整篇。
#[test]
fn ctrl_a_in_code_group_selects_current_tab_then_whole_document() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new(
        "前言\n\n````code-group\n```java\nint a = 1;\n```\n```python\nprint(2)\n```\n````\n\n结尾",
        None,
    );
    let group_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::CodeGroup { .. }))
        .expect("文档里应有代码组");
    let code_len = match &app.doc.blocks[group_idx] {
        crate::ast::Block::CodeGroup { items, .. } => items[0].code.chars().count(),
        _ => unreachable!(),
    };
    app.editor.active = group_idx;
    app.editor.focus_req = Some(group_idx);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let editor_id = egui::Id::unique(("block_edit", 0u64, group_idx));
    assert_eq!(ctx.memory(|m| m.focused()), Some(editor_id));
    run_real_frame_ext(&ctx, &mut app, &mut frame, cmd_a_events());
    assert_eq!(
        app.editor.sel,
        Some((0, code_len)),
        "第一次 Ctrl/Cmd+A 应只全选代码组当前标签页的代码"
    );
    assert_eq!(
        app.editor.cross_sel, None,
        "第一次 Ctrl/Cmd+A 不应越过代码组选中周围段落"
    );
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(editor_id),
        "第一次全选后应保留代码组焦点"
    );
    let last = app.doc.blocks.len() - 1;
    let last_len = app.doc.blocks[last].plain().chars().count();
    run_real_frame_ext(&ctx, &mut app, &mut frame, cmd_a_events());
    assert_eq!(
        app.editor.cross_sel,
        Some((0, 0, last, last_len)),
        "第二次 Ctrl/Cmd+A 应升级为全选整篇文章"
    );
}

/// 源码模式（整篇一个 TextEdit）全选时，空白行也要铺满整行选区底色。
#[test]
fn ctrl_a_in_source_mode_highlights_blank_line_full_width() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.config.source_mode = true;
    app.doc = Document::new("第一行\n\n第三行", None);
    app.editor.active = 0;
    let mut frame = eframe::Frame::_new_kittest();
    let source_id = egui::Id::unique(("source_editor", 0u64));
    ctx.memory_mut(|m| m.request_focus(source_id));
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, cmd_a_events());
    let mut rects = Vec::new();
    for cs in &shapes {
        collect_rect_fills(&cs.shape, &mut rects);
    }
    assert!(
        rects
            .iter()
            .any(|(r, c)| { *c == app.theme.selection && r.width() > 100.0 && r.height() >= 8.0 }),
        "源码模式全选后空白行应有整行宽的选区底色: {rects:?}"
    );
}

/// 设置里的「下划线颜色」：改色后 `apply_config` 把新颜色写进工具栏 U 图标底线；
/// 下划线命令按该颜色写出 `<u style="text-decoration-color:#rrggbb">`。
#[test]
fn underline_command_uses_configured_color_and_updates_toolbar_accent() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.config.underline_color = "#EF4444".to_string();
    app.apply_config(&ctx);
    assert_eq!(
        crate::app::toolbar_reference_icons::underline_accent(&ctx),
        egui::Color32::from_rgb(0xef, 0x44, 0x44),
        "工具栏 U 图标底线应跟随设置里的下划线颜色"
    );
    app.doc = Document::new("红色下划线", None);
    app.home = false;
    app.editor.active = 0;
    app.editor.sel = Some((0, 5));
    app.execute(Command::Underline, &ctx);
    assert_eq!(
        app.doc.source(),
        r##"<u style="text-decoration-color:#ef4444">红色下划线</u>"##,
        "下划线命令要写设置里选中的颜色（小写 hex）"
    );
}

/// 回归（用户实际路径）：光标停在代码块里时，用鼠标拖选上面含已有行内代码
/// 的一段文字，再点「行内代码」。
///
/// 旧实现拿所见文本去源码缓冲区里搜连续子串，段落里夹着反引号标记就搜不到，
/// 静默跳过且不改活动块——表现为「代码块还亮着，选中的段落完全没反应」。
#[test]
fn inline_code_after_dragging_paragraph_while_code_block_active() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new(
        "这是把`行内代码`和普通段落关联起来的文字\n\n```rust\nlet x = 1;\n```",
        None,
    );
    app.home = false;
    app.editor.active = 2;
    app.editor.focus_req = Some(2);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (pos, size) = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("这是把") && t.pos.y > EDITOR_TOP => {
                Some((t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("应渲染普通段落");
    let start = pos + egui::vec2(2.0, size.y * 0.5);
    let end = pos + egui::vec2(size.x - 2.0, size.y * 0.5);
    drag_select(&ctx, &mut app, &mut frame, start, end);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 2, "拖选前活动块应是代码块");
    assert!(app.editor.cross_sel.is_some(), "拖选应建立跨块选区");

    app.toolbar_tab = ToolbarTab::Advanced;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text() == "行内代码"
                    && t.pos.y > TOOLBOX_AREA_TOP
                    && t.pos.y < TOP_BARS_HEIGHT =>
            {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("高级页应有行内代码按钮");
    for ev in [
        vec![egui::Event::PointerMoved(btn)],
        vec![pointer_button(btn, true)],
        vec![pointer_button(btn, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.inline_code_popup.is_active(),
        "点击行内代码按钮应打开样式弹窗"
    );
    app.inline_code_popup.pending_enter = true;
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    let wrapped = app.doc.blocks[0].source();
    assert!(
        wrapped.starts_with("<code") && wrapped.ends_with("</code>"),
        "选中文字自身含反引号时应用样式芯片包裹，不能静默跳过，实际 {wrapped}"
    );
    assert!(
        wrapped.contains("这是把`行内代码`和普通段落关联起来的文字"),
        "整段选中文字应被保留，实际 {wrapped}"
    );
    assert_eq!(
        app.doc.blocks[2].source(),
        "```rust\nlet x = 1;\n```",
        "代码块不能被行内标记改动"
    );
    assert_eq!(app.editor.active, 0, "应用后活动块应切到被改动的段落");
}

/// 回归：点击文字上方空档/已有空行时只落光标，不能把下面整行顶下去。
/// 旧实现里空行（Block::Blank）激活后按普通 TextEdit 行高排版（9px → 20px），
/// 点一下就整行下移 11px；块间没有空行时还会插新空段把下一块顶下去。
#[test]
fn blank_click_above_paragraph_keeps_line_position() {
    fn paragraph_top(shapes: &[egui::epaint::ClippedShape]) -> f32 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text().contains("这是最基础的提示词") && t.pos.y > EDITOR_TOP =>
                {
                    Some(t.pos.y)
                }
                _ => None,
            })
            .expect("应渲染段落")
    }
    for (src, click_dy) in [
        (
            "标题\n\n这是最基础的提示词模板类型，适用于简单的文本生成场景。",
            -8.0,
        ),
        (
            "标题\n\n这是最基础的提示词模板类型，适用于简单的文本生成场景。",
            -3.0,
        ),
        (
            "# 标题\n这是最基础的提示词模板类型，适用于简单的文本生成场景。",
            -2.0,
        ),
    ] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.doc = Document::new(src, None);
        app.home = false;
        let mut frame = eframe::Frame::_new_kittest();
        for _ in 0..4 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let before_y = paragraph_top(&shapes);
        let before_blocks = app.doc.blocks.len();
        let click = egui::pos2(80.0, before_y + click_dy);
        for ev in [
            vec![egui::Event::PointerMoved(click)],
            vec![pointer_button(click, true)],
            vec![pointer_button(click, false)],
        ] {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
        }
        for _ in 0..4 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let after_y = paragraph_top(&shapes);
        assert_eq!(
            app.doc.blocks.len(),
            before_blocks,
            "点击文字上方空档不应插入新块：{src:?}"
        );
        assert!(
            (after_y - before_y).abs() < 0.6,
            "点击文字上方空档不应让整行跳动：{before_y} -> {after_y}（{src:?}）"
        );
    }
}

/// 滚到文档底部后点最后一块下方空白：应补出空行并聚焦，但视口与上方文字
/// 都不能位移（之前 `scroll_to_rect` 会把整段内容顶上去 12px）。
#[test]
fn blank_click_below_content_at_bottom_keeps_scroll_and_text_position() {
    use crate::ast::Block;
    for last in [None, Some("### 1.4.1 基本用法"), Some("> 引用结语")] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let mut lines: Vec<String> = (0..30).map(|i| format!("PARA_{i:02} 内容内容")).collect();
        let last_text = last.unwrap_or("PARA_29 内容内容");
        if last.is_some() {
            lines.pop();
            lines.push(last_text.to_string());
        }
        app.doc = Document::new(&lines.join("\n\n"), None);
        app.home = false;
        let mut frame = eframe::Frame::_new_kittest();
        for _ in 0..4 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -2500.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Default::default(),
        };
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(egui::pos2(400.0, 400.0)), wheel],
        );
        for _ in 0..20 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let needle = match last {
            None => "PARA_29",
            Some(t) if t.contains("基本用法") => "1.4.1 基本用法",
            Some(_) => "引用结语",
        };
        let text_y = |shapes: &[egui::epaint::ClippedShape]| -> f32 {
            shapes
                .iter()
                .filter_map(|cs| match &cs.shape {
                    egui::Shape::Text(t)
                        if t.pos.y > EDITOR_TOP && t.galley.text().contains(needle) =>
                    {
                        Some(t.pos.y)
                    }
                    _ => None,
                })
                .min_by(|a, b| a.total_cmp(b))
                .expect("应渲染最后一块文字")
        };
        let before_y = text_y(&shapes);
        let before_offset = app.editor.scroll_offset;
        let before_blocks = app.doc.blocks.len();
        let last_rect = app
            .editor
            .last_block_rects
            .iter()
            .max_by_key(|(i, _)| *i)
            .map(|(_, r)| *r)
            .expect("应有块矩形");
        let click = egui::pos2(last_rect.0 + 28.0, last_rect.3 + 6.0);
        for ev in [
            vec![egui::Event::PointerMoved(click)],
            vec![pointer_button(click, true)],
            vec![pointer_button(click, false)],
        ] {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
        }
        for _ in 0..6 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let after_y = text_y(&shapes);
        assert_eq!(
            app.doc.blocks.len(),
            before_blocks + 1,
            "文末点空白应补一个空段：{last:?}"
        );
        let active = app.editor.active;
        assert!(
            matches!(app.doc.blocks.get(active), Some(Block::Blank { .. })),
            "新空段应被激活：active={active}：{last:?}"
        );
        assert!(
            (app.editor.scroll_offset - before_offset).abs() < 0.6,
            "点文末下方空白不应滚动视口：{} -> {}（{last:?}）",
            before_offset,
            app.editor.scroll_offset
        );
        assert!(
            (after_y - before_y).abs() < 0.6,
            "点文末下方空白不应让上方文字跳动：{before_y} -> {after_y}（{last:?}）"
        );
        let blank_rect = app
            .editor
            .last_block_rects
            .iter()
            .find(|(i, _)| *i == active)
            .map(|(_, r)| *r)
            .expect("新空段应有矩形");
        assert!(
            blank_rect.1 >= 0.0 && blank_rect.3 <= 760.0,
            "新空段应完整落在编辑区视口内：{blank_rect:?}（{last:?}）"
        );
    }
}

fn table_key_event(key: egui::Key, modifiers: egui::Modifiers) -> Vec<egui::Event> {
    vec![
        egui::Event::ModifiersChanged(modifiers),
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        },
    ]
}

/// 回归：文档里的普通表格处于渲染态时，单击任意单元格应切进表格编辑态并聚焦该格，
/// 随后输入的文字要写回对应单元格（而不是只画出活动格描边却没有编辑焦点）。
#[test]
fn clicking_rendered_table_cell_enters_edit_and_accepts_typing() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(
        "段落\n\n| 元素 | 状态 |\n| --- | --- |\n| 主面板 | Empty |",
        None,
    );
    app.home = false;
    app.editor.active = 0;
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let table_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Table { .. }))
        .expect("文档里应有表格");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let cell = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("Empty") => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("渲染态应画出单元格文字");
    for ev in [
        vec![egui::Event::PointerMoved(cell)],
        vec![pointer_button(cell, true)],
        vec![pointer_button(cell, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.editor.active, table_idx,
        "单击渲染态表格单元格应激活该表格块"
    );
    assert_eq!(
        app.editor.table_cell.map(|(b, r, c, _)| (b, r, c)),
        Some((table_idx, 1, 1)),
        "焦点应落在点击的单元格"
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("Z".into())],
    );
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let src = app.doc.source();
    assert!(
        src.contains("ZEmpty") || src.contains("EmptyZ"),
        "单击单元格后输入的文字应写回该格：{src}"
    );
    assert!(src.contains("主面板"), "同一行其它单元格不应被破坏：{src}");
}

/// Ctrl/Cmd+Enter 在表格末尾新增一行，Ctrl/Cmd+Shift+Enter 新增一列。
#[test]
fn table_shortcuts_append_row_and_column_at_end() {
    let src = "| H0 | H1 |\n| --- | --- |\n| A | B |";
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.editor.table_keyboard_focus, "表格单元格应持有键盘焦点");
    assert_eq!(app.editor.table_draft.as_ref().unwrap().1.len(), 2);

    let cmd = egui::Modifiers {
        command: true,
        mac_cmd: true,
        ..Default::default()
    };
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        table_key_event(egui::Key::Enter, cmd),
    );
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let grid = &app.editor.table_draft.as_ref().unwrap().1;
    assert_eq!(grid.len(), 3, "Cmd/Ctrl+Enter 应在末尾加一行：{grid:?}");
    assert_eq!(
        app.editor.table_cell.map(|(b, r, c, _)| (b, r, c)),
        Some((0, 2, 0)),
        "焦点应落到新行"
    );
    assert!(
        app.doc.source().ends_with("|  |  |"),
        "源码应同步追加空行：{}",
        app.doc.source()
    );

    let cmd_shift = egui::Modifiers {
        command: true,
        mac_cmd: true,
        shift: true,
        ..Default::default()
    };
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        table_key_event(egui::Key::Enter, cmd_shift),
    );
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let grid = &app.editor.table_draft.as_ref().unwrap().1;
    assert!(
        grid.iter().all(|r| r.len() == 3),
        "Cmd/Ctrl+Shift+Enter 应在末尾加一列：{grid:?}"
    );
    assert_eq!(
        app.editor.table_cell.map(|(b, r, c, _)| (b, r, c)),
        Some((0, 2, 2)),
        "焦点应落到新列"
    );
    assert!(
        app.doc
            .source()
            .lines()
            .all(|l| l.matches('|').count() == 4),
        "源码应同步成三列：{}",
        app.doc.source()
    );
}

/// 表格单元格里选中文字按 Cmd/Ctrl+B：包裹 Markdown 粗体，再按一次取消。
#[test]
fn table_cell_bold_shortcut_wraps_and_unwraps_selection() {
    let src = "| H |\n| --- |\n| hello |";
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    // 选中第二行唯一单元格里的 `ell`（字符下标 1..4）。
    app.editor.table_cell = Some((0, 1, 0, 1));
    app.editor.table_text_sel = Some((0, 1, 0, 1, 4));
    let cmd = egui::Modifiers {
        command: true,
        mac_cmd: true,
        ..Default::default()
    };
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        table_key_event(egui::Key::B, cmd),
    );
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.doc.source().contains("h**ell**o"),
        "单元格应写入粗体标记：{}",
        app.doc.source()
    );
    assert_eq!(
        app.editor.table_text_sel,
        Some((0, 1, 0, 3, 6)),
        "选中范围应保持在 ell 上，供再次按键取消"
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        table_key_event(egui::Key::B, cmd),
    );
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.doc.source().contains("| hello |"),
        "再次按 Cmd/Ctrl+B 应取消粗体：{}",
        app.doc.source()
    );
}

/// 表格单元格编辑态按富文本排版：光标点在加粗正文内部时不展开 `**`，
/// 只有光标落到加粗首字之前才露出开闭标记（与主编辑区 / 标题同一口径）。
#[test]
fn table_cell_bold_renders_rich_and_reveals_markers_only_before_first_char() {
    let src = "| x | **粗体** |\n| --- | --- |\n| a | b |";
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    // "**粗体**" 的字符下标：0/1 是开标记，2 是「粗」，3 是「体」，4/5 是闭标记。
    app.editor.table_focus = Some((0, 1));
    app.editor.table_focus_range = Some((3, 3));
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn find_galley<'a>(shapes: &'a [egui::epaint::ClippedShape], want: &str) -> &'a egui::Galley {
        fn walk<'a>(shape: &'a egui::Shape, want: &str) -> Option<&'a egui::Galley> {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == want => Some(&t.galley),
                egui::Shape::Vec(v) => v.iter().find_map(|s| walk(s, want)),
                _ => None,
            }
        }
        shapes
            .iter()
            .find_map(|cs| walk(&cs.shape, want))
            .expect("应找到单元格的排版结果")
    }
    fn size_at(galley: &egui::Galley, byte: usize) -> f32 {
        galley
            .job
            .sections
            .iter()
            .find(|s| s.byte_range.start.0 <= byte && byte < s.byte_range.end.0)
            .map(|s| s.format.font_id.size)
            .unwrap_or(0.0)
    }
    let galley = find_galley(&shapes, "**粗体**");
    assert!(
        size_at(galley, 0) < 0.5 && size_at(galley, 8) < 0.5,
        "光标在加粗正文内部时 `**` 应隐藏：{:?}",
        galley.job.sections
    );
    // 表格默认字号 = 正文 16px × 0.875 = 14px；只需确认是正常字号而非 0.1px 隐藏占位。
    assert!(
        size_at(galley, 2) >= 12.0,
        "加粗正文本身应按正常字号显示：{:?}",
        galley.job.sections
    );

    // 光标挪到加粗首字之前的插入点：开闭标记都露出，供用户直接改源码。
    app.editor.table_focus = Some((0, 1));
    app.editor.table_focus_range = Some((2, 2));
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let galley = find_galley(&shapes, "**粗体**");
    assert!(
        size_at(galley, 0) >= 12.0 && size_at(galley, 8) >= 12.0,
        "光标在加粗首字前时 `**` 应露出：{:?}",
        galley.job.sections
    );
}

/// 从 Excel / WPS 复制的 TSV 粘贴进活动表格时，从当前格向右下铺开并自动扩展。
#[test]
fn table_paste_tsv_event_fills_cells_and_extends_table() {
    let src = "| H0 | H1 |\n| --- | --- |\n| A | B |";
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.editor.table_focus = Some((1, 0));
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Paste("甲\t乙\t丙\n丁\t戊\t己".to_string())],
    );
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let doc_src = app.doc.source();
    assert!(
        doc_src.contains("| 甲 | 乙 | 丙 |"),
        "第一行应写入 TSV：{doc_src}"
    );
    assert!(
        doc_src.contains("| 丁 | 戊 | 己 |"),
        "第二行应写入 TSV：{doc_src}"
    );
    assert!(
        doc_src.contains("| H0 | H1 |  |"),
        "表头不够的列应自动补齐：{doc_src}"
    );
}

/// 表格最右侧齿轮设置浮层里能看到「导出 CSV / 导入 CSV」入口。
#[test]
fn table_settings_popup_shows_csv_entries() {
    let src = "| H0 | H1 |\n| --- | --- |\n| A | B |";
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 从「折叠」文字反推右侧齿轮按钮的中心：文字右侧留 5px 内边距、按钮间 1px，
    // 齿轮宽 26（中心 +13），合计文字右缘再往右 19px。
    let gear = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "折叠" => Some(egui::Pos2::new(
                t.pos.x + t.galley.size().x + 19.0,
                t.pos.y + t.galley.size().y / 2.0,
            )),
            _ => None,
        })
        .expect("应渲染出悬浮操作盒的折叠按钮");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(gear)],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(gear, true)]);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(gear, false)],
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    let has = |name: &str| texts.iter().any(|t| t == name);
    assert!(has("表格设置"), "点击齿轮后浮层应打开；当前文字：{texts:?}");
    assert!(
        !has("表格快捷工具条"),
        "表格设置浮层不应再出现已被移除的顶部工具条开关；当前文字：{texts:?}"
    );
    assert!(has("数据互通"), "浮层里应有数据互通分组");
    assert!(has("导出 CSV"), "浮层里应有导出 CSV 按钮");
    assert!(has("导入 CSV"), "浮层里应有导入 CSV 按钮");
    assert!(has("折叠时保留预览"), "浮层里应有表格折叠预览设置");
    assert!(has("多列横向滚动"), "浮层里应有超过 5 列时的横向滚动设置");
    assert!(has("折叠全部表格"), "浮层里应有折叠全部表格按钮");
    assert!(has("展开全部表格"), "浮层里应有展开全部表格按钮");
    assert!(has("表格转图片"), "浮层里应有表格转图片卡片");
    assert!(has("生成可分享的 PNG 图片"), "表格转图片卡片应有副标题");
    assert!(has("导出图片"), "表格转图片卡片应有导出图片按钮");
}

/// 长表格在真实应用帧里默认展开，点右上角折叠按钮折叠到前 10 行；
/// 点底部折叠栏再展开；设置项会同步进渲染层。
#[test]
fn long_table_collapses_and_settings_inject_in_real_frame() {
    let mut src = String::from("前言\n\n| 编号 | 名称 |\n| --- | --- |\n");
    for i in 0..14 {
        src.push_str(&format!("| {i} | 行{i} |\n"));
    }
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(&src, None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let collect_texts = |shapes: &[egui::epaint::ClippedShape]| -> Vec<String> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect()
    };
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts = collect_texts(&shapes);
    assert!(
        texts.iter().any(|t| t == "行12"),
        "默认展开态应能看到全部数据行；当前文字：{texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t == "折叠"),
        "静止态表格不应再显示顶部或悬浮操作条；当前文字：{texts:?}"
    );
    // 点击表格单元格进入活动编辑态后，右上角才出现悬浮操作盒。
    let cell = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "编号" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应渲染表头单元格");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(cell)],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(cell, true)]);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(cell, false)],
    );
    let mut shapes = Vec::new();
    for _ in 0..3 {
        shapes = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]).0;
    }
    let fold_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "折叠" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("点击单元格后表格右上角应有折叠按钮");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(fold_btn)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(fold_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(fold_btn, false)],
    );
    let mut shapes = Vec::new();
    for _ in 0..3 {
        shapes = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]).0;
    }
    let texts = collect_texts(&shapes);
    assert!(
        texts.iter().any(|t| t.contains("已折叠 4 行")),
        "折叠后底部应出现折叠提示；当前文字：{texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t == "行12"),
        "折叠后不应渲染第 11 行以后的数据；当前文字：{texts:?}"
    );
    let footer = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("已折叠 4 行") => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("长表格底部应出现折叠提示");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(footer)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(footer, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(footer, false)],
    );
    // 展开后块高度变大，等一帧排版回写后再取可见文字。
    let mut shapes = Vec::new();
    for _ in 0..3 {
        shapes = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]).0;
    }
    let texts = collect_texts(&shapes);
    assert!(
        texts.iter().any(|t| t == "行12"),
        "展开后应能看到原先隐藏的第 11 行；当前文字：{texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t.contains("已折叠")),
        "展开后底部不应再有折叠提示；当前文字：{texts:?}"
    );

    // 设置 → 表格里的外观项要注入渲染层，且「关闭部分显示」立刻恢复全部行。
    app.config.table_zebra = false;
    app.config.table_border = crate::workspace::TableBorderStyle::Minimal;
    app.config.table_smart_width = false;
    app.config.table_freeze_header = false;
    app.config.table_partial_display = false;
    app.config.table_partial_rows = 6;
    app.apply_config(&ctx);
    let display = markd_ui_table::table_display(&ctx);
    assert!(!display.zebra);
    assert_eq!(display.border, crate::workspace::TableBorderStyle::Minimal);
    assert!(!display.smart_width);
    assert!(!display.freeze_header);
    assert!(!display.partial_display);
    assert_eq!(display.partial_rows, 6);
}

/// 表格单元格右键菜单：真实帧里右键单元格能打开紫色菜单，
/// 点「清空单元格内容」会清掉对应格；再右键另一格点「在下方插入行」能新增数据行。
#[test]
fn table_context_menu_clear_cell_and_insert_row_in_real_frame() {
    let src = "| 名称 | 说明 |\n| --- | --- |\n| 苹果 | 红色 |\n| 香蕉 | 黄色 |\n";
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    fn find_text(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<egui::Pos2> {
        fn walk(shape: &egui::Shape, needle: &str, out: &mut Option<egui::Pos2>) {
            match shape {
                egui::Shape::Text(t) if t.galley.text().contains(needle) => {
                    *out = Some(t.pos + t.galley.rect.center().to_vec2());
                }
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, needle, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = None;
        for cs in shapes {
            walk(&cs.shape, needle, &mut out);
        }
        out
    }
    let collect_texts = |shapes: &[egui::epaint::ClippedShape]| -> Vec<String> {
        fn walk(s: &egui::Shape, out: &mut Vec<String>) {
            match s {
                egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::Shape::Vec(v) => {
                    for x in v {
                        walk(x, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for cs in shapes {
            walk(&cs.shape, &mut out);
        }
        out
    };

    let click_secondary = |app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
        run_real_frame(&ctx, app, frame, vec![egui::Event::PointerMoved(pos)]);
        run_real_frame(
            &ctx,
            app,
            frame,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        run_real_frame(
            &ctx,
            app,
            frame,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    };

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 右键数据行第二列「红色」：列号 ≥ 1 才能同时露出「在左侧插入列」。
    let red = find_text(&shapes, "红色").expect("应渲染表格单元格「红色」");
    click_secondary(&mut app, &mut frame, red);
    assert!(app.table_ctx_menu.is_some(), "右键单元格应打开表格专用菜单");
    // 菜单 Area 首帧 sizing，下一帧才真正绘制。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts = collect_texts(&shapes);
    for label in [
        "在上方插入行",
        "在下方插入行",
        "在左侧插入列",
        "在右侧插入列",
        "删除当前行",
        "删除当前列",
        "清空单元格内容",
        "设置对齐方式",
        "设置标题",
    ] {
        assert!(
            texts.iter().any(|t| t == label),
            "表格右键菜单应包含「{label}」，实际：{texts:?}"
        );
    }
    let clear = find_text(&shapes, "清空单元格内容").expect("应绘制清空项");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(clear)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(clear, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(clear, false)],
    );
    // 活动表格的右键操作先改草稿并标脏，下一帧由视图层写回文档。
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.table_ctx_menu.is_none(), "点击菜单项后菜单应关闭");
    assert!(
        !app.doc.blocks[0].source().contains("红色"),
        "清空后对应单元格不应再有「红色」：{}",
        app.doc.blocks[0].source()
    );
    assert!(
        app.doc.blocks[0].source().contains("苹果") && app.doc.blocks[0].source().contains("香蕉"),
        "清空只影响当前格，其它格应保留：{}",
        app.doc.blocks[0].source()
    );

    // 再右键「香蕉」所在行，点「在下方插入行」，数据行应从 2 行变成 3 行。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let banana = find_text(&shapes, "香蕉").expect("应渲染表格单元格「香蕉」");
    click_secondary(&mut app, &mut frame, banana);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let insert = find_text(&shapes, "在下方插入行").expect("应绘制「在下方插入行」");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(insert)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(insert, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(insert, false)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    match &app.doc.blocks[0] {
        crate::ast::Block::Table { rows, .. } => {
            assert_eq!(rows.len(), 3, "在最后一行下方插入后应有 3 个数据行");
            assert!(app.doc.blocks[0].source().contains("香蕉"));
        }
        other => panic!("表格块不应被替换成其它类型：{other:?}"),
    }
}

/// 表格单元格右键菜单里的「设置标题」应打开标题弹窗，接替原先右上角的标题按钮。
#[test]
fn table_context_menu_opens_caption_dialog() {
    let src = "| 名称 | 说明 |\n| --- | --- |\n| 苹果 | 红色 |\n";
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    fn find_text(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<egui::Pos2> {
        fn walk(shape: &egui::Shape, needle: &str, out: &mut Option<egui::Pos2>) {
            match shape {
                egui::Shape::Text(t) if t.galley.text().contains(needle) => {
                    *out = Some(t.pos + t.galley.rect.center().to_vec2());
                }
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, needle, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = None;
        for cs in shapes {
            walk(&cs.shape, needle, &mut out);
        }
        out
    }

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let arrow = find_text(&shapes, "苹果").expect("应渲染表格单元格「苹果」");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(arrow)],
    );
    for pressed in [true, false] {
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: arrow,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let set_title = find_text(&shapes, "设置标题").expect("右键菜单应有「设置标题」");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(set_title)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(set_title, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(set_title, false)],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.table_ctx_menu.is_none(), "点击设置标题后右键菜单应关闭");
    let dialog = app
        .table_caption_dialog
        .as_ref()
        .expect("点击「设置标题」应打开表格标题弹窗");
    assert_eq!(dialog.idx, 0, "标题弹窗应作用于刚右键的表格");
    assert_eq!(dialog.text, "", "无标题表格的标题输入框应为空");
}

#[test]
fn livetable_cell_click_then_type_updates_document() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let src = markd_ui_livetable::TableSpec::new_from_template("task").to_document();
    app.doc = Document::new(&src, None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![]);
    let pos = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "重构编辑器工具栏图标" => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > EDITOR_TOP).then_some(p)
            }
            _ => None,
        })
        .expect("活表第一行任务名应渲染出来");
    run_real_frame_ext_tall(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(pos)],
    );
    run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![pointer_button(pos, true)]);
    run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![pointer_button(pos, false)]);
    run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![]);
    run_real_frame_ext_tall(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("Z".into())],
    );
    run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        app.doc.source().contains('Z'),
        "点击活表单元格后输入的文字必须写回文档"
    );
}

#[test]
fn livetable_pill_opens_dropdown_and_picks_option() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let src = markd_ui_livetable::TableSpec::new_from_template("task").to_document();
    app.doc = Document::new(&src, None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    let mut pos = None;
    for _ in 0..4 {
        let (shapes, _) = run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![]);
        pos = shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "高" => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > EDITOR_TOP && p.x < 900.0).then_some(p)
            }
            _ => None,
        });
    }
    let pos = pos.expect("第一行优先级胶囊应渲染出来");
    run_real_frame_ext_tall(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(pos)],
    );
    run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![pointer_button(pos, true)]);
    run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![pointer_button(pos, false)]);
    // 再空跑一帧，确认下拉菜单保持打开（不是一闪而过）。
    let (shapes, _) = run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == "低")),
        "点击优先级胶囊后应弹出完整下拉选项"
    );
    // 胶囊高 26、菜单内边距 4、选项高 26、间距 2：第二项「中」中心在胶囊中心下方 62。
    let target = egui::pos2(pos.x, pos.y + 13.0 + 4.0 + 4.0 + 26.0 + 2.0 + 13.0);
    run_real_frame_ext_tall(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(target)],
    );
    run_real_frame_ext_tall(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(target, true)],
    );
    run_real_frame_ext_tall(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(target, false)],
    );
    run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![]);
    let source = app.doc.source();
    let first_row = source
        .lines()
        .find(|l| l.contains("重构编辑器工具栏图标"))
        .unwrap_or("");
    assert!(
        first_row.contains("| 中 |"),
        "选择下拉选项后应写回文档：{first_row}"
    );
}

#[test]
fn livetable_cell_editable_after_paragraph_is_active() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let table = markd_ui_livetable::TableSpec::new_from_template("task").to_document();
    let src = format!("开头段落\n\n{table}");
    app.doc = Document::new(&src, None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![]);
    let para = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("开头段落") => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > EDITOR_TOP).then_some(p)
            }
            _ => None,
        })
        .expect("开头段落应渲染");
    run_real_frame_ext_tall(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(para)],
    );
    run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![pointer_button(para, true)]);
    run_real_frame_ext_tall(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(para, false)],
    );
    let (shapes, _) = run_real_frame_ext_tall(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("A".into())],
    );
    let cell = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "重构编辑器工具栏图标" => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > EDITOR_TOP).then_some(p)
            }
            _ => None,
        })
        .expect("活表第一行任务名应渲染");
    run_real_frame_ext_tall(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(cell)],
    );
    run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![pointer_button(cell, true)]);
    run_real_frame_ext_tall(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(cell, false)],
    );
    run_real_frame_ext_tall(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("Z".into())],
    );
    run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![]);
    let out = app.doc.source();
    assert!(
        out.contains("开头") && out.contains("A") && out.contains("段落"),
        "段落编辑应保留：{out}"
    );
    assert!(
        out.contains("重构编辑器Z工具栏图标"),
        "段落激活状态下点击活表单元格仍应能输入：{out}"
    );
}

/// 斜体 `<em>` 与标题 / 行内代码同口径：只有光标落在斜体正文首字之前的
/// 插入点（`<em>` 之后、首字之前）才露出标签；点击斜体正文内部保持斜体渲染，
/// 不进入部分源码模式，也不产生版式跳动。
#[test]
fn clicking_italic_body_keeps_em_hidden_only_caret_before_first_char_reveals() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let src = "<em>斜体文字</em>";
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    // 找到编辑态里承载整段源码的 galley；首尾段格式分别是 <em> / </em> 标签。
    let em_galley = |shapes: &[egui::epaint::ClippedShape]| -> Option<(egui::Pos2, egui::Galley)> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(src) => {
                Some((t.pos, t.galley.as_ref().clone()))
            }
            _ => None,
        })
    };
    let tag_sizes = |shapes: &[egui::epaint::ClippedShape]| -> (f32, f32) {
        let (_, g) = em_galley(shapes).expect("编辑态应渲染含 <em> 的段落");
        let first = g.job.sections.first().expect("应有标签段");
        let last = g.job.sections.last().expect("应有闭标签段");
        (first.format.font_id.size, last.format.font_id.size)
    };

    // 1) 点击斜体正文内部（下标 6：在「体」与「文」之间）→ 标签保持隐藏。
    let (origin, g) = em_galley(&run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]).0)
        .expect("编辑态应渲染含 <em> 的段落");
    let p = origin
        + g.pos_from_cursor(egui::text::CCursor::new(6))
            .center()
            .to_vec2();
    click_at(&ctx, &mut app, &mut frame, p);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.editor.last_cursor, 6, "点斜体正文应把光标落在字间");
    let (a, b) = tag_sizes(&shapes);
    assert!(
        a < 1.0 && b < 1.0,
        "点击斜体正文内部不应进入部分源码模式，首尾标签字号 {a}/{b}"
    );

    // 2) 点击斜体首字之前的插入点（下标 4，紧贴首字「斜」左边 1px）→ 露出标签。
    let (origin, g) = em_galley(&shapes).expect("编辑态应渲染含 <em> 的段落");
    let r = g.pos_from_cursor(egui::text::CCursor::new(4));
    let p = egui::Pos2::new(origin.x + r.left() + 1.0, origin.y + r.center().y);
    click_at(&ctx, &mut app, &mut frame, p);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.editor.last_cursor, 4,
        "点击斜体首字前应把光标落在首字之前的插入点"
    );
    let (a, b) = tag_sizes(&shapes);
    assert!(
        a >= 15.0 && b >= 15.0,
        "光标在斜体首字之前时应露出 <em> 标签，首尾标签字号 {a}/{b}"
    );
}

/// 加粗 / 下划线 / 删除线都与标题、斜体同口径：点击带格式文字内部不进入部分
/// 源码模式；只有把光标点到正文首字之前的插入点时才露出整对标记。
#[test]
fn clicking_styled_body_keeps_markers_hidden_only_caret_before_first_char_reveals() {
    for (label, src, body_click, content_start) in [
        ("加粗", "**粗体文字**", 3usize, 2usize),
        ("下划线", "<u>下划线文字</u>", 4usize, 3usize),
        ("删除线", "~~删除文字~~", 3usize, 2usize),
    ] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.doc = Document::new(src, None);
        app.home = false;
        app.editor.active = 0;
        app.editor.focus_req = Some(0);
        let mut frame = eframe::Frame::_new_kittest();
        for _ in 0..4 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }

        let styled_galley = |shapes: &[egui::epaint::ClippedShape]| {
            shapes.iter().find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text().contains(src) => {
                    Some((t.pos, t.galley.as_ref().clone()))
                }
                _ => None,
            })
        };
        let marker_sizes = |shapes: &[egui::epaint::ClippedShape]| -> (f32, f32) {
            let (_, g) = styled_galley(shapes).unwrap_or_else(|| panic!("{label}应先进入编辑态"));
            let first = g.job.sections.first().expect("应有开标记段");
            let last = g.job.sections.last().expect("应有闭标记段");
            (first.format.font_id.size, last.format.font_id.size)
        };

        // 1) 点正文内部（首字之后）→ 标记保持隐藏。
        let (origin, g) = styled_galley(&run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]).0)
            .unwrap_or_else(|| panic!("{label}应先进入编辑态"));
        let p = origin
            + g.pos_from_cursor(egui::text::CCursor::new(body_click))
                .center()
                .to_vec2();
        click_at(&ctx, &mut app, &mut frame, p);
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        assert_eq!(
            app.editor.last_cursor, body_click,
            "{label}: 点击正文光标落点"
        );
        let (a, b) = marker_sizes(&shapes);
        assert!(
            a < 1.0 && b < 1.0,
            "{label}: 点击正文内部不应进入部分源码模式，首尾标记字号 {a}/{b}"
        );

        // 2) 点正文首字左边 1px（首字前插入点）→ 露出整对标记。
        let (origin, g) = styled_galley(&shapes).unwrap_or_else(|| panic!("{label}编辑态丢失"));
        let r = g.pos_from_cursor(egui::text::CCursor::new(content_start));
        let p = egui::Pos2::new(origin.x + r.left() + 1.0, origin.y + r.center().y);
        click_at(&ctx, &mut app, &mut frame, p);
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        assert_eq!(
            app.editor.last_cursor, content_start,
            "{label}: 点击首字前应落在首字前插入点"
        );
        let (a, b) = marker_sizes(&shapes);
        assert!(
            a >= 15.0 && b >= 15.0,
            "{label}: 光标在首字前时应露出标记，首尾标记字号 {a}/{b}"
        );
    }
}

/// 代码块 / 代码组右键菜单：显示「AI 辅助」子菜单，点击任一项提示「正在开发中，请稍后」；
/// 普通段落右键不出现 AI 项。同时验证右键会记录命中的块下标（菜单顶部摘要按块类型显示）。
#[test]
fn code_block_and_group_context_menu_has_ai_section() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let src = "```python\nprint(1)\n```\n\n普通段落\n\n````code-group\n```java\nint a = 1;\n```\n```python\nprint(1)\n```\n````";
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 2;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        matches!(app.doc.blocks.first(), Some(crate::ast::Block::Code { .. })),
        "块 0 应为代码块"
    );
    assert!(
        matches!(
            app.doc.blocks.get(4),
            Some(crate::ast::Block::CodeGroup { .. })
        ),
        "块 4 应为代码组：{:?}",
        app.doc
            .blocks
            .iter()
            .map(|b| b.source())
            .collect::<Vec<_>>()
    );
    let rects = app.editor.last_block_rects.clone();
    let rect_center = |idx: usize| -> egui::Pos2 {
        let (_, (l, t, r, b)) = rects
            .iter()
            .find(|(i, _)| *i == idx)
            .unwrap_or_else(|| panic!("未记录块 {idx} 的矩形"));
        egui::pos2((l + r) * 0.5, (t + b) * 0.5)
    };
    let secondary_click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame(
                ctx,
                app,
                frame,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Secondary,
                        pressed: true,
                        modifiers: Default::default(),
                    },
                ],
            );
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
            );
        };
    fn collect_texts<'a>(shape: &'a egui::Shape, out: &mut Vec<&'a str>) {
        match shape {
            egui::Shape::Text(t) => out.push(t.galley.text()),
            egui::Shape::Vec(v) => {
                for s in v {
                    collect_texts(s, out);
                }
            }
            _ => {}
        }
    }
    let menu_texts = |app: &mut MarkdApp, frame: &mut eframe::Frame| -> Vec<String> {
        let (shapes, _) = run_real_frame_ext(&ctx, app, frame, vec![]);
        let mut texts = Vec::new();
        for cs in &shapes {
            collect_texts(&cs.shape, &mut texts);
        }
        texts.into_iter().map(str::to_string).collect()
    };
    let find_menu_label = |shapes: &[egui::epaint::ClippedShape], name: &str| -> egui::Pos2 {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .filter(|p| p.y > EDITOR_TOP)
            .last()
            .unwrap_or_else(|| panic!("菜单未渲染：{name}"))
    };

    // 1) 代码块右键：命中块 0，菜单含「AI 辅助」。
    secondary_click(&ctx, &mut app, &mut frame, rect_center(0));
    assert_eq!(
        app.editor.context_menu_block,
        Some(0),
        "右键代码块应记录命中的块下标"
    );
    let texts = menu_texts(&mut app, &mut frame);
    assert!(
        texts.iter().any(|t| t == "AI 辅助"),
        "代码块右键菜单应显示「AI 辅助」，实际：{texts:?}"
    );
    assert!(
        texts.iter().any(|t| t == "代码块 · python"),
        "代码块右键菜单顶部应显示语言摘要，实际：{texts:?}"
    );

    // 点「AI 辅助」展开子菜单 → 点「解释这段代码」→ 提示开发中并关闭菜单。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let ai = find_menu_label(&shapes, "AI 辅助");
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(ai, true)]);
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(ai, false)]);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let mut sub_texts = Vec::new();
    for cs in &shapes {
        collect_texts(&cs.shape, &mut sub_texts);
    }
    for label in ["解释这段代码", "生成注释", "优化代码", "生成单元测试"] {
        assert!(
            sub_texts.contains(&label),
            "AI 子菜单应包含「{label}」，实际：{sub_texts:?}"
        );
    }
    let explain = find_menu_label(&shapes, "解释这段代码");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(explain, true)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(explain, false)],
    );
    assert_eq!(
        app.status, "正在开发中，请稍后",
        "点击 AI 辅助项应提示开发中"
    );
    assert!(
        app.editor.context_menu.is_none(),
        "点击 AI 辅助项后菜单应关闭"
    );
    assert!(
        app.editor.context_menu_block.is_none(),
        "关闭菜单后命中块状态应清理"
    );

    // 2) 代码组右键：菜单同样含「AI 辅助」与组数摘要。
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    secondary_click(&ctx, &mut app, &mut frame, rect_center(4));
    assert_eq!(
        app.editor.context_menu_block,
        Some(4),
        "右键代码组应记录命中的块下标"
    );
    let texts = menu_texts(&mut app, &mut frame);
    assert!(
        texts.iter().any(|t| t == "AI 辅助"),
        "代码组右键菜单应显示「AI 辅助」，实际：{texts:?}"
    );
    assert!(
        texts.iter().any(|t| t == "代码组 · 2 组"),
        "代码组右键菜单顶部应显示组数摘要，实际：{texts:?}"
    );
    // 点外部关闭，避免残留菜单影响下一步。
    let outside = egui::pos2(40.0, 420.0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(outside, true)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(outside, false)],
    );
    assert!(app.editor.context_menu.is_none(), "点击菜单外应关闭菜单");

    // 3) 普通段落右键：不显示 AI 辅助。
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    secondary_click(&ctx, &mut app, &mut frame, rect_center(2));
    assert_eq!(
        app.editor.context_menu_block,
        Some(2),
        "右键普通段落应记录命中的块下标"
    );
    let texts = menu_texts(&mut app, &mut frame);
    assert!(
        !texts.iter().any(|t| t == "AI 辅助"),
        "普通段落右键菜单不应显示「AI 辅助」，实际：{texts:?}"
    );
    assert!(
        texts.iter().any(|t| t == "编辑"),
        "普通段落右键菜单顶部应显示「编辑」，实际：{texts:?}"
    );
}

/// 代码块 / 代码组 / 数学公式 / 化学公式 / 内容提示：右键菜单显示危险删除项，
/// 点击进入确认弹窗；取消保留块，确认后删除整块并可用撤销恢复。
#[test]
fn code_group_formula_and_callout_blocks_can_be_deleted_from_context_menu() {
    let cases = [
        (
            "代码块",
            "```python\nprint(1)\n```\n\n普通段落",
            "代码块 · python",
            "删除代码块",
            "print(1)",
        ),
        (
            "代码组",
            "````code-group\n```java\nint a = 1;\n```\n```python\nprint(1)\n```\n````\n\n普通段落",
            "代码组 · 2 组",
            "删除代码组",
            "int a = 1;",
        ),
        (
            "数学公式",
            "$$\nE = mc^2\n$$\n\n普通段落",
            "数学公式",
            "删除数学公式",
            "E = mc^2",
        ),
        (
            "化学公式",
            "$$\n\\ce{H2O + CO2 -> H2CO3}\n$$\n\n普通段落",
            "化学公式",
            "删除化学公式",
            "H2CO3",
        ),
        (
            "内容提示",
            "> [!TIP]\n> 内容提示正文\n\n普通段落",
            "内容提示",
            "删除内容提示",
            "内容提示正文",
        ),
    ];

    for (name, src, expected_header, delete_label, marker) in cases {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.doc = Document::new(src, None);
        app.home = false;
        app.editor.active = 2;
        let mut frame = eframe::Frame::_new_kittest();
        for _ in 0..5 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        assert!(
            app.doc.blocks.first().is_some_and(|b| matches!(
                b,
                crate::ast::Block::Code { .. }
                    | crate::ast::Block::CodeGroup { .. }
                    | crate::ast::Block::Math { .. }
            ) || matches!(
                b,
                crate::ast::Block::Div { tag, .. }
                    if crate::ast::callout_kind(tag).is_some()
            )),
            "{name}: 块 0 类型不符：{:?}",
            app.doc.blocks.first().map(|b| b.source())
        );
        let block_center = |app: &MarkdApp| -> egui::Pos2 {
            let (_, (l, t, r, b)) = app
                .editor
                .last_block_rects
                .iter()
                .find(|(i, _)| *i == 0)
                .unwrap_or_else(|| panic!("{name}: 未记录块 0 的矩形"));
            egui::pos2((l + r) * 0.5, (t + b) * 0.5)
        };
        // 先像真实用户一样点击块（进入编辑态 / 公式快捷盒常驻），再右键。
        let center = block_center(&app);
        click_at(&ctx, &mut app, &mut frame, center);
        for _ in 0..2 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }

        let secondary_click = |ctx: &egui::Context,
                               app: &mut MarkdApp,
                               frame: &mut eframe::Frame,
                               pos: egui::Pos2| {
            run_real_frame(
                ctx,
                app,
                frame,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Secondary,
                        pressed: true,
                        modifiers: Default::default(),
                    },
                ],
            );
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
            );
        };
        let click =
            |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
                run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
                run_real_frame(ctx, app, frame, vec![pointer_button(p, true)]);
                run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
                for _ in 0..2 {
                    run_real_frame(ctx, app, frame, vec![]);
                }
            };
        fn collect_texts<'a>(shape: &'a egui::Shape, out: &mut Vec<&'a str>) {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.text()),
                egui::Shape::Vec(v) => {
                    for s in v {
                        collect_texts(s, out);
                    }
                }
                _ => {}
            }
        }
        let frame_texts = |app: &mut MarkdApp, frame: &mut eframe::Frame| -> Vec<String> {
            let (shapes, _) = run_real_frame_ext(&ctx, app, frame, vec![]);
            let mut texts = Vec::new();
            for cs in &shapes {
                collect_texts(&cs.shape, &mut texts);
            }
            texts.into_iter().map(str::to_string).collect()
        };
        let find_label =
            |shapes: &[egui::epaint::ClippedShape], wanted: &str| -> Option<egui::Pos2> {
                shapes
                    .iter()
                    .filter_map(|cs| match &cs.shape {
                        egui::Shape::Text(t) if t.galley.text() == wanted => {
                            Some(t.pos + t.galley.rect.center().to_vec2())
                        }
                        _ => None,
                    })
                    .last()
            };

        // 1) 右键块 → 命中块 0，菜单含类型摘要与删除项；点击删除进入确认弹窗。
        let center = block_center(&app);
        secondary_click(&ctx, &mut app, &mut frame, center);
        assert_eq!(
            app.editor.context_menu_block,
            Some(0),
            "{name}: 右键应命中块 0"
        );
        let texts = frame_texts(&mut app, &mut frame);
        assert!(
            texts.iter().any(|t| t == expected_header),
            "{name}: 菜单应显示「{expected_header}」，实际：{texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == delete_label),
            "{name}: 菜单应显示「{delete_label}」，实际：{texts:?}"
        );
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let delete = find_label(&shapes, delete_label)
            .unwrap_or_else(|| panic!("{name}: 找不到菜单里的「{delete_label}」"));
        click(&ctx, &mut app, &mut frame, delete);

        assert_eq!(
            app.code_delete_confirm,
            Some(0),
            "{name}: 点击删除项应进入确认状态"
        );
        assert!(
            app.editor.context_menu.is_none(),
            "{name}: 点击删除项后右键菜单应关闭"
        );
        assert!(
            app.doc.blocks.iter().any(|b| b.source().contains(marker)),
            "{name}: 确认前不应删除块"
        );
        let texts = frame_texts(&mut app, &mut frame);
        assert!(
            texts.iter().any(|t| t == delete_label),
            "{name}: 确认弹窗标题应为「{delete_label}」"
        );
        assert!(
            texts.iter().any(|t| t == "确定删除"),
            "{name}: 确认弹窗应有「确定删除」按钮"
        );

        // 2) 取消：块保留，状态清空。
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let cancel = find_label(&shapes, "取消").unwrap_or_else(|| panic!("{name}: 找不到取消"));
        click(&ctx, &mut app, &mut frame, cancel);
        assert_eq!(app.code_delete_confirm, None);
        assert!(
            app.doc.blocks.iter().any(|b| b.source().contains(marker)),
            "{name}: 取消后应保留块"
        );

        // 3) 再次右键 → 删除 → 确认：整块被删除，且撤销可恢复。
        for _ in 0..4 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        let center = block_center(&app);
        secondary_click(&ctx, &mut app, &mut frame, center);
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let delete = find_label(&shapes, delete_label)
            .unwrap_or_else(|| panic!("{name}: 第二次找不到「{delete_label}」"));
        click(&ctx, &mut app, &mut frame, delete);
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let confirm =
            find_label(&shapes, "确定删除").unwrap_or_else(|| panic!("{name}: 找不到确定删除"));
        click(&ctx, &mut app, &mut frame, confirm);
        assert_eq!(app.code_delete_confirm, None);
        assert!(
            !app.doc.blocks.iter().any(|b| b.source().contains(marker)),
            "{name}: 确认后应删除整块，实际：{:?}",
            app.doc.source()
        );
        assert!(
            app.doc.source().contains("普通段落"),
            "{name}: 其它块应保留"
        );
        app.doc.undo();
        assert!(
            app.doc.blocks.iter().any(|b| b.source().contains(marker)),
            "{name}: 撤销应恢复被删除的块，实际：{:?}",
            app.doc.source()
        );
    }
}

/// 插入表格后，空单元格里的光标必须在整行里垂直居中、贴着左内边距，
/// 而不是因为空 galley 高度为 0 被顶到格子下半截。
#[test]
fn inserted_table_empty_cell_caret_is_vertically_centered_and_left_aligned() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("前文", None);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.open_table_dialog();
    let _ = run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = run_real_frame(&ctx, &mut app, &mut frame, vec![enter]);
    for _ in 0..4 {
        let _ = run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let title = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "标题" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .min_by(|a, b| a.x.total_cmp(&b.x))
        .expect("插入后表头应有「标题」");
    // 找出标题下方紧邻的两条行分隔线，确定第一个数据行的上下边界。
    let mut hlines: Vec<(f32, f32, f32)> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::LineSegment { points, .. } => {
                if (points[0].y - points[1].y).abs() < 0.5 {
                    let x0 = points[0].x.min(points[1].x);
                    let x1 = points[0].x.max(points[1].x);
                    (x1 - x0 > 300.0
                        && points[0].y > title.y + 8.0
                        && points[0].y < title.y + 120.0)
                        .then_some((points[0].y, x0, x1))
                } else {
                    None
                }
            }
            _ => None,
        })
        .collect();
    hlines.sort_by(|a, b| a.0.total_cmp(&b.0));
    hlines.dedup_by(|a, b| (a.0 - b.0).abs() < 0.6);
    let (top_y, row_left, _) = *hlines.first().expect("应找到数据行上边线");
    let (bottom_y, _, _) = *hlines.get(1).expect("应找到数据行下边线");
    assert!(
        bottom_y - top_y > 18.0,
        "数据行高度异常：{top_y}..{bottom_y}"
    );

    // 点进第一行第一列的空单元格。
    let click = egui::pos2(title.x, (top_y + bottom_y) * 0.5);
    for ev in [
        vec![egui::Event::PointerMoved(click)],
        vec![pointer_button(click, true)],
        vec![pointer_button(click, false)],
        vec![],
    ] {
        let _ = run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..3 {
        let _ = run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.editor.table_cell.map(|(_, r, c, _)| (r, c)),
        Some((1, 0)),
        "焦点应落在第一行第一列数据格"
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let caret = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::LineSegment { points, stroke }
                if (points[0].x - points[1].x).abs() < 0.5
                    && stroke.width >= 1.8
                    && points[0].y.min(points[1].y) >= top_y - 2.0
                    && points[0].y.max(points[1].y) <= bottom_y + 2.0 =>
            {
                Some((
                    points[0].x,
                    points[0].y.min(points[1].y),
                    points[0].y.max(points[1].y),
                ))
            }
            _ => None,
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .expect("空单元格里应画出光标");
    let (caret_x, caret_top, caret_bottom) = caret;
    let caret_cy = (caret_top + caret_bottom) * 0.5;
    let row_cy = (top_y + bottom_y) * 0.5;
    assert!(
        (caret_cy - row_cy).abs() <= 1.5,
        "光标应垂直居中：caret={caret_top:.1}..{caret_bottom:.1}（中 {caret_cy:.1}），行={top_y:.1}..{bottom_y:.1}（中 {row_cy:.1}）"
    );
    assert!(
        (caret_x - (row_left + 13.0)).abs() <= 2.0,
        "光标应靠左内边距：caret_x={caret_x:.1}，cell_left={row_left:.1}"
    );
}

/// 真实鼠标流程：在表格单元格里用「换行」拆出第二行后，点击第二行首字母时
/// 不能被行左侧悬浮加号拦住（加号被横向 ScrollArea 夹进首列文字区时会误插一行、
/// 光标跳到新行），随后按退格应能把两行合回一行。
#[test]
fn table_cell_backspace_after_line_break_merges_lines() {
    fn text_shapes<'a>(shape: &'a egui::Shape, out: &mut Vec<&'a egui::epaint::TextShape>) {
        match shape {
            egui::Shape::Text(t) => out.push(t),
            egui::Shape::Vec(v) => {
                for s in v {
                    text_shapes(s, out);
                }
            }
            _ => {}
        }
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
            vec![],
        ] {
            let _ = run_real_frame_stable_ext(ctx, app, frame, ev);
        }
        for _ in 0..2 {
            let _ = run_real_frame_stable_ext(ctx, app, frame, vec![]);
        }
    }
    fn key(k: egui::Key) -> egui::Event {
        egui::Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("前文", None);
    app.toolbar_tab = ToolbarTab::Insert;
    for _ in 0..3 {
        let _ = run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.open_table_dialog();
    let _ = run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = run_real_frame(&ctx, &mut app, &mut frame, vec![enter]);
    for _ in 0..4 {
        let _ = run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let title = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "标题" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .min_by(|a, b| a.x.total_cmp(&b.x))
        .expect("插入后表头应有「标题」");
    let mut hlines: Vec<f32> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::LineSegment { points, .. } => {
                if (points[0].y - points[1].y).abs() < 0.5 {
                    let x0 = points[0].x.min(points[1].x);
                    let x1 = points[0].x.max(points[1].x);
                    (x1 - x0 > 300.0
                        && points[0].y > title.y + 8.0
                        && points[0].y < title.y + 120.0)
                        .then_some(points[0].y)
                } else {
                    None
                }
            }
            _ => None,
        })
        .collect();
    hlines.sort_by(|a, b| a.total_cmp(b));
    hlines.dedup_by(|a, b| (*a - *b).abs() < 0.6);
    let top_y = hlines[0];
    let bottom_y = *hlines.get(1).expect("应找到数据行下边线");
    click(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(title.x, (top_y + bottom_y) * 0.5),
    );

    // 第一格输入 8 个字，光标移到第 4 个字后面再点「换行」拆成两行。
    let _ = run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("ahhahaha".into())],
    );
    for _ in 0..2 {
        let _ = run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let _ = run_real_frame(&ctx, &mut app, &mut frame, vec![key(egui::Key::Home)]);
    for _ in 0..4 {
        let _ = run_real_frame(&ctx, &mut app, &mut frame, vec![key(egui::Key::ArrowRight)]);
    }
    for _ in 0..2 {
        let _ = run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let line_break = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "换行" => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
        .expect("插入页应有「换行」盒子");
    click(&ctx, &mut app, &mut frame, line_break);
    let draft = app
        .editor
        .table_draft
        .as_ref()
        .expect("表格草稿还在")
        .1
        .clone();
    assert_eq!(draft[1][0], "ahha\nhaha", "换行应把单元格拆成两行");

    // 点击第二行首字母：必须仍落在同一单元格（row=1, col=0, caret=5），
    // 不能被行左侧加号误触成插入新行。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let mut ts = Vec::new();
    for cs in &shapes {
        text_shapes(&cs.shape, &mut ts);
    }
    let hit = ts
        .iter()
        .find_map(|t| {
            if t.galley.text().contains("ahha") && t.galley.rows.len() >= 2 {
                Some(t.pos + t.galley.rows[1].rect().left_center().to_vec2())
            } else {
                None
            }
        })
        .expect("应画出折成两行的单元格文字");
    click(&ctx, &mut app, &mut frame, hit);
    let cell = app.editor.table_cell.expect("点击后应有单元格光标");
    assert_eq!(
        (cell.1, cell.2, cell.3),
        (1, 0, 5),
        "点第二行首字母后光标应落在第一数据格第二行行首，实际 {cell:?}"
    );
    let draft = app
        .editor
        .table_draft
        .as_ref()
        .expect("表格草稿还在")
        .1
        .clone();
    assert_eq!(draft.len(), 4, "点击第二行首字母不应误插入新行：{draft:?}");

    let _ = run_real_frame(&ctx, &mut app, &mut frame, vec![key(egui::Key::Backspace)]);
    for _ in 0..2 {
        let _ = run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let draft = app
        .editor
        .table_draft
        .as_ref()
        .expect("表格草稿还在")
        .1
        .clone();
    assert_eq!(
        draft[1][0], "ahhahaha",
        "第二行行首退格应删掉换行、把两行合并"
    );
    assert_eq!(draft.len(), 4, "退格不应改动表格行数");
    assert!(
        app.doc.source().contains("| ahhahaha |") && !app.doc.source().contains("<br>"),
        "源码应写回合并后的单行文本，实际：{:?}",
        app.doc.source()
    );
    let cell = app.editor.table_cell.expect("退格后仍有单元格光标");
    assert_eq!(
        (cell.1, cell.2, cell.3),
        (1, 0, 4),
        "退格后光标应回到合并处（第一行末尾），实际 {cell:?}"
    );
}
