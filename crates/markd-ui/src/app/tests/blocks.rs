use super::harness::*;
use super::*;

/// 整行（标题 / 列表 / 引用 / 段落）连续点两次加粗必须回到原文。
/// 标题和列表项的可编辑文本是剥掉行内标记的纯文本，只看缓冲区前后缀
/// 判不出「已加粗」，会连点两次都加标记或原地空转。
#[test]
fn bold_whole_line_toggles_off_for_all_text_blocks() {
    use crate::editor::wrap;
    for (src, wanted) in [
        ("普通段落文字", "**普通段落文字**"),
        ("# 标题文字", "# **标题文字**"),
        ("- 列表项文字", "- **列表项文字**"),
        ("> 引用文字", "> **引用文字**"),
        ("1. 有序列表文字", "1. **有序列表文字**"),
    ] {
        let mut doc = Document::new(src, None);
        let mut st = EditorState::default();
        wrap(&mut doc, &mut st, "**", "**", true);
        assert_eq!(doc.source(), wanted, "{src} 第一次点击应加粗");
        wrap(&mut doc, &mut st, "**", "**", true);
        assert_eq!(doc.source(), src, "{src} 第二次点击应取消加粗");
    }
}

/// 点「有序列表」「无序列表」按钮：把当前段落转成列表项、不新增块。
#[test]
fn list_buttons_convert_current_block() {
    let ctx = egui::Context::default();
    for (cmd, want_marker) in [(Command::Ordered, "1."), (Command::Bullet, "-")] {
        let mut app = test_app();
        app.doc = Document::new("列表内容", None);
        app.execute(cmd.clone(), &ctx);
        assert_eq!(app.doc.blocks.len(), 1, "不应新增块");
        assert!(
            matches!(&app.doc.blocks[0], crate::ast::Block::List { items, .. } if items.first().is_some_and(|item| item.marker == want_marker)),
            "{:?} 应转成标记 {want_marker} 的列表项: {:?}",
            &cmd,
            app.doc.blocks[0]
        );
    }
}

/// 点「任务列表」按钮：把光标所在段落转成任务项，保留文字、不新增块。
#[test]
fn task_button_converts_current_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("写文档", None);
    app.execute(Command::Task, &ctx);
    assert_eq!(app.doc.blocks.len(), 1, "不应新增块，只转换当前块");
    assert!(
        matches!(&app.doc.blocks[0], crate::ast::Block::List { items, .. } if items.first().is_some_and(|item| item.checked == Some(false))),
        "当前段应转成任务项: {:?}",
        app.doc.blocks[0]
    );
    assert_eq!(app.doc.source(), "- [ ] 写文档");
}

/// 回归：引用的连续列表在渲染态按条目拆成多个文本控件时，每条的
/// 行尾热区必须使用不同的 widget id；此前都只用块号 `idx`，一帧里多个
/// 条目撞 id 会被 egui 刷成红框与 "First/Second use of widget ID"。
#[test]
fn rendered_quote_list_items_have_no_duplicate_widget_ids() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let src =
        "> - shahahssha\n>   - 就爱看手机多久看好看就爱\n> - sajkjajks\n>   - 爱上就好\n\n末尾段落";
    app.doc = Document::new(src, None);
    app.home = false;
    assert!(
        matches!(&app.doc.blocks[0], crate::ast::Block::List { items, .. } if items.len() >= 2),
        "首块应是多条目引用列表: {:?}",
        app.doc.blocks[0]
    );
    // 让引用列表保持渲染态、末尾段落为活动块，复现「查看文章」时的渲染路径。
    app.editor.active = 1;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn clash_text(shape: &egui::Shape) -> Option<String> {
        match shape {
            egui::Shape::Text(t) if t.galley.text().contains("use of widget ID") => {
                Some(t.galley.text().to_string())
            }
            egui::Shape::Vec(v) => v.iter().find_map(clash_text),
            _ => None,
        }
    }
    let clashes: Vec<String> = shapes
        .iter()
        .filter_map(|cs| clash_text(&cs.shape))
        .collect();
    assert!(
        clashes.is_empty(),
        "引用列表的各条目不应重复使用 widget id：{clashes:?}"
    );
}

