use super::harness::*;
use super::*;

/// 语言浮层里可能同时出现「分组芯片」和「语言列表行」同名文字，
/// 芯片在最上方，取编辑区内 y 坐标最小的那一个即可稳定命中芯片。
fn top_text_center(shapes: &[egui::epaint::ClippedShape], name: &str) -> Option<egui::Pos2> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t),
            _ => None,
        })
        .filter(|t| t.pos.y > EDITOR_TOP)
        .min_by(|a, b| a.pos.y.total_cmp(&b.pos.y))
        .map(|t| t.pos + t.galley.rect.center().to_vec2())
}

/// 取当前线程最近一次记录的代码组语言按钮矩形（渲染态隐藏时也会记录几何）。
fn group_lang_rect(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
) -> egui::Rect {
    crate::render::CODE_LANG_TRACE.lock().unwrap().clear();
    let _ = run_real_frame_ext(ctx, app, frame, vec![]);
    let me = std::thread::current().id();
    crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == me)
        .map(|e| e.0)
        .expect("代码组应记录语言按钮几何")
}

/// 回归：在引用里插入代码块后，点代码块的功能栏下方留白/分隔线也要能开始写代码。
/// 以前这类点击会被当成「点空白」，把光标甩到文档末尾，看起来像代码块不能编辑。
#[test]
fn click_quoted_code_padding_focuses_code_block() {
    let _trace = super::harness::TRACE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("> 第一行\n> 第二行", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.execute(Command::CodeBlock, &ctx);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 1, "插入后代码块应为活动块");
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let me = std::thread::current().id();
    // 独立代码块的操作按钮已收进右上角悬浮盒（默认隐藏）；用测试钩子拿到操作盒矩形，
    // 再点它左侧 160px、同一高度的代码卡片内区域（避开单行代码时并排的语言按钮）。
    let act = crate::render::CODE_ACT_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.2 == me)
        .map(|e| e.0)
        .expect("代码块应记录右上角悬浮操作盒");
    let p = egui::Pos2::new(act.left() - 160.0, act.center().y);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, true)]);
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, false)]);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 1, "点代码块留白不应把光标甩到别的块");
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 0, 1))),
        "点代码块留白应聚焦代码编辑框"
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
    assert!(!blocks[2].contains('x'), "不应写进后面的引用行：{blocks:?}");
}

/// 代码组：插入后默认 Java / Python 两个标签，切换标签后各写各的代码，
/// 两份代码互不覆盖；源码是规范的四反引号围栏格式。
#[test]
fn code_group_inserts_and_switches_tabs() {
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
    match &app.doc.blocks[1] {
        crate::ast::Block::CodeGroup { items, .. } => {
            assert_eq!(items.len(), 2, "默认两个标签");
            assert_eq!(items[0].lang, "java");
            assert_eq!(items[1].lang, "python");
        }
        other => panic!("应插入代码组：{other:?}"),
    }

    // 在 Java 标签下输入。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("int a = 1;".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let src = app.doc.blocks[1].source().to_string();
    assert!(src.contains("int a = 1;"), "Java 代码应写回：{src}");

    // 顶栏左上角不再保留分组标签；点击右上角语言按钮打开浮层，再点 Python 分组芯片切换。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        top_text_center(&shapes, "Python").is_none(),
        "左上角旧分组标签应已移除"
    );
    let lang_btn = text_center(&shapes, "Java").expect("代码组右上角应有语言/分组按钮");
    for ev in [
        vec![egui::Event::PointerMoved(lang_btn)],
        vec![pointer_button(lang_btn, true)],
        vec![pointer_button(lang_btn, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let py = top_text_center(&shapes, "Python").expect("语言浮层应有 Python 分组芯片");
    for ev in [
        vec![egui::Event::PointerMoved(py)],
        vec![pointer_button(py, true)],
        vec![pointer_button(py, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.group_tab(1), 1, "应切到 python 分组");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("a = 1".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let src = app.doc.blocks[1].source().to_string();
    assert!(src.contains("int a = 1;"), "切换后 Java 代码不能丢：{src}");
    assert!(src.contains("a = 1"), "Python 代码应写回：{src}");
    assert!(src.starts_with("````code-group"), "{src}");
    assert!(
        src.contains("```java") && src.contains("```python"),
        "{src}"
    );
}

/// 渲染态代码组：点标签只切换显示的语言，不进入编辑态。
#[test]
fn rendered_code_group_tab_switches_displayed_language() {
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
    app.execute(Command::CodeGroup, &ctx);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("int a = 1;".into())],
    );
    // 通过右上角语言按钮打开浮层，点 Python 分组芯片切换后写入 Python 代码。
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let lang_btn = text_center(&shapes, "Java").expect("右侧语言/分组按钮");
    click_at(&ctx, &mut app, &mut frame, lang_btn);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let py = top_text_center(&shapes, "Python").expect("语言浮层里的 Python 分组芯片");
    click_at(&ctx, &mut app, &mut frame, py);
    assert_eq!(app.editor.group_tab(1), 1, "应切到 python 分组");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("a = 1".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    // 点回上面的段落，让代码组进入渲染态。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let para = text_center(&shapes, "段落").expect("段落");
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
    assert_eq!(app.editor.active, 0, "代码组应变成渲染态");

    // 渲染态默认显示 Python（上次停留的标签），语言按钮默认隐藏；
    // 一至三行的代码组与代码块一致：悬停右上角操作盒 / 语言按钮热区时同一行露出，
    // 语言按钮在操作盒左侧，且可直接点开语言浮层（无需先进入编辑态）。
    let has = |shapes: &[egui::epaint::ClippedShape], needle: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(has(&shapes, "a = 1"), "渲染态应显示 python 代码");
    assert!(
        text_center(&shapes, "Python").is_none(),
        "渲染态默认不显示语言按钮"
    );
    let lang_r = group_lang_rect(&ctx, &mut app, &mut frame);
    for ev in [vec![egui::Event::PointerMoved(lang_r.center())], vec![]] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        text_center(&shapes, "Python").is_some(),
        "单行代码组渲染态悬停热区应露出同排语言按钮"
    );
    // 渲染态直接点语言按钮：打开浮层但不切到编辑态，选 Java 分组芯片切回。
    click_at(&ctx, &mut app, &mut frame, lang_r.center());
    assert_eq!(
        app.editor.active, 0,
        "渲染态点语言按钮应保持渲染态并打开浮层"
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let java = top_text_center(&shapes, "Java").expect("语言浮层里的 Java 分组芯片");
    click_at(&ctx, &mut app, &mut frame, java);
    assert_eq!(app.editor.group_tab(1), 0, "点分组芯片应切到 java");
    // 点回段落让代码组进入渲染态，应显示 Java 代码。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let para = text_center(&shapes, "段落").expect("段落");
    click_at(&ctx, &mut app, &mut frame, para);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(has(&shapes, "int a = 1;"), "渲染态应显示 java 代码");
}

/// 代码组与代码块共用悬浮布局：一至三行时语言按钮在操作盒左侧同一行展开，
/// 超过三行（第四行起）才平滑转移到右下角并贴齐内层右边框。
#[test]
fn code_group_short_language_button_sits_left_of_actions_until_fourth_line() {
    let _trace = super::harness::TRACE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let one = "段落\n\n````code-group\n```java\nint a = 1;\n```\n```python\nprint(1)\n```\n````";
    let three = "````code-group\n```java\nint a = 1;\nint b = 2;\nint c = 3;\n```\n```python\nprint(1)\n```\n````";
    let four = "````code-group\n```java\nint a = 1;\nint b = 2;\nint c = 3;\nint d = 4;\n```\n```python\nprint(1)\n```\n````";
    app.doc = Document::new(one, None);
    app.home = false;
    app.editor.active = 0;
    let gidx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::CodeGroup { .. }))
        .expect("文档里应有代码组");
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let me = std::thread::current().id();
    let geom = |ctx: &egui::Context,
                app: &mut MarkdApp,
                frame: &mut eframe::Frame|
     -> (egui::Rect, egui::Rect) {
        crate::render::CODE_ACT_TRACE.lock().unwrap().clear();
        crate::render::CODE_LANG_TRACE.lock().unwrap().clear();
        let _ = run_real_frame_ext(ctx, app, frame, vec![]);
        let act = crate::render::CODE_ACT_TRACE
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|e| e.2 == me)
            .map(|e| e.0)
            .expect("代码组应记录右上角悬浮操作盒");
        let lang = crate::render::CODE_LANG_TRACE
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|e| e.3 == me)
            .map(|e| e.0)
            .expect("代码组应记录语言按钮几何");
        (act, lang)
    };

    let (act_one, lang_one) = geom(&ctx, &mut app, &mut frame);
    assert!(
        (lang_one.center().y - act_one.center().y).abs() <= 4.0,
        "单行代码组语言按钮应与操作盒同一行：lang={lang_one:?} act={act_one:?}"
    );
    assert!(
        lang_one.right() < act_one.left(),
        "单行代码组语言按钮应在操作盒左侧：lang={lang_one:?} act={act_one:?}"
    );
    // 渲染态悬停右上角热区：操作盒与语言按钮一起露出（与代码块一致）。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(act_one.center())],
    );
    let mut shapes = Vec::new();
    for _ in 0..4 {
        shapes = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]).0;
    }
    assert!(
        text_center(&shapes, "Java").is_some(),
        "单行代码组悬停右上角热区应同时显示同排语言按钮"
    );

    // 三行仍保持同排；操作盒位置不动。
    app.doc.edit_block(gidx, three);
    for _ in 0..24 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    eprintln!(
        "AFTER THREE blocks={} src={:?}",
        app.doc.blocks.len(),
        app.doc.source()
    );
    let (act_three, lang_three) = geom(&ctx, &mut app, &mut frame);
    eprintln!("THREE act={act_three:?} lang={lang_three:?}");
    assert!(
        (lang_three.center().y - act_three.center().y).abs() <= 4.0,
        "三行代码组语言按钮仍应与操作盒同一行：lang={lang_three:?} act={act_three:?}"
    );
    assert!(
        lang_three.right() < act_three.left(),
        "三行代码组语言按钮仍应在操作盒左侧：lang={lang_three:?} act={act_three:?}"
    );

    // 第四行起平滑移到右下角，右侧贴齐操作盒 / 内层编辑区右边框。
    app.doc.edit_block(gidx, four);
    for _ in 0..24 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    eprintln!(
        "AFTER FOUR blocks={} src={:?}",
        app.doc.blocks.len(),
        app.doc.source()
    );
    let (act_four, lang_four) = geom(&ctx, &mut app, &mut frame);
    eprintln!("FOUR act={act_four:?} lang={lang_four:?}");
    assert!(
        lang_four.center().y > lang_three.center().y + 8.0,
        "第四行起语言按钮应下移到右下角：before={lang_three:?} after={lang_four:?}"
    );
    assert!(
        (lang_four.right() - act_four.right()).abs() <= 1.5,
        "多行代码组语言按钮右边应贴齐内层右边框：lang={lang_four:?} act={act_four:?}"
    );
    assert!(
        (act_four.top() - act_one.top()).abs() <= 1.0
            && (act_four.right() - act_one.right()).abs() <= 1.0,
        "代码组操作盒应始终固定在右上角：one={act_one:?} four={act_four:?}"
    );
}

