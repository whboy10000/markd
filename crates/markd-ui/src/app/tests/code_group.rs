use super::harness::*;
use super::*;

/// 回归：在引用里插入代码块后，点代码块的功能栏下方留白/分隔线也要能开始写代码。
/// 以前这类点击会被当成「点空白」，把光标甩到文档末尾，看起来像代码块不能编辑。
#[test]
fn click_quoted_code_padding_focuses_code_block() {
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
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let combo = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "纯文本" => Some(t.pos),
            _ => None,
        })
        .expect("代码块应显示语言下拉");
    // 功能栏下方 25px：面板内、代码文本行上方的留白/分隔线区域。
    let p = combo + egui::vec2(60.0, 25.0);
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

    // 点 Python 标签切换，再输入 Python 代码。
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
            _ => None,
        })
    };
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let py = find(&shapes, "python").expect("代码组应有 python 标签");
    let p = py + egui::vec2(5.0, 5.0);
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
    assert_eq!(app.editor.group_tab(1), 1, "应切到 python 标签");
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
    // 切换标签写入 Python 代码。
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
            _ => None,
        })
    };
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let py = find(&shapes, "python").expect("python 标签");
    let p = py + egui::vec2(5.0, 5.0);
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    // 等两帧让切标签后的焦点请求生效，再输入。
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.group_tab(1), 1, "应切到 python 标签");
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

    // 渲染态默认显示 Python（上次停留的标签），点 Java 切回。
    let has = |shapes: &[egui::epaint::ClippedShape], needle: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(has(&shapes, "a = 1"), "渲染态应显示 python 代码");
    let java = find(&shapes, "java").expect("java 标签");
    let p = java + egui::vec2(5.0, 5.0);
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
    assert_eq!(app.editor.group_tab(1), 0, "点标签应切到 java");
    assert_eq!(app.editor.active, 0, "点标签不应进入编辑态");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(has(&shapes, "int a = 1;"), "渲染态应显示 java 代码");
}