/// 行内公式必须用原生形状渲染，而不是退化成 `$x^2$` 文本。
#[test]
fn real_app_inline_math_draws_texture() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("前 $x^2 + y^2$ 后\n\n第二段", None);
    app.home = false;
    // 第一个块处于编辑态时显示源码，不会走富文本渲染；把焦点放到第二段。
    app.editor.active = 2;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn has_native_math(shape: &egui::Shape) -> bool {
        match shape {
            // 原生公式是用默认白色纹理的实心 Mesh（区别于贴图 Mesh）。
            egui::Shape::Mesh(mesh) => {
                mesh.texture_id == egui::TextureId::default() && !mesh.vertices.is_empty()
            }
            egui::Shape::Vec(shapes) => shapes.iter().any(has_native_math),
            _ => false,
        }
    }
    assert!(
        shapes.iter().any(|cs| has_native_math(&cs.shape)),
        "行内公式没有用原生形状绘制"
    );
    let text = |needle: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    assert!(text("前") && text("后"), "公式两侧的文字应正常保留");
    assert!(!text("x^2") && !text("$"), "公式源码不应作为文本出现");
}

/// 块级公式 `$$...$$` 也必须渲染成居中的 RaTeX 原生形状。
#[test]
fn real_app_display_math_draws_texture() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("$$\nE = mc^2\n$$\n\n第二段", None);
    app.home = false;
    app.editor.active = 2;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn has_native_math(shape: &egui::Shape) -> bool {
        match shape {
            egui::Shape::Mesh(mesh) => {
                mesh.texture_id == egui::TextureId::default() && !mesh.vertices.is_empty()
            }
            egui::Shape::Rect(r) => r.fill != egui::Color32::TRANSPARENT,
            egui::Shape::Vec(shapes) => shapes.iter().any(has_native_math),
            _ => false,
        }
    }
    assert!(
        shapes.iter().any(|cs| has_native_math(&cs.shape)),
        "块级公式没有用原生形状绘制"
    );
    let text = |needle: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    assert!(
        !text("E = mc^2") && !text("$$"),
        "块级公式源码不应作为文本出现"
    );
}

/// 回归：多列表格必须把所有列都排进版心，不能只显示第一列。
#[test]
fn real_app_table_shows_all_columns() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(
        "| A1 | B1 | C1 | D1 |\n| --- | --- | --- | --- |\n| A2 | B2 | C2 | D2 |",
        None,
    );
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let mut xs: Vec<f32> = ["A1", "B1", "C1", "D1"]
        .iter()
        .map(|name| {
            shapes
                .iter()
                .filter_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) if t.galley.text() == *name => Some(t.pos),
                    _ => None,
                })
                .find(|p| p.y > EDITOR_TOP)
                .unwrap_or_else(|| panic!("未渲染：{name}"))
                .x
        })
        .collect();
    xs.sort_by(f32::total_cmp);
    assert_eq!(xs.len(), 4, "四个表头都应渲染");
    for pair in xs.windows(2) {
        assert!(
            pair[1] - pair[0] < 400.0,
            "列间距过大，后面的列会被挤出屏幕：{xs:?}"
        );
    }
}