/// 渲染态代码组：重复语言名自动加序号（Java 1 / Java 2）；点激活标签打开与代码块
/// 共用的语言浮层，点非激活标签只切换分组。
#[test]
fn code_group_duplicate_labels_and_shared_language_popover() {
    let _trace = super::harness::TRACE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let md = "段落\n\n````code-group\n```java\nint a = 1;\n```\n```java\nint b = 2;\n```\n```python\nprint(3)\n```\n````";
    app.doc = Document::new(md, None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
            _ => None,
        })
    };
    let has = |shapes: &[egui::epaint::ClippedShape], needle: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };

    let gidx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::CodeGroup { .. }))
        .expect("文档里应有代码组");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        find(&shapes, "Java 1").is_none() && find(&shapes, "Java 2").is_none(),
        "顶栏左上角不应再保留分组标签"
    );
    assert!(
        find(&shapes, "Python").is_none(),
        "Python 不再占用左上角标签"
    );
    assert!(
        text_center(&shapes, "Java").is_none(),
        "渲染态不应显示右下角语言按钮"
    );
    // 渲染态悬停露出同排语言按钮；点它打开浮层，顶部出现分组芯片。
    let lang_r = group_lang_rect(&ctx, &mut app, &mut frame);
    for ev in [vec![egui::Event::PointerMoved(lang_r.center())], vec![]] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let lang_btn = text_center(&shapes, "Java").expect("渲染态悬停应显示同排语言/分组按钮");
    click(&ctx, &mut app, &mut frame, lang_btn);
    assert_eq!(
        app.editor.active, 0,
        "渲染态点语言按钮只打开浮层，不应切到编辑态"
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        top_text_center(&shapes, "Java 1").is_some(),
        "重复语言名应带序号 1"
    );
    assert!(
        top_text_center(&shapes, "Java 2").is_some(),
        "重复语言名应带序号 2"
    );
    assert!(
        top_text_center(&shapes, "Python").is_some(),
        "不重复的语言名不加序号"
    );
    assert!(has(&shapes, "3 个分组"), "浮层顶部应显示分组数量");
    assert!(
        has(&shapes, "右键语言按钮可增删"),
        "浮层顶部应有分组增删提示"
    );
    assert!(has(&shapes, "搜索语言"), "浮层应包含语言搜索区");

    // 点 Java 2 分组芯片：切到第二个分组，并关闭语言浮层。
    let second = top_text_center(&shapes, "Java 2").expect("Java 2 分组芯片");
    click(&ctx, &mut app, &mut frame, second);
    assert_eq!(app.editor.active, 0, "渲染态切换分组应保持渲染态");
    assert_eq!(app.editor.group_tab(gidx), 1, "应切到第二个分组");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(!has(&shapes, "搜索语言"), "切换分组后应关闭语言浮层");
    assert!(has(&shapes, "int b = 2;"), "应显示第二个分组的代码");

    // 悬停右上角热区后重新点语言按钮（当前语言 Java）：打开与代码块共用的语言搜索浮层。
    let lang_r = group_lang_rect(&ctx, &mut app, &mut frame);
    for ev in [vec![egui::Event::PointerMoved(lang_r.center())], vec![]] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let lang_btn = text_center(&shapes, "Java").expect("当前分组语言按钮");
    click(&ctx, &mut app, &mut frame, lang_btn);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        has(&shapes, "搜索语言"),
        "点语言按钮应打开与代码块共用的语言搜索浮层"
    );
    assert!(
        has(&shapes, "全部语言"),
        "浮层应包含与代码块相同的语言列表区域"
    );
}

/// 代码组的按钮：复制只复制当前标签的代码；折叠/展开、删除（带确认）与代码块一致。
#[test]
fn code_group_copy_fold_and_delete_buttons() {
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
    app.execute(Command::CodeGroup, &ctx);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("int a = 1;".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };
    // 右上角操作盒默认隐藏；把鼠标移入第一行右上角热区后四个按钮才浮现。
    let hover_act = |ctx: &egui::Context,
                     app: &mut MarkdApp,
                     frame: &mut eframe::Frame|
     -> Vec<egui::epaint::ClippedShape> {
        let me = std::thread::current().id();
        crate::render::CODE_ACT_TRACE
            .lock()
            .unwrap()
            .retain(|e| e.2 != me);
        let _ = run_real_frame_ext(ctx, app, frame, vec![]);
        let act = crate::render::CODE_ACT_TRACE
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|e| e.2 == me)
            .map(|e| e.0)
            .expect("代码组应记录悬浮操作盒矩形");
        run_real_frame(
            ctx,
            app,
            frame,
            vec![egui::Event::PointerMoved(act.center())],
        );
        for _ in 0..3 {
            run_real_frame(ctx, app, frame, vec![]);
        }
        let (shapes, _) = run_real_frame_ext(ctx, app, frame, vec![]);
        shapes
    };

    // 1) 复制：编辑态点「复制」，剪贴板只拿到当前标签（java）的代码。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let copy = find(&shapes, "复制").expect("编辑态应有复制按钮");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(copy)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(copy, true)]);
    let (_, copied) = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(copy, false)],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(copied, "int a = 1;", "复制应只复制当前标签的代码");

    // 2) 折叠：点「折叠」后块进入折叠态；折叠摘要可点击展开，操作盒也能悬停呼出「展开」。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let fold = find(&shapes, "折叠").expect("应有折叠按钮");
    click(&ctx, &mut app, &mut frame, fold);
    assert!(app.editor.folded.contains(&1), "折叠状态应记录在代码组上");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(find(&shapes, "已折叠").is_some());
    // 折叠摘要整条可点展开。
    let unfold = text_center(&shapes, "展开").expect("折叠后摘要应有「展开」");
    click(&ctx, &mut app, &mut frame, unfold);
    assert!(!app.editor.folded.contains(&1), "展开后应移除折叠状态");

    // 3) 删除：渲染态操作盒默认隐藏，先悬停第一行右上角呼出按钮。
    let shapes = hover_act(&ctx, &mut app, &mut frame);
    let del = find(&shapes, "删除").expect("应有删除按钮");
    click(&ctx, &mut app, &mut frame, del);
    assert_eq!(app.code_delete_confirm, Some(1), "应弹出删除确认");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let cancel = find(&shapes, "取消").expect("确认窗应有取消");
    click(&ctx, &mut app, &mut frame, cancel);
    assert_eq!(app.code_delete_confirm, None);
    assert!(
        matches!(app.doc.blocks[1], crate::ast::Block::CodeGroup { .. }),
        "取消后代码组应保留"
    );

    let shapes = hover_act(&ctx, &mut app, &mut frame);
    let del = find(&shapes, "删除").expect("删除按钮");
    click(&ctx, &mut app, &mut frame, del);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let confirm = find(&shapes, "确定删除").expect("确认按钮");
    click(&ctx, &mut app, &mut frame, confirm);
    assert_eq!(
        app.doc.blocks.len(),
        1,
        "确认后代码组应整块删除：{:?}",
        app.doc.source()
    );
}

/// 代码组的语言下拉：改的是当前标签的语言，tab 标签与源码围栏同步更新。
#[test]
fn code_group_language_combo_changes_active_tab() {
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
    app.execute(Command::CodeGroup, &ctx);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    // 点回段落，让代码组进入渲染态（语言下拉在渲染态标题栏里）。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let para = text_center(&shapes, "段落").expect("段落");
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

    // 渲染态一至三行的代码组：悬停热区露出同排语言按钮；点它直接在渲染态打开语言浮层。
    let lang_r = group_lang_rect(&ctx, &mut app, &mut frame);
    for ev in [vec![egui::Event::PointerMoved(lang_r.center())], vec![]] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let tab = text_center(&shapes, "Java").expect("渲染态悬停应显示同排语言按钮");
    for ev in [
        vec![egui::Event::PointerMoved(tab)],
        vec![pointer_button(tab, true)],
        vec![pointer_button(tab, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    assert_eq!(app.editor.active, 0, "渲染态点语言按钮只打开浮层");

    // 点浮层顶部搜索框并输入 flutter。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let hint = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("搜索语言") => {
                Some(t.pos + egui::vec2(3.0, 3.0))
            }
            _ => None,
        })
        .expect("语言浮层里应有搜索框");
    for ev in [
        vec![egui::Event::PointerMoved(hint)],
        vec![pointer_button(hint, true)],
        vec![pointer_button(hint, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("flutter".into())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);

    // 搜「flutter」后列表里只剩这一行（别名各自成项），点它就把围栏写成 ```flutter。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let c = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text().eq_ignore_ascii_case("dart") && t.pos.y > hint.y + 20.0 =>
            {
                Some(t.pos)
            }
            _ => None,
        })
        .expect("搜 flutter 后语言浮层里应有 dart（flutter 的规范语言）这一行");
    let p = c + egui::vec2(3.0, 3.0);
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    match &app.doc.blocks[1] {
        crate::ast::Block::CodeGroup { items, .. } => {
            assert_eq!(
                items[0].lang, "dart",
                "java 标签应改成 dart（flutter 的规范语言）：{items:?}"
            );
            assert_eq!(items[1].lang, "python", "其它标签不受影响：{items:?}");
        }
        other => panic!("代码组应保留：{other:?}"),
    }
    assert!(
        app.doc.blocks[1].source().contains("```dart"),
        "源码围栏应更新"
    );
    // flutter 是 dart 的别名写法：围栏里是 flutter，高亮仍按 dart 走
    assert_eq!(
        crate::render::canonical_language("flutter"),
        Some("dart"),
        "别名写法应归一到规范语言"
    );
    assert_eq!(crate::render::canonical_language("dart"), Some("dart"));
}

/// 代码组标签的增删集成在语言按钮（激活标签）的右键菜单：
/// 右键弹出「分组操作」→「增加一组（右侧）」/「删除当前组」，至少保留一个；
/// 新增组插在当前组右侧并激活，删减时其它标签的代码不受影响。
#[test]
fn code_group_add_and_remove_tabs() {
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
    app.execute(Command::CodeGroup, &ctx);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("int a = 1;".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    let find_full = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };
    let right_click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers: Default::default(),
                }],
                vec![egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
            ] {
                run_real_frame(ctx, app, frame, ev);
            }
            // Area 首帧是 sizing pass；菜单还有 180ms 的缩放/上移动画（测试每帧 1/60s），
            // 等动画结束再找文字与点击，避免点到缩放中的旧坐标。
            for _ in 0..14 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };
    let active_tab_center =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame| -> egui::Pos2 {
            crate::render::CODE_LANG_TRACE.lock().unwrap().clear();
            let _ = run_real_frame_ext(ctx, app, frame, vec![]);
            let me = std::thread::current().id();
            crate::render::CODE_LANG_TRACE
                .lock()
                .unwrap()
                .iter()
                .rev()
                .find(|e| e.3 == me)
                .map(|e| e.0.center())
                .expect("代码组应有语言按钮（激活标签）")
        };
    let open_group_menu = |ctx: &egui::Context,
                           app: &mut MarkdApp,
                           frame: &mut eframe::Frame|
     -> Vec<egui::epaint::ClippedShape> {
        let p = active_tab_center(ctx, app, frame);
        right_click(ctx, app, frame, p);
        let (shapes, _) = run_real_frame_ext(ctx, app, frame, vec![]);
        assert!(
            find_full(&shapes, "分组操作").is_some(),
            "右键语言按钮应弹出分组操作菜单"
        );
        assert!(
            find_full(&shapes, "增加一组").is_some(),
            "菜单应有「增加一组」"
        );
        assert!(
            find_full(&shapes, "删除当前组").is_some(),
            "菜单应有「删除当前组」"
        );
        assert!(
            find_full(&shapes, "删除代码组").is_some(),
            "菜单应有「删除代码组」"
        );
        shapes
    };
    let tabs = |app: &MarkdApp| -> Vec<(String, String)> {
        match &app.doc.blocks[1] {
            crate::ast::Block::CodeGroup { items, .. } => items
                .iter()
                .map(|i| (i.lang.clone(), i.code.clone()))
                .collect(),
            other => panic!("代码组应保留：{other:?}"),
        }
    };

    // 1) 编辑态右键语言按钮 → 增加一组：插在当前组右侧并激活，变成三个标签。
    let shapes = open_group_menu(&ctx, &mut app, &mut frame);
    let add = find_full(&shapes, "增加一组").expect("增加一组");
    click(&ctx, &mut app, &mut frame, add);
    assert_eq!(tabs(&app).len(), 3, "应新增一个标签");
    assert_eq!(app.editor.group_tab(1), 1, "新组应插在当前组右侧并激活");
    assert_eq!(tabs(&app)[0].1, "int a = 1;", "原有 Java 代码不能丢");
    assert_eq!(tabs(&app)[2].0, "python", "原 Python 组留在新组右侧");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("print(1)".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(tabs(&app)[1].1, "print(1)", "新标签可正常输入");

    // 2) 编辑态右键 → 删除当前组：删掉第二个标签，其余保留。
    let shapes = open_group_menu(&ctx, &mut app, &mut frame);
    let remove = find_full(&shapes, "删除当前组").expect("删除当前组");
    click(&ctx, &mut app, &mut frame, remove);
    let t = tabs(&app);
    assert_eq!(t.len(), 2, "应删除当前标签：{t:?}");
    assert_eq!(t[0], ("java".to_string(), "int a = 1;".to_string()));
    assert_eq!(t[1].0, "python", "其它标签保持原样：{t:?}");
    assert_eq!(app.editor.group_tab(1), 1, "删除后切到相邻标签");

    // 3) 渲染态右键 → 增加一组：新增后直接进入编辑。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let para = text_center(&shapes, "段落").expect("段落");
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
    // 渲染态点代码正文进入编辑态后，再右键语言按钮增删分组。
    let me = std::thread::current().id();
    crate::render::CODE_ACT_TRACE.lock().unwrap().clear();
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let act = crate::render::CODE_ACT_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.2 == me)
        .map(|e| e.0)
        .expect("代码组应记录右上角悬浮操作盒");
    // 操作盒左侧 260px 落在代码正文区域（避开紧挨操作盒左侧的同排语言按钮）。
    let body = egui::Pos2::new(act.left() - 260.0, act.center().y);
    click(&ctx, &mut app, &mut frame, body);
    assert_eq!(app.editor.active, 1, "点代码正文应回到编辑态");
    let shapes = open_group_menu(&ctx, &mut app, &mut frame);
    let add = find_full(&shapes, "增加一组").expect("编辑态增加一组");
    click(&ctx, &mut app, &mut frame, add);
    assert_eq!(tabs(&app).len(), 3, "渲染态也应能新增标签");
    assert_eq!(app.editor.active, 1, "新增后应进入编辑");
    assert_eq!(app.editor.group_tab(1), 2, "新组应插在 Python 右侧");

    // 4) 删到只剩两个分组：再点「删除当前组」不再删除（菜单项禁用，提示最低 2 组）。
    let shapes = open_group_menu(&ctx, &mut app, &mut frame);
    let remove = find_full(&shapes, "删除当前组").expect("删除当前组");
    click(&ctx, &mut app, &mut frame, remove);
    assert_eq!(tabs(&app).len(), 2, "应删到 2 个分组");
    let shapes = open_group_menu(&ctx, &mut app, &mut frame);
    assert!(
        find_full(&shapes, "最低 2 组").is_some(),
        "只剩两个分组时菜单应提示最低保留数量"
    );
    if let Some(remove) = find_full(&shapes, "删除当前组") {
        click(&ctx, &mut app, &mut frame, remove);
    }
    assert_eq!(tabs(&app).len(), 2, "代码组最低保留两个分组");
    assert_eq!(tabs(&app)[0].0, "java", "保留的应是 Java");
    assert_eq!(tabs(&app)[1].0, "python", "保留的应是 Python");

    // 5) 分组菜单里的「删除代码组」：进入确认弹窗，取消保留，确认后整块删除。
    let shapes = open_group_menu(&ctx, &mut app, &mut frame);
    let delete_group = find_full(&shapes, "删除代码组").expect("删除代码组");
    click(&ctx, &mut app, &mut frame, delete_group);
    assert_eq!(
        app.code_delete_confirm,
        Some(1),
        "点「删除代码组」应进入整块删除确认"
    );
    assert!(matches!(
        app.doc.blocks.get(1),
        Some(crate::ast::Block::CodeGroup { .. })
    ));
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let cancel = find_full(&shapes, "取消").expect("确认弹窗应有取消按钮");
    click(&ctx, &mut app, &mut frame, cancel);
    assert_eq!(app.code_delete_confirm, None);
    assert!(
        matches!(
            app.doc.blocks.get(1),
            Some(crate::ast::Block::CodeGroup { .. })
        ),
        "取消后代码组应保留"
    );
    for _ in 0..12 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let shapes = open_group_menu(&ctx, &mut app, &mut frame);
    let delete_group = find_full(&shapes, "删除代码组").expect("再次打开菜单");
    click(&ctx, &mut app, &mut frame, delete_group);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let confirm = find_full(&shapes, "确定删除").expect("确认删除按钮");
    click(&ctx, &mut app, &mut frame, confirm);
    assert_eq!(app.code_delete_confirm, None);
    assert!(
        !app.doc
            .blocks
            .iter()
            .any(|b| matches!(b, crate::ast::Block::CodeGroup { .. })),
        "确认后代码组整块应被删除：{:?}",
        app.doc.source()
    );
}