/// 代码组的按钮：复制只复制当前标签的代码；折叠/展开、删除（带确认）与代码块一致。
#[test]
fn code_group_copy_fold_and_delete_buttons() {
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
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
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

    // 1) 复制：编辑态点「复制」，剪贴板只拿到当前标签（java）的代码。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let copy = find(&shapes, "复制").expect("编辑态应有复制按钮");
    let p = copy + egui::vec2(5.0, 5.0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, true)]);
    let (_, copied) =
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![pointer_button(p, false)]);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(copied, "int a = 1;", "复制应只复制当前标签的代码");

    // 2) 折叠：点「折叠」后块进入折叠态，按钮变成「展开」；再点展开恢复。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let fold = find(&shapes, "折叠").expect("应有折叠按钮");
    click(&ctx, &mut app, &mut frame, fold + egui::vec2(5.0, 5.0));
    assert!(app.editor.folded.contains(&1), "折叠状态应记录在代码组上");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(find(&shapes, "已折叠").is_some() || find(&shapes, "展开").is_some());
    let unfold = find(&shapes, "展开").expect("折叠后应显示展开按钮");
    click(&ctx, &mut app, &mut frame, unfold + egui::vec2(5.0, 5.0));
    assert!(!app.editor.folded.contains(&1), "展开后应移除折叠状态");

    // 3) 删除：先取消，再确认删除。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let del = find(&shapes, "删除").expect("应有删除按钮");
    click(&ctx, &mut app, &mut frame, del + egui::vec2(5.0, 5.0));
    assert_eq!(app.code_delete_confirm, Some(1), "应弹出删除确认");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let cancel = find(&shapes, "取消").expect("确认窗应有取消");
    click(&ctx, &mut app, &mut frame, cancel + egui::vec2(3.0, 3.0));
    assert_eq!(app.code_delete_confirm, None);
    assert!(
        matches!(app.doc.blocks[1], crate::ast::Block::CodeGroup { .. }),
        "取消后代码组应保留"
    );

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let del = find(&shapes, "删除").expect("删除按钮");
    click(&ctx, &mut app, &mut frame, del + egui::vec2(5.0, 5.0));
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let confirm = find(&shapes, "确定删除").expect("确认按钮");
    click(&ctx, &mut app, &mut frame, confirm + egui::vec2(3.0, 3.0));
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

    // 从测试钩子取语言下拉按钮矩形（并行测试时只取本线程的记录）。
    crate::render::COMBO_TRACE.lock().unwrap().clear();
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let me = std::thread::current().id();
    let (rect, popup_id, ..) = *crate::render::COMBO_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.4 == me)
        .expect("渲染态代码组应有语言下拉");
    // 语言下拉有 460+ 行，靠滚动定位某一行太脆：先往搜索框塞关键词，
    // 列表只剩命中项。过滤串存在下拉自己的临时内存里，键与 language_combo 一致。
    ctx.memory_mut(|m| {
        m.data.insert_temp(
            egui::Id::unique(("code_group_lang", 1)).with("filter"),
            "flutter".to_string(),
        )
    });
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(rect.center()),
            pointer_button(rect.center(), true),
        ],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(rect.center(), false)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        egui::Popup::is_id_open(&ctx, popup_id),
        "语言下拉弹层应打开"
    );

    // 搜「flutter」后列表里只剩这一行（别名各自成项），点它就把围栏写成 ```flutter。
    // 弹层里的搜索框也渲染同样的关键词文字，列表项在它之后绘制，所以取最后一个匹配。
    let find_last = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().rev().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
            _ => None,
        })
    };
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let c = find_last(&shapes, "flutter").expect("弹层里应有 flutter 这一行");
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
                items[0].lang, "flutter",
                "java 标签应改成 flutter：{items:?}"
            );
            assert_eq!(items[1].lang, "python", "其它标签不受影响：{items:?}");
        }
        other => panic!("代码组应保留：{other:?}"),
    }
    assert!(
        app.doc.blocks[1].source().contains("```flutter"),
        "源码围栏应更新"
    );
    // flutter 是 dart 的别名写法：围栏里是 flutter，高亮仍按 dart 走
    assert_eq!(
        crate::theme::lang_family("flutter"),
        crate::theme::lang_family("dart"),
        "别名写法的高亮应与规范名等价"
    );
}