/// 回归：点表格工具条的「删除表格」必须先弹确认窗；取消不删，确认才删。
#[test]
fn table_delete_button_asks_for_confirmation() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("| 名称 | 说明 |\n| --- | --- |\n| 甲 | 乙 |", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos + egui::vec2(3.0, 5.0)),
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

    // 1) 点「删除表格」→ 弹出确认窗，表格还在。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let del = find(&shapes, "删除表格").expect("编辑态表格应有「删除表格」按钮");
    click(&ctx, &mut app, &mut frame, del);
    assert_eq!(app.table_delete_confirm, Some(0), "应进入待确认状态");
    assert!(
        matches!(app.doc.blocks[0], crate::ast::Block::Table { .. }),
        "弹窗阶段不能删除表格"
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(find(&shapes, "确定删除").is_some(), "应显示确认弹窗");

    // 2) 取消：表格保留。
    let cancel = find(&shapes, "取消").expect("确认窗应有取消按钮");
    click(&ctx, &mut app, &mut frame, cancel);
    assert_eq!(app.table_delete_confirm, None);
    assert!(
        matches!(app.doc.blocks[0], crate::ast::Block::Table { .. }),
        "取消后表格应保留"
    );

    // 3) 再次点击并确认：表格变成空段落。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let del = find(&shapes, "删除表格").expect("删除表格按钮");
    click(&ctx, &mut app, &mut frame, del);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let confirm = find(&shapes, "确定删除").expect("确认按钮");
    click(&ctx, &mut app, &mut frame, confirm);
    assert_eq!(app.table_delete_confirm, None);
    assert!(
        !matches!(app.doc.blocks[0], crate::ast::Block::Table { .. }),
        "确认后表格应被删除：{:?}",
        app.doc.blocks[0].source()
    );
}

/// 诊断：表格起拖 + L 形路径，逐帧打印锚点与选区。
#[test]
fn diag_table_lshaped_anchor() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(
        "| 甲列 | 乙列 |\n|:--|--:|\n| 一 | 二 |\n\n- [ ] 任务项内容\n- [x] 已完成项\n\n表格之后的段落。",
        None,
    );
    app.home = false;
    app.editor.active = 2;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_at(&shapes, "甲列", EDITOR_TOP, 0);
    let (_, g) = editor_galley(&shapes, "表格之后的段落", EDITOR_TOP);
    let end = point_at(
        &shapes,
        "表格之后的段落",
        EDITOR_TOP,
        g.text().chars().count(),
    );
    println!(
        "诊断 start={start:?} end={end:?} 块数={}",
        app.doc.blocks.len()
    );
    for i in 0..app.doc.blocks.len() {
        println!("  块 {i}: plain={:?}", app.doc.blocks[i].plain());
    }
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(start, true)],
    );
    println!(
        "  按下后 cross_sel={:?} press_hit={:?}",
        app.editor.cross_sel, app.editor.press_hit
    );
    let mid = egui::pos2(start.x, end.y);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(mid)],
    );
    println!(
        "  竖直到 {mid:?} 后 cross_sel={:?} press_hit={:?}",
        app.editor.cross_sel, app.editor.press_hit
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(end)],
    );
    println!("  水平到终点后 cross_sel={:?}", app.editor.cross_sel);
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(end, false)]);
    println!("  松开后 cross_sel={:?}", app.editor.cross_sel);
    println!(
        "  文本 {:?}",
        crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel)
    );
}

/// 表格单元格里点「换行」：编辑态也要真的断成两行，不能只把 <br> 当字面文本画出来。
#[test]
fn table_cell_line_break_shows_two_visual_lines() {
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
    app.doc = Document::new("| A | B |\n| --- | --- |\n| 甲乙 | 丙 |", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Insert;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let cell = body_text_center(&shapes, "甲乙").expect("应画出单元格文字");
    click(&ctx, &mut app, &mut frame, cell);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "换行").expect("应有换行盒子");
    click(&ctx, &mut app, &mut frame, p);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t.contains('\n')),
        "表格点换行后编辑态应真的断行，实际 {texts:?}"
    );
}

/// 多块文档里点段落再点换行：活动块不能被按钮点击甩走、滚动位置不能被拉回顶部。
#[test]
fn paragraph_line_break_keeps_active_block_and_scroll() {
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    let src = (0..12)
        .map(|i| format!("第 {i} 段文字，用来把文档撑长以便滚动到中段。"))
        .collect::<Vec<_>>()
        .join("\n\n");
    app.doc = Document::new(&src, None);
    app.home = false;
    app.editor.active = 6;

    // 先跑一帧让排版稳定，记录基线
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let before_active = app.editor.active;
    app.execute(Command::LineBreak, &ctx);
    assert_eq!(
        app.editor.scroll_req, None,
        "换行不能挂滚动请求（会把视口拉到活动块/顶部）"
    );
    assert!(!app.editor.scroll_top, "换行不能要求滚到顶部");
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.editor.active, before_active,
        "点换行后活动块应保持，实际从 {before_active} 变成 {}",
        app.editor.active
    );
}