/// 回归：引用按钮点一次就生效。
/// 1) 按下到松开鼠标轻微抖动（7px）仍算点击（以前会被当成拖动，要点两次）；
/// 2) 双击引用按钮只加一次引用（第二击不再立刻取消掉第一击）。
#[test]
fn quote_button_single_click_survives_jitter_and_double_click() {
    let setup = || {
        let ctx = egui::Context::default();
        // 与打包应用保持一致：放宽点击判定（见 MarkdApp::new）。
        ctx.memory_mut(|m| {
            let o = &mut m.options.input_options;
            o.max_click_dist = 10.0;
            o.max_click_duration = 1.5;
        });
        let mut app = test_app();
        let frame = eframe::Frame::_new_kittest();
        app.doc = Document::new("第一段文字\n\n第二段文字", None);
        app.home = false;
        app.editor.active = 0;
        (ctx, app, frame)
    };
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
            _ => None,
        })
    };

    // 1) 轻微抖动的一次点击：引号应立刻加上。
    {
        let (ctx, mut app, mut frame) = setup();
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let p = find(&shapes, "引用").expect("引用按钮") + egui::vec2(5.0, 5.0);
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(p)],
        );
        run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, true)]);
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(p + egui::vec2(7.0, 0.0))],
        );
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![pointer_button(p + egui::vec2(7.0, 0.0), false)],
        );
        for _ in 0..2 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        assert_eq!(
            app.doc.blocks[0].source(),
            "> 第一段文字",
            "轻微抖动的单击也应生效"
        );
    }

    // 2) 双击：第一次已经加上引用，第二击不能把它取消。
    {
        let (ctx, mut app, mut frame) = setup();
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let p = find(&shapes, "引用").expect("引用按钮") + egui::vec2(5.0, 5.0);
        for _ in 0..2 {
            run_real_frame(
                &ctx,
                &mut app,
                &mut frame,
                vec![egui::Event::PointerMoved(p)],
            );
            run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, true)]);
            run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, false)]);
        }
        for _ in 0..2 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        assert_eq!(
            app.doc.blocks[0].source(),
            "> 第一段文字",
            "双击引用按钮不应互相抵消"
        );
    }
}

/// Mermaid V13 图表库：36 种类型、中英双语齐全，每个模板都是合法围栏，
/// 且插入后能解析成单个图表块（而不是普通代码块）。
#[test]
fn mermaid_templates_cover_all_types() {
    let all: Vec<_> = crate::mermaid::all_diagrams().collect();
    assert_eq!(all.len(), crate::mermaid::diagram_count());
    assert_eq!(all.len(), 36, "Mermaid V13 目录应覆盖 36 种类型");
    for need in [
        "flowchart",
        "swimlane",
        "architecture",
        "usecase",
        "eventmodeling",
        "json",
        "yaml",
        "treeview",
        "wardley",
        "venn",
        "railroad-ir",
        "railroad-ebnf",
        "railroad-abnf",
        "railroad-peg",
        "ishikawa",
    ] {
        assert!(all.iter().any(|d| d.id == need), "缺少图类型：{need}");
    }
    for d in &all {
        assert!(
            !d.name_zh.is_empty() && !d.name_en.is_empty(),
            "{} 缺少中英名称",
            d.id
        );
        assert!(!d.description.is_empty(), "{} 缺少用途说明", d.id);
        let tpl = d.template;
        assert!(
            tpl.starts_with("```mermaid\n") && tpl.ends_with("```"),
            "{} 模板应是闭合的 mermaid 围栏：{tpl}",
            d.id
        );
        let body = tpl
            .trim_start_matches("```mermaid\n")
            .trim_end_matches("```")
            .trim();
        let first = body.lines().next().unwrap_or_default();
        assert!(
            !first.is_empty() && !first.starts_with(' '),
            "{} 首行应是图类型：{first:?}",
            d.id
        );
        let doc = Document::new(tpl, None);
        assert_eq!(
            doc.blocks.len(),
            1,
            "{} 应解析为单块：{:?}",
            d.id,
            doc.blocks
        );
        assert!(
            matches!(doc.blocks[0], crate::ast::Block::Diagram { .. }),
            "{} 应解析为图表块，实际 {:?}",
            d.id,
            doc.blocks[0]
        );
    }
}

/// 高级页公式拆成三个独立按钮：行内公式 / 数学公式 / 化学公式（图标取自参考页）。
#[test]
fn toolbar_formula_three_buttons_split_and_insert_inline() {
    let labels = ["行内公式", "数学公式", "化学公式"];
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    // 只认工具条下半区的文字，避开上方同名的功能区选项卡。
    let top = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    };
    let any_text = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let click =
        |app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(p), pointer_button(p, true)],
            );
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            for _ in 0..3 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };

    // 插入页没有公式入口。
    app.toolbar_tab = ToolbarTab::Insert;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in labels.iter().chain(std::iter::once(&"公式")) {
        assert!(top(&shapes, label).is_none(), "插入页不该有「{label}」入口");
    }

    // 高级页：旧「公式」下拉消失，换成三个并排的独立按钮，各自占一个标准盒子。
    app.toolbar_tab = ToolbarTab::Advanced;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        top(&shapes, "公式").is_none(),
        "旧「公式」下拉按钮应已拆成三个独立按钮"
    );
    let mut centers = Vec::new();
    for label in labels {
        let btn = top(&shapes, label).unwrap_or_else(|| panic!("高级页应有「{label}」按钮"));
        let btn_rect = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Rect(r)
                    if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                        && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5
                        && r.rect.contains(btn) =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("「{label}」应是标准尺寸的独立按钮"));
        assert!(
            btn.y > btn_rect.top() + TOOLBOX_HEIGHT * 0.5,
            "下半区写文字，上半区留给图标"
        );
        centers.push(btn_rect.center());
    }
    assert!(
        centers.windows(2).all(|w| w[0].x < w[1].x),
        "三个公式按钮应按 行内公式 → 数学公式 → 化学公式 从左到右排列：{centers:?}"
    );

    // 点「行内公式」打开行内公式弹窗，而不是立即插入：确认弹窗内容后再点「插入公式」。
    app.new_document();
    app.toolbar_tab = ToolbarTab::Advanced;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let inline_btn = top(&shapes, "行内公式").expect("行内公式按钮");
    click(&mut app, &ctx, &mut frame, inline_btn);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        any_text(&shapes, "INLINE FORMULA").is_some(),
        "应打开行内公式弹窗"
    );
    assert!(
        any_text(&shapes, "行内效果预览").is_some(),
        "弹窗应包含行内效果预览"
    );
    assert!(any_text(&shapes, "插入公式").is_some(), "弹窗应有插入按钮");
    let insert_btn = any_text(&shapes, "插入公式").expect("插入公式按钮");
    click(&mut app, &ctx, &mut frame, insert_btn);
    assert!(
        app.doc.source().contains("$E = mc^2$"),
        "确认插入后应写入行内公式，实际 {:?}",
        app.doc.source()
    );
    assert!(!app.formula_studio.is_open(), "插入后弹窗应关闭");
}

/// 高级页「数学公式」打开公式工作室：6 个学段 + 模板 + 编辑区 + 预览 + 编号开关。
#[test]
fn toolbar_block_formula_studio_opens_and_inserts_block_formula() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Advanced;
    let map_text = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let has_text = |shapes: &[egui::epaint::ClippedShape], name: &str| -> bool {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text() == name,
            _ => false,
        })
    };
    let click =
        |app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(p), pointer_button(p, true)],
            );
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            for _ in 0..3 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let formula_btn = map_text(&shapes, "数学公式").expect("高级页应有「数学公式」按钮");
    click(&mut app, &ctx, &mut frame, formula_btn);

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in [
        "BLOCK FORMULA STUDIO",
        "TeX 编辑区",
        "实时预览",
        "显示编号",
        "插入公式",
    ] {
        assert!(has_text(&shapes, label), "数学公式弹窗应显示「{label}」");
    }
    for label in ["小学", "初中", "高中", "大学", "研究生", "博士"] {
        assert!(
            map_text(&shapes, label).is_some(),
            "公式弹窗应显示学段「{label}」"
        );
    }
    assert!(
        app.formula_studio.is_open(),
        "点击数学公式应打开弹窗而不是直接插入"
    );

    // 切到「初中」再点模板「二次公式」：模板条应换成初中公式并选中该模板。
    let junior = map_text(&shapes, "初中").expect("初中标签");
    click(&mut app, &ctx, &mut frame, junior);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let tpl = map_text(&shapes, "二次公式").expect("初中应展示二次公式模板");
    click(&mut app, &ctx, &mut frame, tpl);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);

    // 点「插入公式」：把选中的二次公式写成标准块级公式。
    let insert = map_text(&shapes, "插入公式").expect("插入公式按钮");
    click(&mut app, &ctx, &mut frame, insert);
    let src = app.doc.source();
    assert!(
        src.contains("$$\nx = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}\n$$"),
        "应插入二次公式块级公式，实际：{src:?}"
    );
    assert!(
        app.doc
            .blocks
            .iter()
            .any(|b| matches!(b, crate::ast::Block::Math { .. })),
        "插入的公式应被解析成公式块：{:?}",
        app.doc.blocks
    );
}