/// 代码组标签的增删：编辑态与渲染态都能「+」新增、「−」删除当前标签，
/// 至少保留一个；删减时其它标签的代码不受影响。
#[test]
fn code_group_add_and_remove_tabs() {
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

    // 工具条/标签栏也有 "+"，代码组标题栏的按钮是最靠后的那个。
    let find_last = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().rev().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
            _ => None,
        })
    };
    let find_full = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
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
    let tabs = |app: &MarkdApp| -> Vec<(String, String)> {
        match &app.doc.blocks[1] {
            crate::ast::Block::CodeGroup { items, .. } => items
                .iter()
                .map(|i| (i.lang.clone(), i.code.clone()))
                .collect(),
            other => panic!("代码组应保留：{other:?}"),
        }
    };

    // 1) 编辑态点「+」：变成三个标签，自动切到新标签并可输入。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let plus = find_last(&shapes, "+").expect("代码组应有新增标签按钮");
    click(&ctx, &mut app, &mut frame, plus + egui::vec2(5.0, 5.0));
    assert_eq!(tabs(&app).len(), 3, "应新增一个标签");
    assert_eq!(app.editor.group_tab(1), 2, "应自动切到新标签");
    assert_eq!(tabs(&app)[0].1, "int a = 1;", "原有 Java 代码不能丢");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("print(1)".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(tabs(&app)[2].1, "print(1)", "新标签可正常输入");

    // 2) 编辑态点「−」：删掉当前（第三个）标签，前两个保留。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let minus = find_full(&shapes, "−").expect("应有删除标签按钮");
    click(&ctx, &mut app, &mut frame, minus + egui::vec2(5.0, 5.0));
    let t = tabs(&app);
    assert_eq!(t.len(), 2, "应删除当前标签：{t:?}");
    assert_eq!(t[0], ("java".to_string(), "int a = 1;".to_string()));
    assert_eq!(t[1].0, "python", "其它标签保持原样：{t:?}");
    assert_eq!(app.editor.group_tab(1), 1, "删除后切到相邻标签");

    // 3) 渲染态点「+」：新增后直接进入编辑。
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
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let plus = find_last(&shapes, "+").expect("渲染态代码组应有新增按钮");
    click(&ctx, &mut app, &mut frame, plus + egui::vec2(5.0, 5.0));
    assert_eq!(tabs(&app).len(), 3, "渲染态也应能新增标签");
    assert_eq!(app.editor.active, 1, "新增后应进入编辑");
    assert_eq!(app.editor.group_tab(1), 2);

    // 4) 连续「−」到只剩一个：再点不再删除（按钮已禁用）。
    for expected in [2usize, 1] {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let minus = find_full(&shapes, "−").expect("删除标签按钮");
        click(&ctx, &mut app, &mut frame, minus + egui::vec2(5.0, 5.0));
        assert_eq!(tabs(&app).len(), expected, "应删到 {expected} 个标签");
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    if let Some(minus) = find_full(&shapes, "−") {
        click(&ctx, &mut app, &mut frame, minus + egui::vec2(5.0, 5.0));
    }
    assert_eq!(tabs(&app).len(), 1, "至少保留一个标签");
    assert_eq!(tabs(&app)[0].0, "java", "保留的应是 Java");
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

/// Mermaid 下拉：覆盖全部 23 种常用图类型，每个模板都是合法的 mermaid 围栏，
/// 且插入后能解析成单个图表块（而不是普通代码块）。
#[test]
fn mermaid_templates_cover_all_types() {
    for need in [
        "流程图",
        "时序图",
        "类图",
        "状态图",
        "ER 图",
        "甘特图",
        "饼图",
        "旅程图",
        "Git 图",
        "时间线",
        "象限图",
        "XY 图表",
        "雷达图",
        "桑基图",
        "矩形树图",
        "C4 上下文图",
        "块图",
        "需求图",
        "数据包图",
        "看板",
        "泳道图",
        "Cynefin 图",
        "铁路图",
    ] {
        assert!(
            crate::mermaid::MERMAID_TEMPLATES
                .iter()
                .any(|(l, _)| *l == need),
            "缺少图类型：{need}"
        );
    }
    for (label, tpl) in crate::mermaid::MERMAID_TEMPLATES {
        assert!(
            tpl.starts_with("```mermaid\n") && tpl.ends_with("```"),
            "{label} 模板应是闭合的 mermaid 围栏：{tpl}"
        );
        let body = tpl
            .trim_start_matches("```mermaid\n")
            .trim_end_matches("```")
            .trim();
        let first = body.lines().next().unwrap_or_default();
        assert!(
            !first.is_empty() && !first.starts_with(' '),
            "{label} 首行应是图类型：{first:?}"
        );
        let doc = Document::new(tpl, None);
        assert_eq!(
            doc.blocks.len(),
            1,
            "{label} 应解析为单块：{:?}",
            doc.blocks
        );
        assert!(
            matches!(doc.blocks[0], crate::ast::Block::Diagram { .. }),
            "{label} 应解析为图表块，实际 {:?}",
            doc.blocks[0]
        );
    }
}

/// 三种公式收进一个下拉盒：外观与内容提示同源，点各行插入对应模板。
#[test]
fn toolbar_formula_dropdown_applies_selected_template() {
    let labels = ["行内公式", "LaTeX公式块", "math代码块公式"];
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
            for _ in 0..2 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };

    // 插入页没有公式入口。
    app.toolbar_tab = ToolbarTab::Insert;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in labels.iter().chain(std::iter::once(&"公式")) {
        assert!(
            top(&shapes, label).is_none(),
            "插入页不该再有「{label}」入口"
        );
    }

    // 高级页：三个独立盒子消失，换成一个同款下拉盒。
    app.toolbar_tab = ToolbarTab::Advanced;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in labels {
        assert!(
            top(&shapes, label).is_none(),
            "「{label}」已并入公式下拉，不该再单独占一个盒子"
        );
    }
    let btn = top(&shapes, "公式").expect("高级页应有「公式」下拉按钮");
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
        .expect("公式下拉应与内容提示用同尺寸盒子");
    assert!(
        btn.y > btn_rect.top() + TOOLBOX_HEIGHT * 0.5,
        "下半区写文字，上半区留给 logo"
    );

    for (label, want) in [
        ("行内公式", "$E = mc^2$"),
        ("LaTeX公式块", "$$\nE = mc^2\n$$"),
        ("math代码块公式", "```math"),
    ] {
        app.new_document();
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let btn = top(&shapes, "公式").expect("公式下拉按钮");
        click(&mut app, &ctx, &mut frame, btn);
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        for item in labels {
            assert!(
                any_text(&shapes, item).is_some(),
                "下拉菜单应显示「{item}」"
            );
        }
        let row = any_text(&shapes, label).expect("菜单选项");
        click(&mut app, &ctx, &mut frame, row);
        assert!(
            app.doc.source().contains(want),
            "点「{label}」应插入 {want:?}，实际 {:?}",
            app.doc.source()
        );
    }
}

/// 回归：点击引用进入编辑态，左侧竖线必须停在原地——横坐标、线宽、线高
/// 三者与渲染态逐像素相同（以前编辑态按 `TextEdit` 的响应矩形画线，
/// 那个矩形比文字本身高 1px，点一下竖线就长大一截，表现为「边框动了一下」）。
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
    let bar = |app: &mut MarkdApp, frame: &mut eframe::Frame| -> (f32, f32, f32) {
        let (shapes, _) = run_real_frame_ext(&ctx, app, frame, vec![]);
        let rects: Vec<_> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) if r.fill == app.theme.accent && r.rect.width() <= 4.0 => {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        let b = rects.first().expect("引用块要画左侧竖线");
        assert_eq!(rects.len(), 1, "只该有一条竖线，实际 {rects:?}");
        (b.min.x, b.width(), b.height())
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
    assert_eq!(
        (after.1, after.2),
        (before.1, before.2),
        "点击后竖线尺寸变了（线宽/线高）：{before:?} -> {after:?}"
    );
    // 块高也必须一致，否则下方内容会整体位移。
    assert_eq!(
        app.editor.layout.raw_height(0),
        29.0,
        "编辑态引用块的排版高度要与渲染态一致"
    );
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

/// 内容提示下拉：按钮上 logo 下文字+箭头，菜单顶部 logo 区、下方五项左文字右图标；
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
        "内容提示框",
        "提醒内容",
        "建议内容",
        "重要内容",
        "注意内容",
        "警告内容",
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
    let header_y = center_y(&shapes, "内容提示框").expect("菜单顶部 logo 标题");
    for label in ["提醒内容", "建议内容", "重要内容", "注意内容", "警告内容"] {
        assert!(
            center_y(&shapes, label).expect("菜单选项") > header_y,
            "「{label}」应排在 logo 标题下方"
        );
    }

    let caution = any_text(&shapes, "注意内容").expect("注意内容选项");
    click(&ctx, &mut app, &mut frame, caution);
    assert!(
        app.doc.source().contains("> [!CAUTION]"),
        "点「注意内容」应插入对应标记，实际 {:?}",
        app.doc.source()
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
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let text_y = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<f32> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some((t.pos + t.galley.rect.center().to_vec2()).y)
            }
            _ => None,
        })
    };
    let header_y = text_y(&shapes, "Mermaid 图表").expect("Mermaid 菜单顶部 logo 标题");
    let row_y = text_y(&shapes, "饼图").expect("菜单应有模板行");
    assert!(row_y > header_y, "模板行应排在 logo 标题下方");
    let row = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "饼图" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("饼图选项");
    click(&ctx, &mut app, &mut frame, row);
    assert!(
        app.doc.source().contains("```mermaid"),
        "点模板应插入 mermaid 围栏，实际 {:?}",
        app.doc.source()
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