/// 回归：终端聚焦时 Cmd+Q / 菜单「退出」不应关闭整个应用。
/// 用户在终端里跑 opencode 这类 TUI，想退出的只是 TUI（/quit 或 Ctrl+X Q），
/// 按 Cmd+Q 误触应用退出会丢掉工作。终端聚焦时 Quit 必须被拦截，
/// 真正退出应用走窗口红绿灯 / 标题栏关闭按钮（close_requested 路径）。
#[test]
fn quit_command_is_blocked_while_terminal_has_focus() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();

    // 打开终端并跑几帧（focus_req 会把焦点交给终端主体）。
    app.terminal.toggle();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.terminal.has_focus(), "打开终端后应自动聚焦终端");

    // 终端聚焦时执行 Quit：不应关闭应用（status 给出提示）。
    app.execute(Command::Quit, &ctx);
    assert!(
        app.status.contains("终端有焦点"),
        "终端聚焦时 Quit 应被拦截并给出提示，实际 status={:?}",
        app.status
    );

    // 让终端失焦后，Quit 恢复正常（走 close_requested 的确认框链路）。
    app.terminal.toggle(); // 收起终端
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(!app.terminal.has_focus(), "收起终端后不应再持有焦点");
}

/// 回归：编辑态代码块的语言搜索，点搜索框 / 选语言行都不能被代码编辑框抢焦点。
/// 旧实现里块内「点留白聚焦 TextEdit」的兜底只看全局 `primary_clicked` 和坐标，
/// 弹层盖在代码块上方时把弹层点击当成正文点击：焦点抢回代码框，
/// 输入的 "Python" 直接写进代码，搜索框永远搜不了（用户报的 bug）。
#[test]
fn code_lang_search_in_edit_mode_keeps_focus_in_popup() {
    let _trace = super::harness::TRACE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("```rust\nfn main() {}\n```", None);
    app.home = false;
    app.editor.active = 0; // 代码块进入编辑态，语言下拉画在功能栏里
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    // 等短代码语言按钮从右下角滑到第一行的 0.26s 动画结束，再取稳定坐标。
    for _ in 0..20 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    crate::render::CODE_LANG_TRACE.lock().unwrap().clear();
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let me = std::thread::current().id();
    let rect = crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == me)
        .map(|e| e.0)
        .expect("编辑态代码块应有语言按钮");
    // 语言按钮默认隐藏在悬浮热区里，先移入热区让它浮现，再按下 / 松开。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(rect.center())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    for ev in [
        vec![pointer_button(rect.center(), true)],
        vec![pointer_button(rect.center(), false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    // 点击在松开这一帧生效，下一帧 CODE_LANG_TRACE 才能看到浮层已打开。
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    let open = crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == me)
        .map(|e| e.1)
        .unwrap_or(false);
    assert!(open, "语言搜索浮层应打开");

    // 点弹层顶部的搜索框（hint 文字的位置就在输入框内）。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let hint = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("搜索语言") => {
                Some(t.pos + egui::vec2(3.0, 3.0))
            }
            _ => None,
        })
        .expect("弹层里应有搜索框");
    for ev in [
        vec![egui::Event::PointerMoved(hint)],
        vec![pointer_button(hint, true)],
        vec![pointer_button(hint, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    // 真实键入：旧实现这几个字会落进代码正文，搜索框仍空着。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("Python".into())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.doc.source(),
        "```rust\nfn main() {}\n```",
        "在搜索框打字不能写进代码正文"
    );
    assert!(ctx.memory(|m| m.focused()).is_some(), "搜索框应持有焦点");

    // 过滤后 A→Z 只留下命中项；取搜索框下方的 `python` 行点它。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let row = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "python" && t.pos.y > hint.y + 20.0 => {
                Some(t.pos + egui::vec2(3.0, 3.0))
            }
            _ => None,
        })
        .next()
        .expect("搜 Python 后列表里应有 python 行");
    for ev in [
        vec![egui::Event::PointerMoved(row)],
        vec![pointer_button(row, true)],
        vec![pointer_button(row, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        "```python\nfn main() {}\n```",
        "点 python 行应把围栏语言改掉，且不碰代码正文"
    );
    let still_open = crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == me)
        .map(|e| e.1)
        .unwrap_or(false);
    assert!(!still_open, "选完语言应收起浮层");
}