/// 高级页「化学公式」打开化学工作室：化学分类 + 反应式编辑区 + 化学预览。
#[test]
fn toolbar_chem_formula_studio_opens_and_inserts_chem_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Advanced;
    let map_text = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let has_text = |shapes: &[egui::epaint::ClippedShape], name: &str| -> bool {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text() == name,
            _ => false,
        })
    };
    let click =
        |app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(p), pointer_button(p, true)],
            );
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            for _ in 0..3 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let chem_btn = map_text(&shapes, "化学公式").expect("高级页应有「化学公式」按钮");
    click(&mut app, &ctx, &mut frame, chem_btn);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in [
        "CHEMISTRY REACTION STUDIO",
        "化学反应式编辑区",
        "实时预览",
        "插入化学式",
        "快捷符号",
    ] {
        assert!(has_text(&shapes, label), "化学公式弹窗应显示「{label}」");
    }
    // 快捷符号条已放大：标题 10.5，符号芯片字号 12.5（不再是 9.5/10.5 的小灰块）。
    let text_size = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<f32> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => t
                .galley
                .job
                .sections
                .first()
                .map(|sec| sec.format.font_id.size),
            _ => None,
        })
    };
    assert!(
        text_size(&shapes, "快捷符号").unwrap_or(0.0) >= 10.5,
        "快捷符号标题字号应放大到 10.5"
    );
    assert!(
        text_size(&shapes, "→").unwrap_or(0.0) >= 12.0,
        "快捷符号按钮字号应放大到 12.5"
    );
    assert!(
        !has_text(
            &shapes,
            "左侧书写化学反应式，右侧实时预览；支持条件箭头、气体沉淀、电荷与热效应。"
        ),
        "化学公式弹窗不应再显示多余的顶部说明小字"
    );
    // 分类胶囊按学习阶段：名称与计数徽标分开绘制。
    for label in ["初中", "高中", "大学", "硕士", "博士"] {
        assert!(has_text(&shapes, label), "化学弹窗应有分类「{label}」");
    }
    assert!(has_text(&shapes, "9"), "初中阶段计数徽标应显示 9");
    // 切到「高中」分类，点「高炉炼铁」模板后再插入。
    let senior = map_text(&shapes, "高中").expect("高中分类");
    click(&mut app, &ctx, &mut frame, senior);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(has_text(&shapes, "12"), "高中阶段计数徽标应显示 12");
    let tpl = map_text(&shapes, "高炉炼铁").expect("高中分类应展示高炉炼铁");
    click(&mut app, &ctx, &mut frame, tpl);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let insert = map_text(&shapes, "插入化学式").expect("插入化学式按钮");
    click(&mut app, &ctx, &mut frame, insert);
    let src = app.doc.source();
    assert!(
        src.contains("\\ce{Fe2O3 + 3CO ->[高温] 2Fe + 3CO2}"),
        "应插入高炉炼铁化学公式块，实际：{src:?}"
    );
    assert!(
        app.doc
            .blocks
            .iter()
            .any(|b| matches!(b, crate::ast::Block::Math { .. })),
        "插入的化学式应被解析成公式块：{:?}",
        app.doc.blocks
    );
}

#[test]
fn quote_bar_geometry_is_identical_in_both_states() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("> 甲乙丙丁\n\n正文段落", None);
    app.home = false;
    app.editor.active = 2;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    fn collect_quote_bars(shape: &egui::Shape, fill: egui::Color32, out: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Rect(r) if r.fill == fill && r.rect.width() <= 8.0 => {
                out.push(r.rect);
            }
            egui::Shape::Mesh(m)
                if !m.vertices.is_empty() && m.vertices.iter().all(|v| v.color == fill) =>
            {
                let mut min = egui::pos2(f32::INFINITY, f32::INFINITY);
                let mut max = egui::pos2(f32::NEG_INFINITY, f32::NEG_INFINITY);
                for v in &m.vertices {
                    min.x = min.x.min(v.pos.x);
                    min.y = min.y.min(v.pos.y);
                    max.x = max.x.max(v.pos.x);
                    max.y = max.y.max(v.pos.y);
                }
                let rect = egui::Rect::from_min_max(min, max);
                if rect.width() <= 8.0 {
                    out.push(rect);
                }
            }
            egui::Shape::Vec(v) => {
                for s in v {
                    collect_quote_bars(s, fill, out);
                }
            }
            _ => {}
        }
    }
    let bar = |app: &mut MarkdApp, frame: &mut eframe::Frame| -> (f32, f32, f32, f32) {
        let (shapes, _) = run_real_frame_ext(&ctx, app, frame, vec![]);
        let fill = app.theme.quote_bar;
        let mut rects = Vec::new();
        for cs in &shapes {
            collect_quote_bars(&cs.shape, fill, &mut rects);
        }
        let b = rects.first().copied().expect("引用块要画左侧竖线");
        assert_eq!(rects.len(), 1, "只该有一条竖线，实际 {rects:?}");
        (b.min.x, b.min.y, b.width(), b.height())
    };
    let before = bar(&mut app, &mut frame);

    let p = {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text().contains("甲乙丙丁") => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .expect("引用正文")
    };
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p), pointer_button(p, true)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, false)]);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 0, "夹具：引用块要已成为活动块（编辑态）");
    let after = bar(&mut app, &mut frame);
    assert_eq!(
        after.0, before.0,
        "点击后竖线横向位置变了：{before:?} -> {after:?}"
    );
    assert!(
        (after.1 - before.1).abs() <= 0.75,
        "点击后竖线纵向跳了：{before:?} -> {after:?}"
    );
    assert_eq!(
        after.2, before.2,
        "点击后竖线线宽变了：{before:?} -> {after:?}"
    );
    // 高度允许 ≤1px 的字体量测差（Label 与 TextEdit 行高取整不同，实测 45→46）。
    assert!(
        (after.3 - before.3).abs() <= 1.0,
        "点击后竖线高度变化超过容差：{before:?} -> {after:?}"
    );
    // 可见块高由上面的竖线高度断言覆盖（含 13px 上下内边距）；排版表 raw_height
    // 还夹着块后间距，两态对间距的计入方式不同，不再作为本测试口径。
}

/// 原「插入」页的「代码」下拉已拆成三个独立盒子，只放在「代码和公式」选项卡。
#[test]
fn toolbar_code_boxes_are_flat_in_code_formula_tab() {
    let labels = ["行内代码", "代码块", "代码组"];
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let top = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    };
    let click =
        |app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(p), pointer_button(p, true)],
            );
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            for _ in 0..2 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };

    // 插入页不再有汇总「代码」下拉，也不平铺这三项。
    app.toolbar_tab = ToolbarTab::Insert;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in labels.iter().chain(std::iter::once(&"代码")) {
        assert!(
            top(&shapes, label).is_none(),
            "插入页不该再有「{label}」入口"
        );
    }

    // 代码和公式页：三个盒子平铺，点「代码组」真的插入代码组围栏。
    app.toolbar_tab = ToolbarTab::Advanced;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in labels {
        assert!(
            top(&shapes, label).is_some(),
            "代码和公式页应有独立的「{label}」盒子"
        );
    }
    let group = top(&shapes, "代码组").expect("代码组盒子");
    click(&mut app, &ctx, &mut frame, group);
    assert!(
        app.doc.source().contains("````code-group"),
        "点「代码组」应插入代码组，实际 {:?}",
        app.doc.source()
    );

    // 下半区不该再有「插入」汇总入口。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        top(&shapes, "插入").is_none(),
        "下半区不该再有「插入」下拉按钮"
    );
}

/// 内容提示按钮：点开主题化选择弹窗，弹窗内列出五种提示框及中文说明；
/// 点其中一项应写入对应 marker，而不是仍走原来两个独立按钮。
#[test]
fn toolbar_callout_dropdown_inserts_selected_kind() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.toolbar_tab = ToolbarTab::Insert;
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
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
    let any_text = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text() == "内容提示"
                    && t.pos.y > TOOLBOX_AREA_TOP
                    && t.pos.y < TOP_BARS_HEIGHT =>
            {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("插入页应有内容提示下拉按钮");
    let btn_rect = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                    && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5
                    && r.rect.contains(btn) =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("内容提示应有与参考图同尺寸的圆角盒");
    assert!(
        btn.y > btn_rect.top() + TOOLBOX_HEIGHT * 0.5,
        "文字应在盒子下半区，上半留给 logo 图标"
    );

    click(&ctx, &mut app, &mut frame, btn);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in [
        "插入内容提示",
        "选择提示类型",
        "实时预览",
        "提醒内容",
        "建议内容",
        "重要内容",
        "注意内容",
        "警告内容",
        "插入提示块",
    ] {
        assert!(
            any_text(&shapes, label).is_some(),
            "下拉菜单应显示「{label}」，实际文字: {:?}",
            shapes
                .iter()
                .filter_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) => Some(t.galley.text()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        );
    }

    let center_y = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<f32> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some((t.pos + t.galley.rect.center().to_vec2()).y)
            }
            _ => None,
        })
    };
    let header_y = center_y(&shapes, "选择提示类型").expect("弹窗标题");
    for label in ["提醒内容", "建议内容", "重要内容", "注意内容", "警告内容"] {
        assert!(
            center_y(&shapes, label).expect("菜单选项") > header_y,
            "「{label}」应排在弹窗标题下方"
        );
    }

    // 点击选项只是切换类型，草稿区出现该类型默认标题/正文，不会立刻插入。
    let caution = any_text(&shapes, "注意内容").expect("注意内容选项");
    click(&ctx, &mut app, &mut frame, caution);
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        app.doc.source().trim().is_empty(),
        "只选类型不该立刻写入文档，实际 {:?}",
        app.doc.source()
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        any_text(&shapes, "注意").is_some(),
        "切到注意类型后预览/标题区应显示默认短标题"
    );

    // 再点主按钮「插入提示块」：淡出 70ms 后写入 `> [!CAUTION]` + 自定义标题/正文。
    let insert = any_text(&shapes, "插入提示块").expect("主按钮");
    click(&ctx, &mut app, &mut frame, insert);
    for _ in 0..30 {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let src = app.doc.source();
    assert!(src.contains("> [!CAUTION]"), "应插入 CAUTION 标记: {src:?}");
    assert!(src.contains("> **注意**"), "应写入自定义标题: {src:?}");
    assert!(
        src.contains("在这里提醒潜在风险"),
        "应写入默认正文: {src:?}"
    );
    assert!(!app.callout_picker_open, "退场动画结束后弹窗应关闭");
    assert!(
        app.doc
            .blocks
            .last()
            .is_some_and(|b| b.source().trim().is_empty()),
        "提示块后面应补一个空段落承接光标: {src:?}"
    );
}

/// Mermaid 下拉与内容提示同款：同样的按钮盒尺寸与文字位置，菜单同为 logo 头 +
/// 下方左文字右图标；点模板仍能插入 mermaid 围栏。
#[test]
fn toolbar_mermaid_dropdown_matches_callout_style() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.toolbar_tab = ToolbarTab::Insert;
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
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
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let button = |shapes: &[egui::epaint::ClippedShape], label: &str| {
        let p = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == label
                        && t.pos.y > TOOLBOX_AREA_TOP
                        && t.pos.y < TOP_BARS_HEIGHT =>
                {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("插入页应有「{label}」下拉按钮"));
        let rect = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Rect(r)
                    if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                        && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5
                        && r.rect.contains(p) =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("下拉按钮应与工具盒同尺寸");
        (p, rect)
    };
    let (hint, hint_rect) = button(&shapes, "内容提示");
    // 「Mermaid」已迁到「图表」页，两边盒子尺寸与文字相对位置仍应一致。
    app.toolbar_tab = ToolbarTab::Charts;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (mermaid, mermaid_rect) = button(&shapes, "Mermaid");
    assert!(
        ((hint.y - hint_rect.top()) - (mermaid.y - mermaid_rect.top())).abs() < 0.5,
        "两个下拉的文字都应在下半区同一高度：{hint:?} {mermaid:?}"
    );
    assert!(
        hint.y > hint_rect.top() + TOOLBOX_HEIGHT * 0.5
            && mermaid.y > mermaid_rect.top() + TOOLBOX_HEIGHT * 0.5,
        "上半区留给 logo，文字在下半区"
    );

    click(&ctx, &mut app, &mut frame, mermaid);
    assert!(
        app.mermaid_dialog.open,
        "点击 Mermaid 按钮应打开独立的 Mermaid 工作室"
    );
    // 测试里切到嵌入窗口分支，在主 ctx 上检查工作室形状。
    app.mermaid_dialog.detached = false;
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let text_y = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<f32> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some((t.pos + t.galley.rect.center().to_vec2()).y)
            }
            _ => None,
        })
    };
    let header_y = text_y(&shapes, "Mermaid 工作室").expect("独立窗口顶部标题");
    let row_y = text_y(&shapes, "流程图").expect("工作室应有流程图卡片");
    assert!(row_y > header_y, "卡片应排在标题下方");
    for tab in [
        "分类",
        "布局",
        "插件布局",
        "网格布局",
        "Text数学公式",
        "配置",
        "主题",
        "字体",
    ] {
        assert!(text_y(&shapes, tab).is_some(), "工作室应有「{tab}」选项卡");
    }
    assert!(text_y(&shapes, "全部图表").is_some(), "工作室应有分类栏");
    assert!(text_y(&shapes, "流程与架构").is_some(), "工作室应有分组");
    assert!(
        app.mermaid_dialog
            .studio
            .build_code()
            .contains("frontmatter")
            || !app.mermaid_dialog.studio.frontmatter().is_empty()
            || app
                .mermaid_dialog
                .studio
                .build_code()
                .contains("```mermaid"),
        "应能生成 mermaid 代码"
    );

    let card = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "流程图" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("流程图卡片");
    click(&ctx, &mut app, &mut frame, card);
    assert_eq!(app.mermaid_dialog.studio.selected_id, "flowchart");
    app.mermaid_dialog.studio.plugin.hand_drawn = true;
    app.mermaid_dialog.studio.layout.direction = Some("TB".into());
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let insert = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "插入文档" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("工作室应有插入文档按钮");
    click(&ctx, &mut app, &mut frame, insert);
    assert!(
        app.doc.source().contains("```mermaid"),
        "插入文档应写入 mermaid 围栏，实际 {:?}",
        app.doc.source()
    );
    assert!(
        app.doc.source().contains("---\nconfig:\n"),
        "插入文档应保留 Studio 生成的 YAML frontmatter 配置，实际 {:?}",
        app.doc.source()
    );
    assert!(
        app.doc.source().contains("look: handDrawn") && app.doc.source().contains("flowchart TB"),
        "插入文档应包含当前配置项与方向，实际 {:?}",
        app.doc.source()
    );
    assert!(
        !app.mermaid_dialog.open,
        "插入文档后工作室窗口应关闭，回到编辑器"
    );
}

/// 「插入 → 内容提示 → 警告内容」的命令入口：写入单个警告框块，光标留在 `> ` 后可直接打字。
#[test]
fn warning_box_command_inserts_callout_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.execute(Command::WarningBox, &ctx);
    let src = app.doc.source();
    assert!(src.contains("> [!WARNING]"), "应写入警告框标记: {src:?}");
    assert!(src.ends_with("> "), "光标应落在正文行前缀之后: {src:?}");
    assert_eq!(app.editor.active, 1, "新警告框应为活动块");
    assert!(
        app.doc.blocks.iter().any(|b| matches!(
            b,
            crate::ast::Block::Div { tag, .. } if crate::ast::is_warning_callout(tag)
        )),
        "应解析成警告框 Div，而不是普通引用: {:?}",
        app.doc.blocks
    );
}

/// 插入弹窗提交后，光标应落在提示框正文末尾，紧接着打字直接写进提示框内部。
#[test]
fn callout_picker_insert_keeps_caret_inside_callout_for_typing() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.new_document();
    app.home = false;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.insert_custom_callout(crate::ast::CalloutKind::Warning, "警告标题", "提示正文");
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let callout_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| {
            matches!(
                b,
                crate::ast::Block::Div { tag, .. }
                    if crate::ast::callout_kind(tag) == Some(crate::ast::CalloutKind::Warning)
            )
        })
        .expect("应插入警告提示框");
    assert_eq!(
        app.editor.active, callout_idx,
        "插入后活动块应是提示框，而不是尾部空段落"
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("继续".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let src = app.doc.source();
    assert!(
        src.contains("> 提示正文继续"),
        "插入后直接输入应接在提示框正文末尾，实际 {src:?}"
    );
    assert!(
        src.ends_with('\n'),
        "提示框后面的留白空段落应保留，实际 {src:?}"
    );
}

/// 「插入 → 内容提示 → 建议内容」写入 `> [!TIP]`，与其他提示框共用一套引用行解析。
#[test]
fn tip_box_command_inserts_tip_callout() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.execute(Command::TipBox, &ctx);
    let src = app.doc.source();
    assert!(src.contains("> [!TIP]"), "应写入提示框标记: {src:?}");
    assert!(
        app.doc.blocks.iter().any(|b| matches!(
            b,
            crate::ast::Block::Div { tag, .. }
                if crate::ast::callout_kind(tag) == Some(crate::ast::CalloutKind::Tip)
        )),
        "应解析成提示框 Div: {:?}",
        app.doc.blocks
    );
}

/// 五种提示框命令共用同一插入口径：标记、tag、标题一一对应。
#[test]
fn all_callout_commands_insert_matching_markers() {
    use crate::ast::{CalloutKind, callout_kind};
    for (cmd, kind) in [
        (Command::NoteBox, CalloutKind::Note),
        (Command::TipBox, CalloutKind::Tip),
        (Command::ImportantBox, CalloutKind::Important),
        (Command::CautionBox, CalloutKind::Caution),
        (Command::WarningBox, CalloutKind::Warning),
    ] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.new_document();
        app.execute(cmd, &ctx);
        let src = app.doc.source();
        assert!(
            src.contains(&format!("> {}", kind.marker())),
            "{kind:?} 应写入对应标记，实际 {src:?}"
        );
        assert!(src.ends_with("> "), "光标应落在正文前缀后: {src:?}");
        assert_eq!(app.editor.active, 1, "{kind:?} 应为活动块");
        assert!(
            app.doc.blocks.iter().any(|b| matches!(
                b,
                crate::ast::Block::Div { tag, .. } if callout_kind(tag) == Some(kind)
            )),
            "{kind:?} 应解析成对应 Div: {:?}",
            app.doc.blocks
        );
    }
}

#[test]
fn mermaid_frontmatter_edit_shows_config_and_render_draws_diagram() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let src = "```mermaid\n---\nconfig:\n  layout: \"dagre\"\n  look: handDrawn\n---\nflowchart LR\n    A([开始]) --> B{是否通过}\n```\n\nparagraph";
    app.doc = Document::new(src, None);
    app.home = false;

    // 部分源码模式：点进块后编辑缓冲必须保留完整 frontmatter 配置。
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let edit_texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.pos.y > EDITOR_TOP => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    let edit_joined = edit_texts.join("\n");
    assert!(
        edit_joined.contains("layout: \"dagre\"")
            && edit_joined.contains("look: handDrawn")
            && edit_joined.contains("flowchart LR"),
        "部分源码模式应显示完整配置，实际 {edit_texts:?}"
    );

    // 渲染态：剥掉 frontmatter 后应按 flowchart 正常绘制，而不是回退成原始代码。
    app.editor.active = 1;
    app.editor.focus_req = Some(1);
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let render_texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.pos.y > EDITOR_TOP => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        !render_texts
            .iter()
            .any(|t| t.contains("layout:") || t == "---"),
        "渲染态不应回退显示配置源码: {render_texts:?}"
    );
    assert!(
        render_texts.iter().any(|t| t.contains("开始")),
        "带 frontmatter 的 Mermaid 块应正常绘制流程图: {render_texts:?}"
    );
}

/// frontmatter 里的 theme / themeVariables 要真正作用到渲染画面：
/// 暗色主题铺深色背景，primaryColor 覆盖节点填充色。
#[test]
fn mermaid_frontmatter_theme_applies_to_rendered_diagram() {
    fn collect_fills(shape: &egui::Shape, out: &mut Vec<egui::Color32>) {
        match shape {
            egui::Shape::Rect(r) => out.push(r.fill),
            egui::Shape::Vec(v) => {
                for s in v {
                    collect_fills(s, out);
                }
            }
            _ => {}
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let src = "```mermaid\n---\nconfig:\n  theme: \"dark\"\n  themeVariables:\n    primaryColor: \"#112233\"\n    background: \"#101010\"\n    primaryTextColor: \"#F1F2F3\"\n---\nflowchart LR\n    A[节点] --> B[结束]\n```\n\nparagraph";
    app.doc = Document::new(src, None);
    app.editor.active = 1;
    app.editor.focus_req = Some(1);
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut eframe::Frame::_new_kittest(), vec![]);
    }
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let mut fills = Vec::new();
    for cs in &shapes {
        collect_fills(&cs.shape, &mut fills);
    }
    let primary = egui::Color32::from_rgb(0x11, 0x22, 0x33);
    let background = egui::Color32::from_rgb(0x10, 0x10, 0x10);
    assert!(
        fills.contains(&background) || fills.contains(&primary),
        "暗色主题/自定义配色应体现在填充色中: {fills:?}"
    );
    assert!(
        fills.contains(&primary),
        "primaryColor 应作为节点填充色出现在画面中: {fills:?}"
    );
    let has_text = shapes
        .iter()
        .any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text().contains("节点")));
    assert!(has_text, "流程图正文仍应绘制");
}

/// 数学公式块渲染成代码块同款卡片：右上角悬浮「编辑 / 复制 / 删除 / 折叠 / 设置」，
/// 没有语言按钮；点「编辑」回填并打开公式工作室，确认后原地更新而不是再插入一块。
#[test]
fn math_block_overlay_edit_opens_studio_and_updates_in_place() {
    let _trace = super::harness::TRACE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("$$\nE = mc^2\n$$\n\nparagraph", None);
    app.editor.active = 1;
    app.editor.focus_req = Some(1);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let me = std::thread::current().id();
    crate::render::CODE_ACT_TRACE.lock().unwrap().clear();
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        !shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == "Plain Text")),
        "公式块不应渲染代码语言按钮"
    );
    let act = crate::render::CODE_ACT_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.2 == me)
        .map(|e| e.0)
        .expect("公式块应记录右上角悬浮操作盒");
    // 鼠标移入右上角热区，悬浮操作盒应浮现出「编辑」按钮。
    let p = act.center();
    for _ in 0..3 {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(p)],
        );
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let edit_pos = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "编辑" && t.pos.y > EDITOR_TOP => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("公式块悬浮操作盒应显示「编辑」按钮");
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
    click(&ctx, &mut app, &mut frame, edit_pos);
    assert!(app.formula_studio.is_open(), "点编辑应打开公式工作室");
    assert_eq!(
        app.formula_studio.edit_target(),
        Some(0),
        "应绑定当前公式块"
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let find = |name: &str| {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    assert!(
        find("编辑数学公式").is_some(),
        "编辑态应显示编辑数学公式标题"
    );
    let update_pos = find("更新公式").expect("编辑态主按钮应为更新公式");
    click(&ctx, &mut app, &mut frame, update_pos);
    assert!(!app.formula_studio.is_open(), "更新后应关闭工作室");
    assert_eq!(app.doc.blocks.len(), 3, "原地更新不应新增公式块");
    assert!(matches!(app.doc.blocks[0], crate::ast::Block::Math { .. }));
    assert!(
        app.doc.source().contains("E = mc^2"),
        "公式内容应保留：{:?}",
        app.doc.source()
    );
}

/// 点击数学 / 化学公式块：保持公式的完整渲染态（不摊开 `$$` 源码进入部分
/// 渲染模式），同时右上角快捷操作盒常驻显示；悬浮显示仍保持原有行为。
#[test]
fn math_block_click_stays_rendered_and_keeps_overlay_actions_visible() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("$$\nE = mc^2\n$$\n\nparagraph", None);
    app.editor.active = 1;
    app.editor.focus_req = Some(1);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app
        .editor
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 0)
        .map(|(_, r)| egui::Rect::from_min_max(egui::pos2(r.0, r.1), egui::pos2(r.2, r.3)))
        .expect("应先拿到公式块矩形");
    let p = rect.center();
    // 点击公式块正文（避开右上角操作盒）。
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    // 指针移出公式块：快捷操作盒仍应因点击选中而继续显示。
    for _ in 0..3 {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(egui::Pos2::new(4.0, 4.0))],
        );
    }
    assert_eq!(app.editor.active, 0, "点击后公式块成为活动块");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        !shapes.iter().any(|cs| matches!(
            &cs.shape,
            egui::Shape::Text(t) if t.galley.text().contains("$$") || t.galley.text().contains("E = mc^2")
        )),
        "点击公式块不应进入源码编辑态，公式源码不应被摊开显示"
    );
    let has_edit_btn = shapes.iter().any(|cs| {
        matches!(
            &cs.shape,
            egui::Shape::Text(t) if t.galley.text() == "编辑" && t.pos.y > EDITOR_TOP
        )
    });
    assert!(
        has_edit_btn,
        "点击选中公式块后，右上角快捷操作盒应保持显示（编辑按钮可见）"
    );
    assert!(
        app.doc.source().contains("E = mc^2"),
        "点击公式块不应改动公式源码：{:?}",
        app.doc.source()
    );

    // 点击其它块后取消公式块选中态，快捷操作盒不再常驻。
    let para_rect = app
        .editor
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 2)
        .map(|(_, r)| egui::Rect::from_min_max(egui::pos2(r.0, r.1), egui::pos2(r.2, r.3)))
        .expect("应拿到段落块矩形");
    let q = para_rect.center();
    for ev in [
        vec![egui::Event::PointerMoved(q)],
        vec![pointer_button(q, true)],
        vec![pointer_button(q, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    // 操作盒 0.18s 淡出动画：多跑几帧等它完全收起。
    for _ in 0..16 {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(egui::Pos2::new(4.0, 4.0))],
        );
    }
    assert_eq!(app.editor.active, 2, "点击段落后活动块应切到段落");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let edit_after = shapes.iter().any(|cs| {
        matches!(
            &cs.shape,
            egui::Shape::Text(t) if t.galley.text() == "编辑" && t.pos.y > EDITOR_TOP
        )
    });
    assert!(!edit_after, "点击其它块后公式块快捷操作盒应取消常驻");
}