/// 回归：渲染态代码块打开语言下拉时，点搜索框 / 打字不能误建选区或激活代码块。
/// 渲染态的跨块拖选靠全局 `press_origin()` 锚定；弹层盖在代码上时那次按下
/// 属于弹层，旧实现会在代码里锚出零长度选区，随后打字被「跨块选区输入」
/// 分支吃掉，文字又进了代码正文。
#[test]
fn code_lang_search_in_rendered_mode_keeps_code_untouched() {
    let _trace = super::harness::TRACE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("段落\n\n```rust\nfn main() {}\n```", None);
    app.home = false;
    app.editor.active = 0; // 代码组是渲染态
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    // 等短代码语言按钮从右下角滑到第一行的 0.26s 动画结束，再取稳定坐标。
    for _ in 0..20 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    crate::render::CODE_LANG_TRACE.lock().unwrap().clear();
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let me = std::thread::current().id();
    let rect = crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == me)
        .map(|e| e.0)
        .expect("渲染态代码块应有语言按钮");
    // 语言按钮默认隐藏在悬浮热区里，先移入热区让它浮现，再按下 / 松开。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(rect.center())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    for ev in [
        vec![pointer_button(rect.center(), true)],
        vec![pointer_button(rect.center(), false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    // 点击在松开这一帧生效，下一帧 CODE_LANG_TRACE 才能看到浮层已打开。
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    let open = crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == me)
        .map(|e| e.1)
        .unwrap_or(false);
    assert!(open, "语言搜索浮层应打开");

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let hint = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("搜索语言") => {
                Some(t.pos + egui::vec2(3.0, 3.0))
            }
            _ => None,
        })
        .expect("弹层里应有搜索框");
    for ev in [
        vec![egui::Event::PointerMoved(hint)],
        vec![pointer_button(hint, true)],
        vec![pointer_button(hint, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    assert!(
        app.editor.cross_sel.is_none(),
        "点弹层搜索框不能在代码里锚出选区"
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("Python".into())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.doc.source(),
        "段落\n\n```rust\nfn main() {}\n```",
        "在搜索框打字既不能进代码正文，也不能把代码块切进编辑态"
    );
    assert_eq!(app.editor.active, 0, "代码块不应被弹层点击激活");
}

/// 拖拽表格列分隔线：真实应用帧里按住表头两列之间的分隔线往右拖，
/// 松手后应把新列宽写回源码（分隔行连字符比例变化），且表格仍可正常编辑。
#[test]
fn dragging_table_separator_in_active_table_persists_column_widths() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("| A | B |\n| :---: | :---: |\n| 1 | 2 |", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let text_center = |name: &str| -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name && t.pos.y > EDITOR_TOP => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("未找到表头文字 {name}"))
    };
    let a = text_center("A");
    let b = text_center("B");
    // 居中对齐时两列表头文字中心的中点就是列分隔线。
    let boundary = (a.x + b.x) * 0.5;
    let y = a.y;
    let start = egui::pos2(boundary, y);
    let mid = egui::pos2(boundary + 40.0, y);
    let end = egui::pos2(boundary + 80.0, y);

    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(start, true)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(mid)],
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
        vec![egui::Event::PointerMoved(end), pointer_button(end, false)],
    );
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    let weights = crate::ast::table_width_weights(&app.doc.source())
        .expect("拖拽列宽后源码分隔行应保存列宽比例");
    assert_eq!(weights.len(), 2);
    assert!(
        weights[0] > weights[1] + 60.0,
        "向右拖分隔线后第一列应更宽：{weights:?}\n{}",
        app.doc.source()
    );
    assert!(
        matches!(
            app.doc.blocks.first(),
            Some(crate::ast::Block::Table { .. })
        ),
        "拖拽列宽不应破坏表格块：{}",
        app.doc.source()
    );
}