/// Mermaid 块右上「编辑」打开工作室编辑态；源码可改，「保存修改」原地更新块。
#[test]
fn mermaid_block_edit_button_opens_studio_and_saves_changes() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let src = "```mermaid\n---\nconfig:\n  theme: forest\n---\nflowchart LR\n    A[旧节点] --> B[结束]\n```\n\nparagraph";
    app.doc = Document::new(src, None);
    app.editor.active = 1;
    app.editor.focus_req = Some(1);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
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
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let edit_pos = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "编辑" && t.pos.y > EDITOR_TOP => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("Mermaid 块功能栏应有「编辑」按钮");
    click(&ctx, &mut app, &mut frame, edit_pos);
    assert!(app.mermaid_dialog.open, "点击编辑应打开 Mermaid 工作室");
    assert_eq!(app.mermaid_dialog.target_block, Some(0));
    assert!(app.mermaid_dialog.studio.editing);
    assert_eq!(app.mermaid_dialog.studio.selected_id, "flowchart");
    assert_eq!(app.mermaid_dialog.studio.theme.theme, "forest");

    // 切到嵌入窗口以便在测试里检查并操作 UI。
    app.mermaid_dialog.detached = false;
    let mut shapes = Vec::new();
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let find = |shapes: &[egui::epaint::ClippedShape], label: &str| {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    assert!(
        find(&shapes, "保存修改").is_some(),
        "编辑态应显示「保存修改」"
    );
    assert!(
        find(&shapes, "编辑代码").is_some(),
        "编辑态右侧应是可编辑代码区"
    );

    // 模拟在代码框里输入：点击代码文字后输入一个字符，draft 应随之变化。
    let code_pos = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("```mermaid") => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("编辑代码区应显示当前完整代码");
    click(&ctx, &mut app, &mut frame, code_pos);
    let before = app.mermaid_dialog.studio.draft.clone();
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("X".into())],
    );
    let changed = app.mermaid_dialog.studio.draft != before;
    assert!(
        changed && app.mermaid_dialog.studio.draft.contains('X'),
        "代码框应可直接输入编辑"
    );

    // 改完整源码后点保存：对话框关闭、原块原地替换并保留 mermaid 类型。
    app.mermaid_dialog.studio.draft =
        "```mermaid\nflowchart TB\n    C[编辑后的节点] --> D[结束]\n```".to_string();
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let save_pos = find(&shapes, "保存修改").expect("保存修改按钮");
    click(&ctx, &mut app, &mut frame, save_pos);
    assert!(!app.mermaid_dialog.open, "保存后应关闭工作室窗口");
    assert_eq!(
        app.editor.active, 1,
        "保存后回到渲染态，不把原块切进源码编辑态"
    );
    let out = app.doc.source();
    assert!(out.contains("编辑后的节点"), "文档应替换为新代码: {out:?}");
    assert!(!out.contains("旧节点"), "旧内容应被替换: {out:?}");
    assert!(out.contains("```mermaid"), "块仍应是 mermaid 围栏: {out:?}");
    assert!(matches!(
        app.doc.blocks.first(),
        Some(crate::ast::Block::Diagram {
            kind: crate::ast::DiagramKind::Mermaid,
            ..
        })
    ));
}

/// 代码组编辑态里拖选一小段代码再按退格，只应删掉选中的字符，
/// 代码组围栏、标签与当前组结构必须完整保留，不能退回普通段落。
#[test]
fn deleting_partial_selection_in_code_group_keeps_group() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new(
        "开头\n\n````code-group\n```java\nint alpha = 1;\n```\n```python\nprint('hi')\n```\n````\n\n结尾",
        None,
    );
    let bi = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::CodeGroup { .. }))
        .expect("夹具应有代码组");
    app.editor.active = bi;
    app.editor.focus_req = Some(bi);
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_of_key(&shapes, "alpha", EDITOR_TOP, 0);
    let end = point_of_key(&shapes, "alpha", EDITOR_TOP, 5);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    let src_before = app.doc.source();
    assert!(
        src_before.contains("int alpha = 1;"),
        "拖选阶段不应改源码：{src_before:?}"
    );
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
    let src = app.doc.source();
    assert!(
        matches!(
            app.doc.blocks.get(bi),
            Some(crate::ast::Block::CodeGroup { .. })
        ),
        "删掉选中代码后应仍是代码组，实际 {src:?}"
    );
    assert!(src.contains("int  = 1;"), "只应删掉选中的 alpha：{src:?}");
    assert!(src.contains("print('hi')"), "另一个分组应完整保留：{src:?}");
    assert!(src.contains("````code-group"), "外层围栏应保留：{src:?}");
}

/// 公式设置浮层：编号可以自定义；输入后点击外部会把新编号写回 `\tag{...}`，
/// 渲染层按块最右侧垂直居中显示。
#[test]
fn math_formula_settings_popover_saves_custom_number() {
    let _trace = super::harness::TRACE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("$$\nE = mc^2 \\tag{7}\n$$\n\nparagraph", None);
    app.editor.active = 1;
    app.editor.focus_req = Some(1);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let me = std::thread::current().id();
    crate::render::CODE_ACT_TRACE.lock().unwrap().clear();
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let act = crate::render::CODE_ACT_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.2 == me)
        .map(|e| e.0)
        .expect("公式块应记录右上角操作盒");
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(p, true)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(p, false)]);
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };
    // 悬浮操作盒最右侧是齿轮设置按钮。
    let gear = egui::Pos2::new(act.right() - 16.0, act.center().y);
    click(&ctx, &mut app, &mut frame, gear);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let title = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "公式设置" => Some(t),
            _ => None,
        })
        .expect("应打开公式设置浮层");
    let pop_left = title.pos.x - 16.0;
    let pop_top = title.pos.y + title.galley.size().y * 0.5 - 20.0;
    assert!(
        shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == "编号内容")),
        "设置浮层应显示自定义编号输入项"
    );
    // 点击编号输入框，删除旧编号 7 后输入 2.1。
    let input_p = egui::Pos2::new(pop_left + 183.0, pop_top + 145.0);
    click(&ctx, &mut app, &mut frame, input_p);
    let key = |key: egui::Key| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![key(egui::Key::Backspace)]);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("2.1".to_string())],
    );
    // 点击浮层外部：失焦提交自定义编号并关闭浮层。
    click(
        &ctx,
        &mut app,
        &mut frame,
        egui::Pos2::new(pop_left - 12.0, pop_top + 10.0),
    );
    let src = app.doc.source();
    assert!(
        src.contains("E = mc^2 \\tag{2.1}") && !src.contains("\\tag{7}"),
        "自定义编号应写回公式源码，实际：{src:?}"
    );
}

/// 公式工作室编辑已有带编号公式：输入框回填原编号，改成自定义编号后「更新公式」
/// 应把新 `\tag{...}` 写回原块。
#[test]
fn formula_studio_saves_custom_number() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("$$\nE = mc^2 \\tag{7}\n$$\n\nparagraph", None);
    app.editor.active = 1;
    app.editor.focus_req = Some(1);
    app.formula_studio.open_edit(0, "E = mc^2 \\tag{7}");
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(p, true)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(p, false)]);
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let find_text = |shapes: &[egui::epaint::ClippedShape], name: &str| {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some((t.pos, t.galley.size())),
            _ => None,
        })
    };
    let (num_label_pos, num_label_size) =
        find_text(&shapes, "编号").expect("工作室应显示自定义「编号」输入框");
    // 「编号」标签右对齐贴在输入框左侧 8px；输入框高 28，中心 y 与标签中心一致。
    let num_left = num_label_pos.x + num_label_size.x + 8.0;
    let num_cy = num_label_pos.y + num_label_size.y * 0.5;
    let (show_label_pos, _) = find_text(&shapes, "显示编号").expect("工作室应显示编号开关标签");
    assert!(
        num_left + 74.0 + 4.0 <= show_label_pos.x,
        "编号输入框与「显示编号」标签不能重叠：input=[{num_left:.1},{:.1}] label_x={:.1}",
        num_left + 74.0,
        show_label_pos.x
    );
    click(
        &ctx,
        &mut app,
        &mut frame,
        egui::Pos2::new(num_left + 37.0, num_cy),
    );
    let key = |key: egui::Key| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![key(egui::Key::Backspace)]);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("2.2".to_string())],
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (update_pos, update_size) =
        find_text(&shapes, "更新公式").expect("编辑态应有「更新公式」按钮");
    click(&ctx, &mut app, &mut frame, update_pos + update_size * 0.5);
    assert!(
        app.doc.source().contains("E = mc^2 \\tag{2.2}") && !app.doc.source().contains("\\tag{7}"),
        "工作室应保存自定义编号，实际：{:?}",
        app.doc.source()
    );
}

/// 化学公式编辑区按 Enter 必须真正换行，而且不能穿透到后台主编辑区：
/// 之前公式弹窗没让主编辑区进入只读，回车会被后台编辑器当成拆块/换行，
/// 导致化学编辑区无法回车、主界面同时闪一下。
#[test]
fn chem_formula_editor_enter_inserts_newline_without_editing_document() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let initial = "2H2 + O2 ->[点燃] 2H2O";
    let doc_before = format!("$$\n\\ce{{{initial}}}\n$$\n\nparagraph");
    app.doc = Document::new(&doc_before, None);
    app.home = false;
    app.editor.active = 2;
    app.formula_studio
        .open_edit(0, &format!("\\ce{{{initial}}}"));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let blocks_before = app.doc.blocks.len();
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![enter]);
    let tex = app.formula_studio.chem_tex_for_test();
    assert_eq!(
        tex.matches('\n').count(),
        1,
        "化学编辑区按 Enter 应插入一个换行：{tex:?}"
    );
    assert!(tex.starts_with(initial), "换行后原反应式应保留：{tex:?}");
    assert_eq!(
        app.doc.source(),
        doc_before,
        "化学弹窗里按 Enter 不应改动后台文档"
    );
    assert_eq!(
        app.doc.blocks.len(),
        blocks_before,
        "化学弹窗里按 Enter 不应拆分后台文档的块"
    );
    assert!(
        app.formula_studio.is_open(),
        "按 Enter 后化学弹窗应保持打开"
    );
}

/// 数学公式编辑区按 Enter 必须真正换行，不能穿透改动后台主编辑区。
#[test]
fn block_formula_editor_enter_inserts_newline_without_editing_document() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let initial = "\\frac{a}{b}";
    let doc_before = format!("$$\n{initial}\n$$\n\nparagraph");
    app.doc = Document::new(&doc_before, None);
    app.home = false;
    app.editor.active = 0;
    app.formula_studio.open_edit(0, initial);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let blocks_before = app.doc.blocks.len();
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![enter]);
    let tex = app.formula_studio.block_tex_for_test();
    assert_eq!(
        tex.matches('\n').count(),
        1,
        "数学编辑区按 Enter 应插入一个换行：{tex:?}"
    );
    assert!(tex.starts_with(initial), "换行后原公式应保留：{tex:?}");
    assert_eq!(
        app.doc.source(),
        doc_before,
        "数学弹窗里按 Enter 不应改动后台文档"
    );
    assert_eq!(app.doc.blocks.len(), blocks_before);
    assert!(app.formula_studio.is_open());
}

/// 真实走工具栏打开数学公式弹窗后，编辑区按 Enter 也必须换行且不动后台文档。
#[test]
fn toolbar_math_formula_studio_enter_inserts_newline_without_editing_document() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Advanced;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "数学公式" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("高级页应有「数学公式」按钮");
    let click =
        |app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(p), pointer_button(p, true)],
            );
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            for _ in 0..3 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };
    click(&mut app, &ctx, &mut frame, btn);
    assert!(app.formula_studio.is_open());
    let doc_before = app.doc.source();
    let blocks_before = app.doc.blocks.len();
    let before = app.formula_studio.block_tex_for_test().to_string();
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![enter]);
    let tex = app.formula_studio.block_tex_for_test();
    assert_eq!(
        tex.matches('\n').count(),
        1,
        "数学编辑区按 Enter 应插入一个换行：{tex:?} (before={before:?})"
    );
    assert_eq!(
        app.doc.source(),
        doc_before,
        "数学弹窗里按 Enter 不应改动后台文档"
    );
    assert_eq!(app.doc.blocks.len(), blocks_before);
    assert!(app.formula_studio.is_open());
}

/// 点击弹窗编辑面板空白处（正文下方）后按 Enter 仍应换行：
/// 之前编辑框只有默认 4 行高，点击面板下方空白会让 TextEdit 失焦，
/// 回车便穿透回后台主编辑区。
#[test]
fn math_editor_click_blank_panel_then_enter_inserts_newline() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Advanced;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "数学公式" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("数学公式按钮");
    let click =
        |app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(p), pointer_button(p, true)],
            );
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            for _ in 0..2 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };
    click(&mut app, &ctx, &mut frame, btn);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let pane_pos = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "TeX 编辑区" => Some(t.pos),
            _ => None,
        })
        .expect("TeX 编辑区");
    // 先点右侧预览让编辑区失焦，再点编辑区正文下方的空白处。
    click(&mut app, &ctx, &mut frame, egui::pos2(900.0, 450.0));
    let blank_pt = egui::pos2(pane_pos.x + 140.0, pane_pos.y + 210.0);
    click(&mut app, &ctx, &mut frame, blank_pt);
    let doc_before = app.doc.source();
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![enter]);
    let tex = app.formula_studio.block_tex_for_test();
    assert_eq!(
        tex.matches('\n').count(),
        1,
        "点击编辑面板空白后按 Enter 仍应换行：{tex:?}"
    );
    assert_eq!(app.doc.source(), doc_before, "按 Enter 不应改动后台文档");
    assert!(app.formula_studio.is_open());
}

/// 化学公式编辑区必须支持标准文本编辑快捷键：
/// ⌘/Ctrl+C 复制、⌘/Ctrl+X 剪切、⌘/Ctrl+V 粘贴、⌘/Ctrl+A 全选（后两者含 Ctrl 习惯路径），
/// 且这些快捷键只作用于弹窗里的编辑区，不能误伤后台文档。
#[test]
fn chem_formula_editor_supports_clipboard_shortcuts() {
    use crate::app::dialogs::image_insert::set_test_clipboard_text;
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let initial = "2H2 + O2 ->[点燃] 2H2O";
    let doc_before = format!("$$\n\\ce{{{initial}}}\n$$\n\nparagraph");
    app.doc = Document::new(&doc_before, None);
    app.home = false;
    app.editor.active = 2;
    app.formula_studio
        .open_edit(0, &format!("\\ce{{{initial}}}"));
    // 等编辑区拿到焦点（open_edit 会置 editor_focus）。
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.formula_studio.chem_tex_for_test(),
        initial,
        "化学编辑区应回填原反应式"
    );

    let key = |key: egui::Key, modifiers: egui::Modifiers| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    let run = |app: &mut MarkdApp, frame: &mut eframe::Frame, ev: Vec<egui::Event>| -> String {
        let (_, copied) = run_real_frame_stable_ext(&ctx, app, frame, ev);
        copied
    };

    // 1) ⌘+A 全选 + ⌘+C 复制：剪贴板收到完整反应式。
    run(
        &mut app,
        &mut frame,
        vec![key(egui::Key::A, egui::Modifiers::COMMAND)],
    );
    let copied = run(
        &mut app,
        &mut frame,
        vec![key(egui::Key::C, egui::Modifiers::COMMAND)],
    );
    assert_eq!(copied, initial, "⌘+C 应复制选中的反应式");
    assert_eq!(
        app.formula_studio.chem_tex_for_test(),
        initial,
        "复制不应改动编辑区文本"
    );

    // 2) 剪切：macOS 用 Ctrl+X 习惯路径，其它平台用 Command/Ctrl 主修饰键。
    let alt_mods = if cfg!(target_os = "macos") {
        egui::Modifiers::CTRL
    } else {
        egui::Modifiers::COMMAND
    };
    run(
        &mut app,
        &mut frame,
        vec![key(egui::Key::A, egui::Modifiers::COMMAND)],
    );
    let copied = run(&mut app, &mut frame, vec![key(egui::Key::X, alt_mods)]);
    assert_eq!(copied, initial, "剪切应先把选中的反应式写入剪贴板");
    assert_eq!(
        app.formula_studio.chem_tex_for_test(),
        "",
        "剪切后编辑区应为空"
    );

    // 3) 粘贴（⌘+V / Ctrl+V）：剪贴板文本写回编辑区。
    set_test_clipboard_text(Some(initial.to_string()));
    run(
        &mut app,
        &mut frame,
        vec![key(egui::Key::V, egui::Modifiers::COMMAND)],
    );
    assert_eq!(
        app.formula_studio.chem_tex_for_test(),
        initial,
        "⌘+V 应把剪贴板文本粘进编辑区"
    );

    // 4) mac 上的 Ctrl+V 兜底与 ⌘+Shift+V 纯文本粘贴都要可用；粘贴插在光标处。
    set_test_clipboard_text(Some(" + H2O".to_string()));
    run(&mut app, &mut frame, vec![key(egui::Key::V, alt_mods)]);
    assert_eq!(
        app.formula_studio.chem_tex_for_test(),
        format!("{initial} + H2O"),
        "Ctrl+V 应把剪贴板文本插到光标末尾"
    );
    let shift_v = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    set_test_clipboard_text(Some("!".to_string()));
    run(&mut app, &mut frame, vec![key(egui::Key::V, shift_v)]);
    assert_eq!(
        app.formula_studio.chem_tex_for_test(),
        format!("{initial} + H2O!"),
        "⌘/Ctrl+Shift+V 应按纯文本粘贴"
    );

    // 弹窗里的复制/剪切/粘贴绝不能改动后台文档，也不能误触发代码粘贴识别卡片。
    assert_eq!(
        app.doc.source(),
        doc_before,
        "公式弹窗快捷键不应改动后台文档"
    );
    assert!(app.formula_studio.is_open(), "快捷键操作后弹窗应保持打开");
    assert!(
        app.code_guess.is_none(),
        "公式弹窗内粘贴不应触发主编辑区的代码粘贴识别"
    );
    set_test_clipboard_text(None);
}

/// 数学公式弹窗的模板条按每行 6 个公式排列：前 6 个同行，第 7 个换到第二行，
/// 第 13 个换到第三行，且每行从左到右整齐排列。
#[test]
fn block_formula_template_grid_wraps_six_per_row() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.formula_studio
        .open(crate::app::formula_studio::StudioKind::Block);
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 返回模板文字的左边缘 x 与垂直中心 y（药丸左对齐，同一列左边缘应一致）。
    let find = |name: &str| -> (f32, f32) {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some((
                    t.pos.x + t.galley.rect.left(),
                    t.pos.y + t.galley.rect.center().y,
                )),
                _ => None,
            })
            .unwrap_or_else(|| panic!("模板「{name}」应显示在弹窗里"))
    };
    // 高中默认「全部 20」：第 1 行 0..5，第 2 行 6..11，第 3 行 12..17。
    let first_row = [
        "正弦定理",
        "余弦定理",
        "二倍角公式",
        "等差数列求和",
        "等比数列求和",
        "二项式定理",
    ];
    let (first_x, row_y) = find(first_row[0]);
    let mut prev_x = f32::NEG_INFINITY;
    for name in first_row {
        let (x, y) = find(name);
        assert!(
            (y - row_y).abs() <= 1.0,
            "同一行模板的 y 应一致：{name} y={y:.1} row_y={row_y:.1}"
        );
        assert!(
            x > prev_x,
            "同一行模板应从左到右排列：{name} x={x:.1} prev={prev_x:.1}"
        );
        prev_x = x;
    }
    let (second_x, second_y) = find("换底公式");
    assert!(
        second_y > row_y + 20.0,
        "第 7 个模板应换到第二行：row1 y={row_y:.1} row2 y={second_y:.1}"
    );
    assert!(
        (second_x - first_x).abs() <= 1.0,
        "第二行第一个模板应与第一行第一列对齐：x1={first_x:.1} x2={second_x:.1}"
    );
    let (third_x, third_y) = find("余弦两角和差");
    assert!(
        third_y > second_y + 20.0,
        "第 13 个模板应换到第三行：row2 y={second_y:.1} row3 y={third_y:.1}"
    );
    assert!(
        (third_x - second_x).abs() <= 1.0,
        "第三行第一个模板应与第二行第一列对齐：x2={second_x:.1} x3={third_x:.1}"
    );
}

/// 「模板」标题去掉左侧叠层图标后，应与上方「学段 / 分类」左对齐；
/// 模板网格左缘与分类条容器左缘对齐。
#[test]
fn block_formula_template_label_and_grid_align_with_category_row() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.formula_studio
        .open(crate::app::formula_studio::StudioKind::Block);
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let text_rect = |label: &str| -> egui::Rect {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("弹窗应显示「{label}」"))
    };
    let cat_label = text_rect("分类");
    let tpl_label = text_rect("模板");
    assert!(
        (cat_label.left() - tpl_label.left()).abs() <= 0.6,
        "「模板」应与「分类」左对齐：cat.left={:.1} tpl.left={:.1}",
        cat_label.left(),
        tpl_label.left()
    );
    // 包含文字的最小圆角矩形即该文字所在胶囊 / 容器。
    let rect_containing = |pt: egui::Pos2, min_h: f32, max_h: f32| -> egui::Rect {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Rect(r)
                    if r.rect.contains(pt)
                        && r.rect.height() >= min_h
                        && r.rect.height() <= max_h =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .min_by(|a, b| (a.width() * a.height()).total_cmp(&(b.width() * b.height())))
            .expect("应找到包含文字的圆角矩形")
    };
    // 分类条外框：与「分类」标题同一水平带、高度 30 的横向圆角容器。
    let cat_group = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if (r.rect.height() - 30.0).abs() <= 0.5
                    && r.rect.width() > 100.0
                    && (r.rect.center().y - cat_label.center().y).abs() <= 12.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("应找到分类条容器");
    let first_tpl_rect = rect_containing(text_rect("正弦定理").center(), 24.0, 26.0);
    assert!(
        (cat_group.left() - first_tpl_rect.left()).abs() <= 0.8,
        "模板网格应与分类条左对齐：cat.left={:.1} tpl.left={:.1}",
        cat_group.left(),
        first_tpl_rect.left()
    );
}

/// 回归：切到「博士」学段时第一条模板是长公式，编辑区此前不折行导致
/// ScrollArea 宽度撑爆外层 Area，整个弹窗向左跳 35px、右侧凭空多出空白。
/// 切换「研究生 → 博士」后左侧编辑面板应保持完全不动，长公式在编辑区内折行。
#[test]
fn switching_to_doctoral_long_formula_keeps_modal_pane_position_stable() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.formula_studio
        .open(crate::app::formula_studio::StudioKind::Block);
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let click_stage =
        |app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame, label: &str| {
            let (shapes, _) = run_real_frame_ext(ctx, app, frame, vec![]);
            let pos = shapes
                .iter()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(t.pos + t.galley.rect.center().to_vec2())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("应显示学段「{label}」"));
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos), pointer_button(pos, true)],
            );
            run_real_frame(ctx, app, frame, vec![pointer_button(pos, false)]);
            for _ in 0..30 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };
    let editor_title_x =
        |app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame| -> f32 {
            let (shapes, _) = run_real_frame_stable_ext(ctx, app, frame, vec![]);
            shapes
                .iter()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) if t.galley.text() == "TeX 编辑区" => Some(t.pos.x),
                    _ => None,
                })
                .expect("应显示 TeX 编辑区标题")
        };
    click_stage(&mut app, &ctx, &mut frame, "研究生");
    let before_x = editor_title_x(&mut app, &ctx, &mut frame);
    click_stage(&mut app, &ctx, &mut frame, "博士");
    let after_x = editor_title_x(&mut app, &ctx, &mut frame);
    assert!(
        (before_x - after_x).abs() <= 0.6,
        "切到博士长公式后弹窗不应横向跳动：研究生 x={before_x:.1} 博士 x={after_x:.1}"
    );
}

/// 回归：数学公式编辑区长公式默认自动换行；点「自动换行」可关闭换行并切到
/// 横向滚动。两种模式下弹窗宽度都必须保持不变，不能被长行撑宽或横向跳动。
#[test]
fn formula_editor_long_line_wraps_and_can_switch_to_horizontal_scroll() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.formula_studio
        .open(crate::app::formula_studio::StudioKind::Block);
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    // 切到博士学段：默认第一条模板是较长的 aligned 公式。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let stage_pos = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "博士" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应显示博士学段");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(stage_pos),
            pointer_button(stage_pos, true),
        ],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(stage_pos, false)],
    );
    for _ in 0..30 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let editor_galley = |app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame| {
        let (shapes, _) = run_real_frame_stable_ext(ctx, app, frame, vec![]);
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text().contains("\\begin{aligned}") => {
                    Some(std::sync::Arc::clone(&t.galley))
                }
                _ => None,
            })
            .expect("应显示公式编辑区文本")
    };
    let editor_title_x =
        |app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame| -> f32 {
            let (shapes, _) = run_real_frame_stable_ext(ctx, app, frame, vec![]);
            shapes
                .iter()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) if t.galley.text() == "TeX 编辑区" => Some(t.pos.x),
                    _ => None,
                })
                .expect("应显示 TeX 编辑区标题")
        };
    assert!(
        app.formula_studio.editor_wrap_for_test(),
        "默认应开启自动换行"
    );
    let wrap_galley = editor_galley(&mut app, &ctx, &mut frame);
    assert!(
        wrap_galley.rows.len() >= 2,
        "长公式在自动换行模式下应排成多行，实际 {} 行",
        wrap_galley.rows.len()
    );
    let x_before = editor_title_x(&mut app, &ctx, &mut frame);

    // 点击「自动换行」开关：切到横向滚动模式，弹窗仍不能横向移动。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let toggle_pos = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "自动换行" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("编辑区标题栏应显示「自动换行」开关");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(toggle_pos),
            pointer_button(toggle_pos, true),
        ],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(toggle_pos, false)],
    );
    for _ in 0..6 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        !app.formula_studio.editor_wrap_for_test(),
        "点击「自动换行」后应关闭自动换行，改用横向滚动"
    );
    let unwrap_galley = editor_galley(&mut app, &ctx, &mut frame);
    assert!(
        unwrap_galley.size().x > 650.0,
        "关闭换行后长公式应保持单行超宽内容用于横向滚动，实际宽度 {:.1}",
        unwrap_galley.size().x
    );
    let x_after = editor_title_x(&mut app, &ctx, &mut frame);
    assert!(
        (x_before - x_after).abs() <= 0.6,
        "切换自动换行 / 横向滚动后弹窗不应横向跳动：before x={x_before:.1} after x={x_after:.1}"
    );
}