/// 渲染态（表格未激活）也能拖列分隔线：拖拽不应误触发整块跨块选区。
#[test]
fn dragging_table_separator_in_rendered_table_updates_source_without_cross_selection() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("| A | B |\n| :---: | :---: |\n| 1 | 2 |\n\n段落", None);
    app.home = false;
    app.editor.active = 2;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let text_center = |name: &str| -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name && t.pos.y > EDITOR_TOP => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("未找到表头文字 {name}"))
    };
    let a = text_center("A");
    let b = text_center("B");
    let boundary = (a.x + b.x) * 0.5;
    let y = a.y;
    let start = egui::pos2(boundary, y);
    let mid = egui::pos2(boundary + 40.0, y);
    let end = egui::pos2(boundary + 80.0, y);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(start, true)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(mid)],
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
        vec![egui::Event::PointerMoved(end), pointer_button(end, false)],
    );
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let weights =
        crate::ast::table_width_weights(&app.doc.source()).expect("渲染态拖拽列宽也应写回源码");
    assert!(
        weights[0] > weights[1] + 60.0,
        "向右拖分隔线后第一列应更宽：{weights:?}\n{}",
        app.doc.source()
    );
    assert!(
        app.editor.cross_sel.is_none(),
        "拖列宽不应留下跨块选区：{:?}",
        app.editor.cross_sel
    );
}

/// 分割线是原子块：单击/双击只选中并高亮，不摊开 `---` 源码模式；
/// 选中后按退格直接删除整条分割线，并落到相邻块。
#[test]
fn rule_click_double_click_selects_and_backspace_deletes_without_source_mode() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("above\n\n---\n\nbelow", None);
    let rule_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Rule { .. }))
        .expect("测试文档应解析出一条分割线");
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app
        .editor
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == rule_idx)
        .map(|(_, r)| egui::Rect::from_min_max(egui::pos2(r.0, r.1), egui::pos2(r.2, r.3)))
        .expect("应记录到分割线块矩形");
    let p = rect.center();
    // 双击：按下/松开两次，验证不会进入源码编辑态。
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, rule_idx, "双击分割线后应选中该分割线块");
    assert!(
        matches!(
            app.doc.blocks.get(rule_idx),
            Some(crate::ast::Block::Rule { .. })
        ),
        "双击不应改动/替换分割线块"
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        !shapes.iter().any(|cs| matches!(
            &cs.shape,
            egui::Shape::Text(t) if t.galley.text().contains("---")
        )),
        "双击分割线不应摊开 `---` 源码"
    );
    let has_selected_band = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Rect(r) => {
            (r.rect.center() - rect.center()).length() < 1.5
                && r.corner_radius.nw == 10
                && r.fill != app.theme.bg
        }
        _ => false,
    });
    assert!(
        has_selected_band,
        "选中的分割线应画出淡主题紫圆角选中底，证明它不是源码编辑态"
    );

    // 退格删除整条分割线。
    run_real_frame_stable_ext(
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
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        !app.doc
            .blocks
            .iter()
            .any(|b| matches!(b, crate::ast::Block::Rule { .. })),
        "选中分割线后按退格应删除该块，实际源码: {:?}",
        app.doc.source()
    );
    assert!(
        !app.doc.source().contains("---"),
        "删除后不应残留分割线源码"
    );
}