/// 4 行模板的学段（研究生 20 条 / 博士 19 条）下方不能预留第 5 行空白：
/// 模板区高度必须按当前分类的实际行数收紧，主体编辑 / 预览面板紧跟在其后。
#[test]
fn formula_stage_with_four_rows_has_no_reserved_blank_row() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.formula_studio
        .open(crate::app::formula_studio::StudioKind::Block);
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let click_stage =
        |app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame, label: &str| {
            let (shapes, _) = run_real_frame_ext(ctx, app, frame, vec![]);
            let pos = shapes
                .iter()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(t.pos + t.galley.rect.center().to_vec2())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("应显示学段「{label}」"));
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos), pointer_button(pos, true)],
            );
            run_real_frame(ctx, app, frame, vec![pointer_button(pos, false)]);
            for _ in 0..30 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };
    let text_y =
        |app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame, label: &str| -> f32 {
            let (shapes, _) = run_real_frame_stable_ext(ctx, app, frame, vec![]);
            shapes
                .iter()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos.y),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("应显示「{label}」"))
        };
    for stage in ["研究生", "博士"] {
        click_stage(&mut app, &ctx, &mut frame, stage);
        let tpl_y = text_y(&mut app, &ctx, &mut frame, "模板");
        let editor_y = text_y(&mut app, &ctx, &mut frame, "TeX 编辑区");
        // 模板标题中心 → 4 行模板（134）+ 10 间距 → 左侧面板标题中心（+23）≈ 151px。
        // 若仍按 5 行预留（168），该差值会多出 34px、模板下方出现整行空白。
        assert!(
            editor_y - tpl_y <= 165.0,
            "{stage} 只有 4 行模板，模板与编辑区之间不应出现预留空行：模板 y={tpl_y:.1} 编辑区 y={editor_y:.1}"
        );
    }
}

/// 化学公式实时预览必须与插入后的文档公式块使用同一主题强调色：
/// 反应箭头、条件文字和 ↑↓ 箭头不能各用一套靛蓝/青/紫。
#[test]
fn chem_studio_preview_arrows_follow_theme_accent() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.theme = Theme::get(ThemeKind::Light);
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.formula_studio
        .open_edit(0, "\\ce{CaCO3 ->[高温] CaO + CO2↑} \\tag{1}");
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let accent = app.theme.accent;
    let text_color = |needle: &str| -> Color32 {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                // 左侧编辑区源码里也有同名字符，取最右侧（实时预览）的那个校验。
                egui::Shape::Text(t)
                    if t.galley.text() == needle && t.pos.x > ctx.content_rect().center().x =>
                {
                    t.galley
                        .job
                        .sections
                        .first()
                        .map(|s| (t.pos.x, s.format.color))
                }
                _ => None,
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, c)| c)
            .unwrap_or_else(|| panic!("实时预览应渲染出「{needle}」"))
    };
    for mark in ["↑", "高", "温"] {
        assert_eq!(
            text_color(mark),
            accent,
            "实时预览「{mark}」应跟随主题强调色 {accent:?}"
        );
    }
}

/// 化学公式源码支持换行：两行反应式在实时预览里必须上下排开，不能横向拼成一行。
#[test]
fn chem_studio_preview_supports_multiline_formulas() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.theme = Theme::get(ThemeKind::Light);
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.formula_studio.open_edit(
        0,
        "\\ce{CaCO3 ->[高温] CaO + CO2↑\nCaCO3 ->[高温] CaO + CO2↑} \\tag{1}",
    );
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let center_x = ctx.content_rect().center().x;
    let mut ys: Vec<f32> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "Ca" && t.pos.x > center_x => Some(t.pos.y),
            _ => None,
        })
        .collect();
    ys.sort_by(|a, b| a.total_cmp(b));
    ys.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    assert!(
        ys.len() >= 2 && ys[1] - ys[0] > 20.0,
        "两行化学式在实时预览中应分居两行，实际 Ca 行位置：{ys:?}"
    );
}

/// 化学公式弹窗的模板条同样按每行 6 个排列：初中默认 9 个模板，
/// 前 6 个同行，第 7 个换到第二行并与第一行第一列对齐。
#[test]
fn chem_formula_template_grid_wraps_six_per_row() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.formula_studio
        .open(crate::app::formula_studio::StudioKind::Chem);
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let find = |name: &str| -> (f32, f32) {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some((
                    t.pos.x + t.galley.rect.left(),
                    t.pos.y + t.galley.rect.center().y,
                )),
                _ => None,
            })
            .unwrap_or_else(|| panic!("化学模板「{name}」应显示在弹窗里"))
    };
    let first_row = [
        "水的合成",
        "石灰石分解",
        "碳酸钠与盐酸",
        "光合作用",
        "甲烷燃烧",
        "过氧化氢分解",
    ];
    let (first_x, row_y) = find(first_row[0]);
    let mut prev_x = f32::NEG_INFINITY;
    for name in first_row {
        let (x, y) = find(name);
        assert!(
            (y - row_y).abs() <= 1.0,
            "同一行化学模板的 y 应一致：{name} y={y:.1} row_y={row_y:.1}"
        );
        assert!(
            x > prev_x,
            "同一行化学模板应从左到右排列：{name} x={x:.1} prev={prev_x:.1}"
        );
        prev_x = x;
    }
    let (second_x, second_y) = find("铁与硫酸铜");
    assert!(
        second_y > row_y + 20.0,
        "第 7 个化学模板应换到第二行：row1 y={row_y:.1} row2 y={second_y:.1}"
    );
    assert!(
        (second_x - first_x).abs() <= 1.0,
        "第二行第一个化学模板应与第一行第一列对齐：x1={first_x:.1} x2={second_x:.1}"
    );
    // 第 9 个模板也应在第二行（第二行共 3 个），不会多出第三行。
    let (_, ninth_y) = find("碳还原氧化铜");
    assert!(
        (ninth_y - second_y).abs() <= 1.0,
        "第 9 个化学模板应仍在第二行：y7={second_y:.1} y9={ninth_y:.1}"
    );
}

/// 回归：数学公式弹窗的快捷符号条横向滚动时，绘制必须被裁剪在左栏符号条内，
/// 不能溢进右侧实时预览区。
#[test]
fn formula_symbol_strip_is_clipped_inside_editor_pane() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.formula_studio
        .open(crate::app::formula_studio::StudioKind::Block);
    for _ in 0..4 {
        run_real_frame_ext_with_width(&ctx, &mut app, &mut frame, vec![], 780.0);
    }
    let (shapes, _) = run_real_frame_ext_with_width(&ctx, &mut app, &mut frame, vec![], 780.0);
    let sym_clip = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "\\frac" => Some(cs.clip_rect),
            _ => None,
        })
        .expect("快捷符号 \\frac 应显示在弹窗里");
    let preview_title_x = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "实时预览" => {
                Some(t.pos.x + t.galley.rect.left())
            }
            _ => None,
        })
        .expect("预览栏标题应显示在弹窗里");
    assert!(
        sym_clip.right() <= preview_title_x,
        "快捷符号绘制裁剪应止于左栏，不能进入预览区：clip.right={:.1} preview_x={:.1}",
        sym_clip.right(),
        preview_title_x
    );
}

/// 回归：关闭数学公式弹窗后再次打开，遮罩必须仍位于卡片下方，
/// 不能反过来把整张弹窗蒙上一层半透明背景。
#[test]
fn reopening_math_formula_studio_keeps_mask_under_card() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.formula_studio
        .open(crate::app::formula_studio::StudioKind::Block);
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    // 真实地点击遮罩空白处关闭弹窗（这会把遮罩 Area 置顶）。
    let p = egui::pos2(4.0, 4.0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p), pointer_button(p, true)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, false)]);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        !app.formula_studio.is_open(),
        "点击遮罩空白处应关闭数学公式弹窗"
    );
    app.formula_studio
        .open(crate::app::formula_studio::StudioKind::Block);
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let mask_idx = shapes
        .iter()
        .position(|cs| match &cs.shape {
            egui::Shape::Rect(r) => {
                r.rect.width() >= 1279.0
                    && r.rect.height() >= 799.0
                    && r.fill.a() > 0
                    && r.fill.a() < 255
            }
            _ => false,
        })
        .expect("弹窗遮罩应存在");
    let title_idx = shapes
        .iter()
        .position(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text() == "数学公式",
            _ => false,
        })
        .expect("数学公式标题应存在");
    assert!(
        mask_idx < title_idx,
        "遮罩应在弹窗卡片下方绘制：mask_idx={mask_idx} title_idx={title_idx}"
    );
}

/// 回归：真实走「打开化学公式 → 插入化学式关闭 → 再次点击工具栏打开」的流程，
/// 第二次打开时遮罩仍必须位于卡片下方，不能把弹窗蒙灰。
#[test]
fn reopening_chem_formula_studio_keeps_mask_under_card() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Advanced;
    let map_text = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let click =
        |app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(p), pointer_button(p, true)],
            );
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            for _ in 0..3 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let chem_btn = map_text(&shapes, "化学公式").expect("高级页应有「化学公式」按钮");
    click(&mut app, &ctx, &mut frame, chem_btn);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let insert = map_text(&shapes, "插入化学式").expect("化学弹窗应有「插入化学式」按钮");
    click(&mut app, &ctx, &mut frame, insert);
    assert!(
        !app.formula_studio.is_open(),
        "点击「插入化学式」后弹窗应关闭"
    );
    // 再次从工具栏打开化学公式弹窗。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let chem_btn = map_text(&shapes, "化学公式").expect("关闭后高级页仍有「化学公式」按钮");
    click(&mut app, &ctx, &mut frame, chem_btn);
    assert!(
        app.formula_studio.is_open(),
        "第二次点击应重新打开化学公式弹窗"
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let mask_idx = shapes
        .iter()
        .position(|cs| match &cs.shape {
            egui::Shape::Rect(r) => {
                r.rect.width() >= 1279.0
                    && r.rect.height() >= 799.0
                    && r.fill.a() > 0
                    && r.fill.a() < 255
            }
            _ => false,
        })
        .expect("第二次打开时弹窗遮罩应存在");
    let title_idx = shapes
        .iter()
        .position(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text() == "CHEMISTRY REACTION STUDIO",
            _ => false,
        })
        .expect("第二次打开时化学弹窗标题应存在");
    assert!(
        mask_idx < title_idx,
        "化学弹窗遮罩应在卡片下方绘制：mask_idx={mask_idx} title_idx={title_idx}"
    );
}

#[test]
fn formula_studio_ghost_completion_paints_accepts_with_tab_and_esc_cancels_only_ghost() {
    use crate::app::completion::{FormulaCompletionKind, FormulaGhost, token_hash};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    app.formula_studio.open_edit(0, "x^2");
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let snap = app
        .formula_studio
        .completion_snapshot()
        .expect("公式编辑框应产出续写快照");
    assert!(snap.focused, "公式编辑框应持有焦点");
    assert_eq!(
        snap.cursor,
        snap.text.chars().count(),
        "测试前提：光标应在公式文本末尾：{snap:?}"
    );
    app.completion.formula_ghost = Some(FormulaGhost {
        kind: FormulaCompletionKind::Math,
        edit_target: snap.edit_target,
        cursor: snap.cursor,
        text_hash: token_hash(&snap.text),
        text: " + y".into(),
    });
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == " + y")),
        "公式编辑框应在光标处绘制幽灵续写文字"
    );

    let tab = egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![tab]);
    assert_eq!(
        app.formula_studio.block_tex_for_test(),
        "x^2 + y",
        "Tab 应把幽灵续写插入公式文本"
    );
    assert!(app.formula_studio.is_open(), "接受续写后弹窗应保持打开");
    assert!(app.completion.formula_ghost.is_none(), "接受后幽灵应清空");

    let snap = app.formula_studio.completion_snapshot().unwrap();
    app.completion.formula_ghost = Some(FormulaGhost {
        kind: FormulaCompletionKind::Math,
        edit_target: snap.edit_target,
        cursor: snap.cursor,
        text_hash: token_hash(&snap.text),
        text: " + z".into(),
    });
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        app.completion.formula_ghost.is_some(),
        "测试前提：公式幽灵在无操作帧内保持有效"
    );
    let esc = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame(&ctx, &mut app, &mut frame, vec![esc]);
    assert!(app.completion.formula_ghost.is_none(), "Esc 应取消公式幽灵");
    assert!(
        app.formula_studio.is_open(),
        "Esc 只取消幽灵续写，不应关闭公式弹窗"
    );
    assert_eq!(app.formula_studio.block_tex_for_test(), "x^2 + y");
}
