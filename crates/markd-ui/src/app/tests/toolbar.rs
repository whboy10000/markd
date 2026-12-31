use super::harness::*;
use super::*;
use crate::app::dialogs::comment::CommentTarget;

/// 代码块编辑态换语言必须一次点击完成：
/// 光标在代码块内（TextEdit 持有焦点）→ 点一次语言下拉（弹层打开）→
/// 点一次语言项（语言改掉、弹层收起）。这是用户报告的「需要点两次」bug 的原始场景。
#[test]
fn real_app_code_lang_combo_one_click() {
    let _trace = super::harness::TRACE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();

    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    app.new_document();
    // 把第一块做成代码块并聚焦，让 TextEdit 持有焦点（= 光标在代码块里）
    app.doc.edit_block(0, "```rust\nfn main() {}\n```");
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let tab_key = app.tabs[app.active].uid;
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", tab_key, 0))),
        "前置条件：光标应在代码块的编辑框里"
    );

    // 从测试钩子里拿到语言下拉按钮的矩形与弹层 id。
    // 只取本测试线程写入的记录：COMBO_TRACE 是全局的，并行跑别的
    // 渲染测试时也会往里 push，取 last() 会偶尔拿到别人的矩形（偶发失败）。
    // 等短代码语言按钮从右下角滑到第一行的 0.26s 动画结束，再取稳定坐标。
    for _ in 0..20 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let me = std::thread::current().id();
    crate::render::CODE_LANG_TRACE.lock().unwrap().clear();
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    let rect = crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == me)
        .map(|e| e.0)
        .expect("代码块编辑态应渲染语言按钮");
    crate::render::CODE_LANG_TRACE.lock().unwrap().clear();

    // 语言按钮默认隐藏在悬浮热区里：先把鼠标移到按钮上让悬浮控件出现（真实用户也是先看到再点击），
    // 然后再做一次“按下 / 松开”的单击。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(rect.center())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    // 单击一次语言下拉（按下/松开分两帧），弹层必须打开
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(rect.center(), true)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(rect.center(), false)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    let open = crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == me)
        .map(|e| e.1)
        .unwrap_or(false);
    assert!(open, "一次点击后语言搜索浮层应打开");

    // 点「最近使用」里的 JavaScript 标签（默认置顶的最近语言）。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let item_pos = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "JavaScript" => {
                Some(t.pos + egui::vec2(8.0, 7.0))
            }
            _ => None,
        })
        .expect("语言浮层里应显示最近使用的 JavaScript");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(item_pos),
            pointer_button(item_pos, true),
        ],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(item_pos, false)],
    );
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    // 语言必须已改掉（rust → 其它），且一次点击就生效
    let lang = match app.doc.blocks.first() {
        Some(crate::ast::Block::Code { lang, .. }) => lang.clone(),
        other => panic!("第一块应仍是代码块，实际 {other:?}"),
    };
    assert_ne!(lang, "rust", "点一次语言项后语言应已改变");
    let still_open = crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == me)
        .map(|e| e.1)
        .unwrap_or(false);
    assert!(!still_open, "选完语言后浮层应收起");
}

/// 回归：拖选正文后按工具条上的按钮（按住、轻微移动），选区必须保持不变。
/// 以前工具条坐标会被钳进视口，点「引用」时选区终点被改到工具条正下方
/// 那一行的字符，看起来就是「选区突然变成一大片」。
#[test]
fn toolbar_press_does_not_change_selection() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字\n\n第二段文字", None);
    app.home = false;
    app.editor.active = 1;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
            _ => None,
        })
    };
    // 在第一段（渲染态）里拖选一段文字。
    let text = find(&shapes, "第一段文字").expect("第一段");
    let p1 = text + egui::vec2(2.0, 8.0);
    let p2 = text + egui::vec2(40.0, 8.0);
    for ev in [
        vec![egui::Event::PointerMoved(p1)],
        vec![pointer_button(p1, true)],
        vec![egui::Event::PointerMoved(p2)],
        vec![pointer_button(p2, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let selected = app.editor.cross_sel.expect("应当有拖选选区");
    assert!(selected.3 > selected.1, "拖选不能是空选区：{selected:?}");

    // 按在工具条「引用」按钮上并轻微移动：选区不能被改写。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let quote = find(&shapes, "引用").expect("引用按钮");
    let p = quote + egui::vec2(8.0, 5.0);
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![egui::Event::PointerMoved(p + egui::vec2(10.0, 0.0))],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.editor.cross_sel,
        Some(selected),
        "按工具条不能改变正文选区"
    );
}

/// 格式工具条总高 3.2 cm，上 0.7 cm 留白、下 2.5 cm 放按钮，中间一条横线。
#[test]
fn toolbar_is_split_by_a_divider_after_reserved_space() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);

    let toolbar = shapes
        .iter()
        .find(|cs| (cs.clip_rect.min.y - TITLEBAR_HEIGHT).abs() < 0.01)
        .expect("标题栏下方应有工具条面板");
    assert!(
        (toolbar.clip_rect.height() - TOOLBAR_HEIGHT).abs() < 0.01,
        "工具条应是 {TOOLBAR_HEIGHT} 逻辑点（约 3.2 cm），实际 {}",
        toolbar.clip_rect.height()
    );

    let divider_y = TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT;
    let divider = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::LineSegment { points, .. }
                if (points[0].y - divider_y).abs() < 3.0 && points[1].x - points[0].x > 1000.0 =>
            {
                Some(*points)
            }
            // 分隔线现在走像素对齐的实心条带（Mesh），不再用会羽化的 line_segment。
            egui::Shape::Mesh(m) => {
                let b = m.calc_bounds();
                ((b.min.y - divider_y).abs() < 3.0 && b.width() > 1000.0 && b.height() <= 2.0)
                    .then_some([b.left_top(), b.right_top()])
            }
            _ => None,
        })
        .expect("留白区与按钮区之间应有横线");
    assert!(
        divider[0].x < 1.0 && divider[1].x > 1270.0,
        "横线应横跨整条工具条，实际 {divider:?}"
    );

    let upper_labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.pos.y > TITLEBAR_HEIGHT && t.pos.y < divider_y => {
                Some(t.galley.text())
            }
            _ => None,
        })
        .collect();
    for label in ["开始", "插入", "高级", "视图", "工具", "图表", "AI"] {
        assert!(
            upper_labels.contains(&label),
            "上半区应有「{label}」选项卡，实际 {upper_labels:?}"
        );
    }
    assert!(
        upper_labels
            .iter()
            .all(|l| ["开始", "插入", "高级", "视图", "工具", "图表", "AI", "NEW"].contains(l)),
        "上半区只该有七个选项卡文字与 AI 的 NEW 徽标，实际 {upper_labels:?}"
    );

    // 「图表」选项卡紧跟在「插入」后面。
    let insert_x = upper_labels.iter().position(|l| *l == "插入").unwrap();
    let charts_x = upper_labels.iter().position(|l| *l == "图表").unwrap();
    assert_eq!(
        charts_x,
        insert_x + 1,
        "「图表」应紧跟「插入」，实际顺序 {upper_labels:?}"
    );

    // 下半区功能盒子的顶边不能贴着分隔线：中间要留出 TOOLBAR_BOX_TOP_GAP 的呼吸缝。
    let min_box_top = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                    && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5 =>
            {
                Some(r.rect.top())
            }
            _ => None,
        })
        .fold(f32::INFINITY, f32::min);
    assert!(min_box_top.is_finite(), "下半区应画出功能盒子");
    let gap = min_box_top - divider_y;
    assert!(
        (gap - TOOLBAR_BOX_TOP_GAP).abs() < 0.6,
        "功能盒子顶边距分隔线应留 {TOOLBAR_BOX_TOP_GAP}pt，实际 {gap:.2}pt"
    );
}

/// 顶部选项卡整组水平居中，不能贴左显示。
#[test]
fn toolbar_tabs_are_horizontally_centered() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);

    let center_x = |label: &str| -> f32 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == label
                        && t.pos.y > TITLEBAR_HEIGHT
                        && t.pos.y < TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT =>
                {
                    Some(t.pos.x + t.galley.size().x * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("选项卡行缺少「{label}」"))
    };
    // 首尾两个选项卡文字中心的中点应贴近窗口中线；左对齐时这个中点会明显偏左。
    let mid = (center_x("开始") + center_x("AI")) * 0.5;
    assert!(
        (mid - 640.0).abs() < 40.0,
        "选项卡整组应水平居中（中线约 640），实际中点 {mid:.1}"
    );
}

/// 下半区每个功能都是独立盒子：1.5 cm × 1.7 cm，上半图标、下半文字。
#[test]
fn toolbar_buttons_are_independent_icon_text_boxes() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let boxes: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                    && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    assert!(
        boxes.len() >= 16,
        "每个功能应占一个独立盒子，实际 {}",
        boxes.len()
    );
    // 撤销/重做已改成选项卡行左侧的纯图标，不该再出现在下方盒子里。
    assert!(
        !shapes.iter().any(|cs| matches!(&cs.shape, egui::Shape::Text(t)
            if (t.galley.text() == "撤销" || t.galley.text() == "重做") && t.pos.y > TOOLBOX_AREA_TOP)),
        "撤销/重做应只留符号并放在选项卡行最左边"
    );

    let label = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "加粗" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("盒子里应有「加粗」文字");
    let b = boxes
        .iter()
        .find(|b| b.contains(label))
        .expect("文字应落在某个盒子里");
    assert!(
        label.y > b.top() + TOOLBOX_HEIGHT * 0.5,
        "文字应在盒子下半区，实际 {label:?} vs {b:?}"
    );

    let icon = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "B" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("加粗盒子应有 B 图标");
    assert!(
        icon.y < b.top() + TOOLBOX_HEIGHT * 0.5,
        "图标应在盒子上半区，实际 {icon:?}"
    );
}

/// 列表按钮打开「列表样式」弹窗：1:1 对齐参考页的标题 / 三页签 / 5 列卡片 /
/// 底部说明与按钮；点卡片只选中，点「应用样式」才真正写入列表前缀。
#[test]
fn toolbar_list_dropdown_applies_selected_prefix() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    fn any_text(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_real_frame(ctx, app, frame, ev);
        }
        for _ in 0..30 {
            run_real_frame(ctx, app, frame, vec![]);
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in ["无序列表", "有序列表", "任务列表"] {
        assert!(
            label_pos(&shapes, label).is_none(),
            "「{label}」已并入列表下拉，不该再单独占一个盒子"
        );
    }
    assert!(
        label_pos(&shapes, "列表").is_some(),
        "开始页应有「列表」按钮"
    );

    for (label, default_card, want) in [
        ("无序列表", "圆点", "- "),
        ("有序列表", "阿拉伯数字", "1. "),
        ("任务列表", "经典勾选", "- [ ] "),
    ] {
        app.new_document();
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::Text("甲".into())],
        );
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let btn = label_pos(&shapes, "列表").expect("列表按钮");
        click(&ctx, &mut app, &mut frame, btn);
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        // 头部、页签、底部说明与按钮都是参考页文案。
        assert!(any_text(&shapes, "列表样式").is_some(), "弹窗标题");
        assert!(
            any_text(&shapes, "为无序、有序和任务列表选择更清晰的视觉样式。").is_some(),
            "弹窗副标题"
        );
        for item in ["无序列表", "有序列表", "任务列表"] {
            assert!(
                any_text(&shapes, item).is_some(),
                "样式选择器应显示「{item}」页签"
            );
        }
        assert!(
            any_text(
                &shapes,
                "应用到当前列表；未选中列表时，会在光标处创建新列表。"
            )
            .is_some(),
            "底部说明"
        );
        assert!(any_text(&shapes, "取消").is_some(), "取消按钮");
        assert!(any_text(&shapes, "应用样式").is_some(), "应用按钮");

        // 切换到目标页签；点页签不应关闭弹窗。
        let tab = any_text(&shapes, label).expect("样式分类页签");
        click(&ctx, &mut app, &mut frame, tab);
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let (section, current) = match label {
            "无序列表" => ("预设样式", "当前：圆点"),
            "有序列表" => ("编号样式", "当前：阿拉伯数字"),
            "任务列表" => ("任务列表样式", "当前：经典勾选"),
            _ => unreachable!(),
        };
        assert!(
            any_text(&shapes, section).is_some(),
            "切换「{label}」页签后应展示「{section}」分区"
        );
        assert!(any_text(&shapes, current).is_some(), "当前样式：{current}");

        // 点默认卡片只选中，不关闭也不写入文档。
        let card = any_text(&shapes, default_card).expect("默认样式卡片");
        click(&ctx, &mut app, &mut frame, card);
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        assert_eq!(
            app.doc.source(),
            "甲",
            "点卡片只选中，等待点「应用样式」才写入"
        );
        assert!(any_text(&shapes, "应用样式").is_some(), "弹窗应保持打开");
        let apply = any_text(&shapes, "应用样式").expect("应用样式按钮");
        click(&ctx, &mut app, &mut frame, apply);
        assert!(
            app.doc.source().starts_with(want),
            "点「{label}」默认样式应把当前段转成 {want} 前缀，实际 {:?}",
            app.doc.source()
        );
    }
}

/// 弹窗里非默认的样式卡片也要在点「应用样式」后落到源码。
#[test]
fn toolbar_list_picker_applies_non_default_style_cards() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    fn any_text(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_real_frame(ctx, app, frame, ev);
        }
        for _ in 0..30 {
            run_real_frame(ctx, app, frame, vec![]);
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();

    for (tab, card_name, want) in [
        ("无序列表", "方块", "-:square 甲"),
        ("无序列表", "点阵", "-:grid 甲"),
        ("有序列表", "中文数字", "1.:cn 甲"),
        ("任务列表", "方框", "- [ ]:square-outline 甲"),
        ("任务列表", "轻盈对勾", "- [ ]:check2 甲"),
    ] {
        app.new_document();
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::Text("甲".into())],
        );
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let btn = label_pos(&shapes, "列表").expect("列表按钮");
        click(&ctx, &mut app, &mut frame, btn);

        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let tab_pos = any_text(&shapes, tab).expect("列表分类页签");
        click(&ctx, &mut app, &mut frame, tab_pos);

        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let card_pos = any_text(&shapes, card_name).expect("目标样式卡片");
        click(&ctx, &mut app, &mut frame, card_pos);
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        assert_eq!(app.doc.source(), "甲", "仅选中样式时不应修改正文");
        let apply = any_text(&shapes, "应用样式").expect("应用样式按钮");
        click(&ctx, &mut app, &mut frame, apply);
        assert!(
            app.doc.source().starts_with(want),
            "「{tab} / {card_name}」应写入 {want:?}，实际 {:?}",
            app.doc.source()
        );
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        assert!(
            any_text(&shapes, "应用样式").is_none(),
            "应用后弹窗必须关闭"
        );
    }
}

/// 取消 / 点遮罩 / 点关闭都不改正文；打开弹窗时按当前列表类型与样式定位。
#[test]
fn toolbar_list_picker_cancel_and_detects_current_list() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    fn any_text(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_real_frame(ctx, app, frame, ev);
        }
        for _ in 0..30 {
            run_real_frame(ctx, app, frame, vec![]);
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("- [ ]:heart 甲", None);
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    click(
        &ctx,
        &mut app,
        &mut frame,
        label_pos(&shapes, "列表").expect("列表按钮"),
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        any_text(&shapes, "任务列表样式").is_some(),
        "当前块是任务列表时应直接选中任务页签"
    );
    assert!(
        any_text(&shapes, "当前：喜欢").is_some(),
        "当前任务列表样式是 heart，应显示「当前：喜欢」"
    );

    // 取消：关闭且不改正文。
    click(
        &ctx,
        &mut app,
        &mut frame,
        any_text(&shapes, "取消").expect("取消按钮"),
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(any_text(&shapes, "应用样式").is_none(), "取消后弹窗关闭");
    assert_eq!(app.doc.source(), "- [ ]:heart 甲");

    // 点遮罩关闭。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    click(
        &ctx,
        &mut app,
        &mut frame,
        label_pos(&shapes, "列表").expect("列表按钮"),
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(any_text(&shapes, "应用样式").is_some());
    click(&ctx, &mut app, &mut frame, egui::pos2(16.0, 16.0));
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        any_text(&shapes, "应用样式").is_none(),
        "点击遮罩后弹窗关闭"
    );
    assert_eq!(app.doc.source(), "- [ ]:heart 甲");
}

/// 正文段落与一级到六级标题已拆成七个独立盒子，不再收在「标题」下拉里。
#[test]
fn toolbar_heading_commands_are_seven_separate_boxes() {
    const WIDTH: f32 = 1800.0;

    fn paint(
        ctx: &egui::Context,
        app: &mut MarkdApp,
        frame: &mut eframe::Frame,
        events: Vec<egui::Event>,
    ) -> Vec<egui::epaint::ClippedShape> {
        run_real_frame_stable_ext_with_width(ctx, app, frame, events, WIDTH).0
    }

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            paint(ctx, app, frame, ev);
        }
        for _ in 0..2 {
            paint(ctx, app, frame, vec![]);
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();
    let shapes = paint(&ctx, &mut app, &mut frame, vec![]);

    for label in [
        "正文段落",
        "一级标题",
        "二级标题",
        "三级标题",
        "四级标题",
        "五级标题",
        "六级标题",
    ] {
        assert!(
            label_pos(&shapes, label).is_some(),
            "开始页应有独立的「{label}」盒子"
        );
    }
    assert!(
        label_pos(&shapes, "标题").is_none(),
        "不应再有汇总的「标题」下拉"
    );

    for (label, want) in [
        ("正文段落", ""),
        ("一级标题", "# "),
        ("二级标题", "## "),
        ("三级标题", "### "),
        ("四级标题", "#### "),
        ("五级标题", "##### "),
        ("六级标题", "###### "),
    ] {
        app.new_document();
        for _ in 0..3 {
            paint(&ctx, &mut app, &mut frame, vec![]);
        }
        paint(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::Text("甲".into())],
        );
        let shapes = paint(&ctx, &mut app, &mut frame, vec![]);
        let p = label_pos(&shapes, label).unwrap_or_else(|| panic!("未找到「{label}」"));
        click(&ctx, &mut app, &mut frame, p);
        if want.is_empty() {
            assert_eq!(app.doc.source(), "甲", "点「{label}」应恢复正文段落");
        } else {
            assert!(
                app.doc.source().starts_with(want),
                "点「{label}」应把当前段转成 {want} 前缀，实际 {:?}",
                app.doc.source()
            );
        }
    }
}

/// 原「插入」下拉里的各项已全部展开，且只出现在「插入」选项卡里。
#[test]
fn toolbar_insert_items_are_separate_boxes() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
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
    }

    let labels = [
        "表格",
        "分隔线",
        "内容提示",
        "脚注",
        "目录",
        "图片",
        "书签",
        "标签",
        "表情",
    ];
    let chart_labels = ["Mermaid", "架构图", "思维导图", "Git 图"];

    // 开始页不该出现这些展开项，也不该再有汇总的「插入」下拉。
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in labels {
        assert!(
            label_pos(&shapes, label).is_none(),
            "「{label}」应只放在插入选项卡里"
        );
    }
    assert!(
        label_pos(&shapes, "插入").is_none(),
        "下半区不该再有「插入」下拉按钮"
    );

    // 插入页：展开项都独立存在。
    app.toolbar_tab = ToolbarTab::Insert;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in labels {
        assert!(
            label_pos(&shapes, label).is_some(),
            "插入页应有独立的「{label}」盒子"
        );
    }
    for label in ["警告", "提示"] {
        assert!(
            label_pos(&shapes, label).is_none(),
            "「{label}」已并入内容提示下拉，不该再单独占一个盒子"
        );
    }
    for label in chart_labels {
        assert!(
            label_pos(&shapes, label).is_none(),
            "「{label}」已迁到图表选项卡，不该留在插入页"
        );
    }
    app.toolbar_tab = ToolbarTab::Charts;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in chart_labels {
        assert!(
            label_pos(&shapes, label).is_some(),
            "图表页应有独立的「{label}」盒子"
        );
    }
    for label in ["表格", "图片", "脚注"] {
        assert!(
            label_pos(&shapes, label).is_none(),
            "图表页不该出现插入页的「{label}」盒子"
        );
    }
    // 公式 / 代码两组下拉连同展开项都已迁到「代码和公式」页。
    for label in [
        "公式",
        "代码",
        "行内公式",
        "数学公式",
        "化学公式",
        "行内代码",
        "代码块",
        "代码组",
    ] {
        assert!(
            label_pos(&shapes, label).is_none(),
            "「{label}」已迁到代码和公式页，不该留在插入页"
        );
    }

    // 逐个真实点击可安全验证的命令（图片下拉会弹系统文件框，另有用例只验菜单结构）。
    for (label, expect) in [
        ("表格", None),
        ("分隔线", Some("---")),
        ("脚注", Some("[^1]:")),
        ("目录", Some("[TOC]")),
        ("书签", Some("<a id=\"markd-bookmark-1\"></a>")),
    ] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.new_document();
        if label == "目录" {
            // 参考页 toc()：至少两个一/二级标题才生成目录。
            app.doc = crate::document::Document::new("# 第一章\n\n## 第一节\n\n正文", None);
            app.on_changed();
            app.editor.active = 0;
        }
        app.toolbar_tab = ToolbarTab::Insert;
        let mut frame = eframe::Frame::_new_kittest();
        for _ in 0..3 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let p = label_pos(&shapes, label).unwrap_or_else(|| panic!("未找到「{label}」"));
        click(&ctx, &mut app, &mut frame, p);
        match expect {
            None => assert!(app.table_dialog, "点「表格」应打开表格对话框"),
            Some(s) => assert!(
                app.doc.source().contains(s),
                "点「{label}」应插入含 {s:?} 的内容，实际 {:?}",
                app.doc.source()
            ),
        }
    }

    // 架构图按钮现在只打开独立窗口外壳，不再直接往文档插模板。
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.toolbar_tab = ToolbarTab::Charts;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "架构图").unwrap_or_else(|| panic!("未找到「架构图」"));
    click(&ctx, &mut app, &mut frame, p);
    assert!(app.architecture_dialog.open, "点「架构图」应打开架构图窗口");
    assert!(app.architecture_dialog.detached, "架构图窗口应是独立窗口");
}

/// 八个功能区选项卡：开始/插入/高级/视图/工具/图表有按钮，AI 先留白；点选项卡能来回切。
#[test]
fn toolbar_tabs_switch_between_button_areas_and_blank_placeholders() {
    fn toolbox_text(shapes: &[egui::epaint::ClippedShape], label: &str) -> bool {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let y = t.pos.y + t.galley.rect.center().y;
                y > TOOLBOX_AREA_TOP && y < TOP_BARS_HEIGHT
            }
            _ => false,
        })
    }
    fn text_center(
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
                    (p.y > min_y && p.y < max_y).then_some(p)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("未找到「{label}」"))
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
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
    }
    let tab_range = (
        TITLEBAR_HEIGHT + 1.0,
        TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT,
    );
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.toolbar_tab, ToolbarTab::Start);
    assert!(text_center(&shapes, "加粗", TOOLBOX_AREA_TOP, TOP_BARS_HEIGHT).x > 0.0);

    // 原「代码和公式」选项卡已隐藏，6 个按钮并入「高级」页。
    let tab = text_center(&shapes, "高级", tab_range.0, tab_range.1);
    click(&ctx, &mut app, &mut frame, tab);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.toolbar_tab, ToolbarTab::Advanced);
    for label in ["行内代码", "代码块", "代码组", "备份恢复", "关系图", "统计"] {
        assert!(toolbox_text(&shapes, label), "高级页应有「{label}」盒子");
    }
    assert!(
        toolbox_text(&shapes, "行内公式")
            && toolbox_text(&shapes, "数学公式")
            && toolbox_text(&shapes, "化学公式"),
        "公式已拆成行内公式 / 数学公式 / 化学公式三个独立盒子"
    );
    assert!(!toolbox_text(&shapes, "代码"), "不该再有汇总的「代码」盒子");

    // 「视图」页：四个互斥视图按钮 + 全屏显示。
    let tab = text_center(&shapes, "视图", tab_range.0, tab_range.1);
    click(&ctx, &mut app, &mut frame, tab);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.toolbar_tab, ToolbarTab::View);
    for label in [
        "源码视图",
        "专注视图",
        "打字机视图",
        "阅读视图",
        "即时视图",
        "全屏显示",
    ] {
        assert!(toolbox_text(&shapes, label), "视图页应有「{label}」盒子");
    }

    let tab = text_center(&shapes, "插入", tab_range.0, tab_range.1);
    click(&ctx, &mut app, &mut frame, tab);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.toolbar_tab, ToolbarTab::Insert);
    assert!(text_center(&shapes, "图片", TOOLBOX_AREA_TOP, TOP_BARS_HEIGHT).x > 0.0);
    // 「加粗」只属于开始选项卡。
    assert!(
        !shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Text(t)
            if t.galley.text() == "加粗" && t.pos.y > TOOLBOX_AREA_TOP)),
        "插入选项卡不该出现开始选项卡的加粗"
    );

    let tab = text_center(&shapes, "开始", tab_range.0, tab_range.1);
    click(&ctx, &mut app, &mut frame, tab);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.toolbar_tab, ToolbarTab::Start);
    assert!(text_center(&shapes, "加粗", TOOLBOX_AREA_TOP, TOP_BARS_HEIGHT).x > 0.0);
    // 备份恢复 / 关系图 / 统计已迁走，开始页不再有这三个盒子。
    assert!(
        !toolbox_text(&shapes, "备份恢复")
            && !toolbox_text(&shapes, "关系图")
            && !toolbox_text(&shapes, "统计"),
        "开始页不该再有备份恢复 / 关系图 / 统计"
    );

    let tab = text_center(&shapes, "高级", tab_range.0, tab_range.1);
    click(&ctx, &mut app, &mut frame, tab);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.toolbar_tab, ToolbarTab::Advanced);
    for label in ["备份恢复", "关系图", "统计"] {
        assert!(toolbox_text(&shapes, label), "高级页应有「{label}」盒子");
    }
    assert!(!toolbox_text(&shapes, "加粗"), "高级页不该出现开始页的加粗");

    // 「图表」页：从插入页迁来的 Mermaid / 架构图 / 思维导图 / Git 图。
    let tab = text_center(&shapes, "图表", tab_range.0, tab_range.1);
    click(&ctx, &mut app, &mut frame, tab);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.toolbar_tab, ToolbarTab::Charts);
    for label in ["Mermaid", "架构图", "思维导图", "Git 图"] {
        assert!(toolbox_text(&shapes, label), "图表页应有「{label}」盒子");
    }
    for label in ["加粗", "图片", "源码视图", "备份恢复", "PDF 导出"] {
        assert!(!toolbox_text(&shapes, label), "图表页不该有「{label}」盒子");
    }
}

/// 「视图」页五个模式按钮：互斥设置源码 / 专注 / 打字机 / 阅读 / 即时渲染，
/// 点已激活的按钮保持该模式（不退回渲染）；默认是即时渲染视图。
#[test]
fn toolbar_view_buttons_select_five_exclusive_modes() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            let _ = run_real_frame_stable_ext(ctx, app, frame, ev);
        }
        let _ = run_real_frame_stable_ext(ctx, app, frame, vec![]);
    }
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::View;
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in ["源码视图", "专注视图", "打字机视图", "即时视图", "全屏显示"]
    {
        assert!(label_pos(&shapes, label).is_some(), "视图页应有「{label}」");
    }
    assert_eq!(
        app.current_view_mode(),
        ViewMode::Render,
        "首次打开默认应是即时渲染视图"
    );

    let source = label_pos(&shapes, "源码视图").unwrap();
    click(&ctx, &mut app, &mut frame, source);
    assert_eq!(app.current_view_mode(), ViewMode::Source);
    assert!(
        app.config.source_mode
            && !app.config.focus_mode
            && !app.config.typewriter
            && !app.config.reading_view
    );

    let focus = label_pos(&shapes, "专注视图").unwrap();
    click(&ctx, &mut app, &mut frame, focus);
    assert_eq!(app.current_view_mode(), ViewMode::Focus);
    assert!(
        !app.config.source_mode
            && app.config.focus_mode
            && !app.config.typewriter
            && !app.config.reading_view
    );

    let typewriter = label_pos(&shapes, "打字机视图").unwrap();
    click(&ctx, &mut app, &mut frame, typewriter);
    assert_eq!(app.current_view_mode(), ViewMode::Typewriter);
    assert!(
        !app.config.source_mode
            && !app.config.focus_mode
            && app.config.typewriter
            && !app.config.reading_view
    );

    // 再点当前已激活的视图按钮：仍停在打字机视图，不会把它关掉。
    click(&ctx, &mut app, &mut frame, typewriter);
    assert_eq!(app.current_view_mode(), ViewMode::Typewriter);
    assert!(app.config.typewriter);

    let reading = label_pos(&shapes, "阅读视图").unwrap();
    click(&ctx, &mut app, &mut frame, reading);
    assert_eq!(app.current_view_mode(), ViewMode::Reading);
    assert!(
        !app.config.source_mode
            && !app.config.focus_mode
            && !app.config.typewriter
            && app.config.reading_view
    );
    // 再点阅读视图同样保持激活，不会误退出只读。
    click(&ctx, &mut app, &mut frame, reading);
    assert_eq!(app.current_view_mode(), ViewMode::Reading);
    assert!(app.config.reading_view);

    let render = label_pos(&shapes, "即时视图").unwrap();
    click(&ctx, &mut app, &mut frame, render);
    assert_eq!(app.current_view_mode(), ViewMode::Render);
    assert!(
        !app.config.source_mode
            && !app.config.focus_mode
            && !app.config.typewriter
            && !app.config.reading_view
    );

    // 再点即时渲染视图：依然四项全关，保持默认模式。
    click(&ctx, &mut app, &mut frame, render);
    assert_eq!(app.current_view_mode(), ViewMode::Render);
}

/// 阅读视图：编辑区只读不可编辑（类型、退格、快捷键、格式命令、空白点击都不改文档），
/// 切回即时视图后立即恢复可编辑并自动聚焦编辑区。
#[test]
fn reading_view_is_readonly_and_leaving_restores_editing() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..2 {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    app.doc.edit_block(0, "正文内容");
    app.editor.active = 0;
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let before = app.doc.source();
    let blocks_before = app.doc.blocks.len();

    app.set_view_mode(ViewMode::Reading);
    assert_eq!(app.current_view_mode(), ViewMode::Reading);
    for _ in 0..3 {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.editor.read_only, "阅读视图下编辑区必须进入只读");

    // 普通输入、退格、回车都不能改文档。
    for events in [
        vec![egui::Event::Text("XYZ".into())],
        vec![egui::Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    ] {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, events);
        assert_eq!(app.doc.source(), before, "阅读视图下按键不能修改文档");
    }

    // 格式 / 插入 / 撤销命令统一被拦截（包括工具条按钮和快捷键共用的 execute）。
    for cmd in [
        Command::H1,
        Command::Bold,
        Command::Bullet,
        Command::CodeBlock,
        Command::Table,
        Command::Undo,
    ] {
        app.execute(cmd, &ctx);
        assert_eq!(app.doc.source(), before, "阅读视图下编辑命令不能修改文档");
    }

    // 点编辑区底部空白也不能插入新段落或改活动块。
    let blank = egui::pos2(420.0, 620.0);
    for ev in [
        vec![egui::Event::PointerMoved(blank)],
        vec![pointer_button(blank, true)],
        vec![pointer_button(blank, false)],
    ] {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.doc.source(), before, "阅读视图下点空白不能修改文档");
    assert_eq!(app.doc.blocks.len(), blocks_before, "空白点击不能插入新块");

    // 退出阅读视图（切回即时视图）：恢复可编辑，自动聚焦当前块，可以继续输入。
    app.set_view_mode(ViewMode::Render);
    assert_eq!(app.current_view_mode(), ViewMode::Render);
    for _ in 0..3 {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(!app.editor.read_only, "退出阅读视图后应恢复可编辑");
    let _ = run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("!".into())],
    );
    assert!(
        app.doc.source().contains('!'),
        "退出阅读视图后应能继续输入，实际 {:?}",
        app.doc.source()
    );
}

/// 「视图」页的「全屏显示」：进入后隐藏菜单栏 / 工具条 / 状态栏，只留正文和
/// 右上角「退出全屏」胶囊；按 Esc 退出全屏后外壳恢复。
#[test]
fn toolbar_fullscreen_button_hides_chrome_and_esc_restores_it() {
    fn has_text(shapes: &[egui::epaint::ClippedShape], label: &str) -> bool {
        shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == label))
    }
    fn text_pos(
        shapes: &[egui::epaint::ClippedShape],
        label: &str,
        min_y: f32,
    ) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > min_y && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("# 全屏正文\n\n正文字段", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::View;
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let full_button = text_pos(&shapes, "全屏显示", TOOLBOX_AREA_TOP).expect("视图页应有全屏显示");
    for ev in [
        vec![egui::Event::PointerMoved(full_button)],
        vec![pointer_button(full_button, true)],
        vec![pointer_button(full_button, false)],
    ] {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.fullscreen, "点全屏显示应进入全屏状态");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(has_text(&shapes, "退出全屏"), "全屏时应有右上角退出按钮");
    assert!(
        !has_text(&shapes, "开始") && !has_text(&shapes, "源码视图") && !has_text(&shapes, "加粗"),
        "全屏时应隐藏菜单栏与工具条"
    );
    assert!(!has_text(&shapes, "块 1/1"), "全屏时应隐藏底部状态栏");
    assert!(
        has_text(&shapes, "全屏正文") || has_text(&shapes, "# 全屏正文"),
        "全屏时正文必须仍然显示"
    );

    let esc = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![esc]);
    assert!(!app.fullscreen, "Esc 应退出全屏");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(!has_text(&shapes, "退出全屏"), "退出全屏后胶囊应消失");
    assert!(has_text(&shapes, "源码视图"), "退出全屏后工具条应恢复");
}

/// 「开始」选项卡的「导航窗格」盒子：点一下展开大纲侧栏，再点收起。
#[test]
fn toolbar_start_outline_box_toggles_sidebar() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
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
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.config.show_sidebar = false;
    app.config.show_outline = false;
    app.side_tab = SideTab::Files;
    let mut frame = eframe::Frame::_new_kittest();

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "导航窗格").expect("开始页应有「导航窗格」盒子");
    let paragraph = label_pos(&shapes, "正文段落").expect("开始页应有「正文段落」盒子");
    assert!(p.x < paragraph.x, "「导航窗格」盒子应排在功能栏首位");
    click(&ctx, &mut app, &mut frame, p);
    assert!(
        app.config.show_sidebar && app.side_tab == SideTab::Outline && app.config.show_outline,
        "点「导航窗格」盒子应展开大纲侧栏"
    );

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "导航窗格").expect("开始页应有「导航窗格」盒子");
    click(&ctx, &mut app, &mut frame, p);
    assert!(!app.config.show_sidebar, "再点「导航窗格」盒子应收起侧栏");
}

/// 「开始」选项卡的「折叠正文 / 展开正文」：位置在导航窗格与正文段落之间，
/// 折叠后只留标题且正文源码不变，点单个标题展开对应章节，点展开正文全部恢复。
#[test]
fn toolbar_fold_body_titles_only_and_section_expand_work() {
    use eframe::App as _;

    fn frame_at(
        ctx: &egui::Context,
        app: &mut MarkdApp,
        frame: &mut eframe::Frame,
        t: f64,
        events: Vec<egui::Event>,
    ) -> Vec<egui::epaint::ClippedShape> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 840.0),
            )),
            time: Some(t),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |root| {
            let mut root = egui::Ui::new(
                root.ctx().clone(),
                egui::Id::unique("body_fold_test_root"),
                egui::UiBuilder::new(),
            );
            app.ui(&mut root, frame);
        });
        out.textures_delta.clear();
        out.shapes
    }

    fn click_at(
        ctx: &egui::Context,
        app: &mut MarkdApp,
        frame: &mut eframe::Frame,
        t: f64,
        p: egui::Pos2,
    ) {
        frame_at(ctx, app, frame, t, vec![egui::Event::PointerMoved(p)]);
        frame_at(ctx, app, frame, t + 0.01, vec![pointer_button(p, true)]);
        frame_at(ctx, app, frame, t + 0.02, vec![pointer_button(p, false)]);
    }

    fn advance(
        ctx: &egui::Context,
        app: &mut MarkdApp,
        frame: &mut eframe::Frame,
        t0: f64,
        duration: f64,
    ) -> Vec<egui::epaint::ClippedShape> {
        let steps = 12;
        let mut shapes = Vec::new();
        for k in 1..=steps {
            shapes = frame_at(
                ctx,
                app,
                frame,
                t0 + duration * (k as f64) / (steps as f64),
                vec![],
            );
        }
        shapes
    }

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.visual_bounding_rect().center();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    fn body_text_pos(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) => {
                let r = t.visual_bounding_rect();
                (r.top() > TOP_BARS_HEIGHT + 10.0).then_some(r.center())
            }
            _ => None,
        })
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.config.show_sidebar = false;
    app.config.show_outline = false;
    let src = "# 第一章 总则\n\n第一章正文甲。\n\n## 子节说明\n\n子节正文乙。\n\n# 第二章 附录\n\n第二章正文丙。\n";
    app.doc = Document::new(src, None);
    app.editor.active = 0;
    let mut frame = eframe::Frame::_new_kittest();

    let shapes = advance(&ctx, &mut app, &mut frame, 0.0, 0.1);
    let nav = label_pos(&shapes, "导航窗格").expect("应有导航窗格");
    let fold = label_pos(&shapes, "折叠正文").expect("开始页应有「折叠正文」按钮");
    let para = label_pos(&shapes, "正文段落").expect("应有正文段落");
    assert!(
        nav.x < fold.x && fold.x < para.x,
        "顺序应为 导航窗格 → 折叠正文 → 正文段落"
    );
    assert!(
        fold.x - nav.x < 85.0 && para.x - fold.x < 85.0,
        "三个按钮应在同一胶囊组内相邻"
    );
    assert!(body_text_pos(&shapes, "第一章正文甲").is_some());

    // 点击「折叠正文」→ 变成激活态「展开正文」，非标题内容隐藏。
    click_at(&ctx, &mut app, &mut frame, 1.0, fold);
    assert!(app.editor.body_fold.titles_only, "点击后应进入折叠正文态");
    let folded_shapes = advance(&ctx, &mut app, &mut frame, 1.03, 0.8);
    assert!(
        label_pos(&folded_shapes, "展开正文").is_some(),
        "折叠态按钮文案应为「展开正文」"
    );
    assert!(label_pos(&folded_shapes, "折叠正文").is_none());
    assert!(
        body_text_pos(&folded_shapes, "第一章 总则").is_some(),
        "H1 标题应保留显示"
    );
    assert!(
        body_text_pos(&folded_shapes, "子节说明").is_some(),
        "H2 子标题也应保留显示"
    );
    assert!(body_text_pos(&folded_shapes, "第二章 附录").is_some());
    assert!(
        body_text_pos(&folded_shapes, "第一章正文甲").is_none(),
        "折叠态正文不应画出"
    );
    assert!(body_text_pos(&folded_shapes, "子节正文乙").is_none());
    assert!(body_text_pos(&folded_shapes, "第二章正文丙").is_none());
    assert_eq!(
        app.doc.source(),
        src,
        "折叠只影响视觉显示，绝不修改 Markdown 源码"
    );

    // 点击「子节说明」标题卡片：只展开该子节正文，不展开第一章正文和第二章正文。
    let h2_text = body_text_pos(&folded_shapes, "子节说明").expect("子节标题在屏上");
    // 特意点标题文字右侧的卡片留白区（正文列内、远离文字中心），验证整张卡片都可点。
    let h2_pos = egui::pos2(h2_text.x + 260.0, h2_text.y);
    click_at(&ctx, &mut app, &mut frame, 3.0, h2_pos);
    let section_open_shapes = advance(&ctx, &mut app, &mut frame, 3.03, 0.8);
    assert!(
        body_text_pos(&section_open_shapes, "子节正文乙").is_some(),
        "点击子节标题后应展开该节正文"
    );
    assert!(
        body_text_pos(&section_open_shapes, "第一章正文甲").is_none(),
        "章节外正文仍保持折叠"
    );
    assert!(body_text_pos(&section_open_shapes, "第二章正文丙").is_none());

    // 再次点击同一标题 → 收起该节。
    let h2_pos2 = body_text_pos(&section_open_shapes, "子节说明").unwrap();
    click_at(&ctx, &mut app, &mut frame, 5.0, h2_pos2);
    let section_closed_shapes = advance(&ctx, &mut app, &mut frame, 5.03, 0.8);
    assert!(
        body_text_pos(&section_closed_shapes, "子节正文乙").is_none(),
        "再点标题应收起该节"
    );

    // 点击「展开正文」→ 全部正文恢复，按钮变回「折叠正文」，源码始终未动。
    let expand_btn = label_pos(&section_closed_shapes, "展开正文").expect("展开正文按钮存在");
    click_at(&ctx, &mut app, &mut frame, 7.0, expand_btn);
    assert!(!app.editor.body_fold.titles_only);
    let expanded_shapes = advance(&ctx, &mut app, &mut frame, 7.03, 0.8);
    assert!(label_pos(&expanded_shapes, "折叠正文").is_some());
    assert!(label_pos(&expanded_shapes, "展开正文").is_none());
    assert!(body_text_pos(&expanded_shapes, "第一章正文甲").is_some());
    assert!(body_text_pos(&expanded_shapes, "子节正文乙").is_some());
    assert!(body_text_pos(&expanded_shapes, "第二章正文丙").is_some());
    assert_eq!(app.doc.source(), src);
}

/// 选项卡行最右侧的折叠按钮：点一下收起下半工具区（工具条只剩 0.7 cm），再点展开。
#[test]
fn toolbar_collapse_button_folds_tool_area() {
    fn chevron_center(shapes: &[egui::epaint::ClippedShape]) -> egui::Pos2 {
        // chevron 是选项卡行 y 范围内最右侧的短线段（选项卡下划线居中）。
        let pts: Vec<egui::Pos2> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::LineSegment { points, .. }
                    if points[0].y > TITLEBAR_HEIGHT
                        && points[1].y < TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT
                        && points[0].x > 1150.0 =>
                {
                    Some(*points)
                }
                _ => None,
            })
            .flatten()
            .collect();
        assert!(!pts.is_empty(), "选项卡行最右侧应有折叠 chevron 图标");
        let left = pts.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
        let right = pts.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
        let top = pts.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let bottom = pts.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        let center_x = (left + right) * 0.5;
        // V / ∧ 的两个端点必须同高且分居中线两侧。旧的 down 态把一端画成
        // (6, 3) 水平尾巴，端点落在中线和右边——这里直接钉住对称性。
        let at_extreme = |y: f32| {
            // 两条线段共用顶点，顶点会被收集两次；按 x 去重再看端点。
            let mut xs: Vec<f32> = pts
                .iter()
                .filter(|p| (p.y - y).abs() < 0.5)
                .map(|p| p.x)
                .collect();
            xs.sort_by(|a, b| a.total_cmp(b));
            xs.dedup_by(|a, b| (*a - *b).abs() < 0.5);
            xs
        };
        let ends = if at_extreme(top).len() == 2 {
            at_extreme(top)
        } else {
            assert_eq!(at_extreme(bottom).len(), 2, "chevron 应有两条对称斜线");
            at_extreme(bottom)
        };
        assert!(
            ends.iter().any(|x| *x < center_x) && ends.iter().any(|x| *x > center_x),
            "chevron 两端应分居中线两侧，实际 {ends:?} / center {center_x}"
        );
        egui::pos2(center_x, (top + bottom) * 0.5)
    }

    fn click_chevron(
        ctx: &egui::Context,
        app: &mut MarkdApp,
        frame: &mut eframe::Frame,
        p: egui::Pos2,
    ) {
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
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();

    // 初始展开：工具条 3.2 cm，下半区画出工具按钮。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let toolbar = shapes
        .iter()
        .find(|cs| (cs.clip_rect.min.y - TITLEBAR_HEIGHT).abs() < 0.01)
        .expect("标题栏下方应有工具条面板");
    assert!(
        (toolbar.clip_rect.height() - TOOLBAR_HEIGHT).abs() < 0.01,
        "初始应为展开的 3.2 cm，实际 {}",
        toolbar.clip_rect.height()
    );
    assert!(!app.toolbar_collapsed);
    let p = chevron_center(&shapes);

    click_chevron(&ctx, &mut app, &mut frame, p);
    assert!(app.toolbar_collapsed, "点最右侧 chevron 应折叠工具区");

    // 折叠后：工具条只剩 0.7 cm 选项卡行，下半区不再画盒子与按钮文字。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let toolbar = shapes
        .iter()
        .find(|cs| (cs.clip_rect.min.y - TITLEBAR_HEIGHT).abs() < 0.01)
        .expect("折叠后工具条面板仍在");
    assert!(
        (toolbar.clip_rect.height() - TOOLBAR_RESERVED_HEIGHT).abs() < 0.01,
        "折叠后工具条应只剩 0.7 cm，实际 {}",
        toolbar.clip_rect.height()
    );
    assert!(
        !shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Text(t)
            if t.galley.text() == "加粗" && t.pos.y > TITLEBAR_HEIGHT)),
        "折叠后不该再画工具按钮"
    );
    assert!(
        !shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Rect(r)
            if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5)),
        "折叠后不该有工具盒子"
    );

    // 再点一下（图标换成向下 chevron）展开，工具区恢复。
    let p = chevron_center(&shapes);
    click_chevron(&ctx, &mut app, &mut frame, p);
    assert!(!app.toolbar_collapsed, "再点 chevron 应展开工具区");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Text(t)
            if t.galley.text() == "加粗" && t.pos.y > TITLEBAR_HEIGHT)),
        "展开后应恢复工具按钮"
    );
}

/// 工具区折叠按钮只画 chevron，不画圆角底色——图标要融进选项卡行。
#[test]
fn toolbar_collapse_chevron_has_no_background() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();

    fn chevron_center(shapes: &[egui::epaint::ClippedShape]) -> egui::Pos2 {
        let pts: Vec<egui::Pos2> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::LineSegment { points, .. }
                    if points[0].y > TITLEBAR_HEIGHT
                        && points[1].y < TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT
                        && points[0].x > 1150.0 =>
                {
                    Some(*points)
                }
                _ => None,
            })
            .flatten()
            .collect();
        assert!(!pts.is_empty(), "选项卡行最右侧应有折叠 chevron");
        let xs: Vec<f32> = pts.iter().map(|p| p.x).collect();
        let ys: Vec<f32> = pts.iter().map(|p| p.y).collect();
        egui::pos2(
            (xs.iter().copied().fold(f32::INFINITY, f32::min)
                + xs.iter().copied().fold(f32::NEG_INFINITY, f32::max))
                * 0.5,
            (ys.iter().copied().fold(f32::INFINITY, f32::min)
                + ys.iter().copied().fold(f32::NEG_INFINITY, f32::max))
                * 0.5,
        )
    }
    fn assert_no_pad(shapes: &[egui::epaint::ClippedShape], p: egui::Pos2) {
        let pads = shapes
            .iter()
            .filter(|cs| {
                matches!(&cs.shape, egui::Shape::Rect(r)
                    if r.fill != egui::Color32::TRANSPARENT
                        && (16.0..20.0).contains(&r.rect.width())
                        && (16.0..20.0).contains(&r.rect.height())
                        && r.corner_radius.sw > 0
                        && r.rect.contains(p))
            })
            .count();
        assert_eq!(pads, 0, "折叠图标周围不该有圆角底色（{p:?}）");
    }

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = chevron_center(&shapes);
    assert_no_pad(&shapes, p);
    // 悬停态也不许冒出底板（旧实现 hover 时底色反而更深）。
    let (shapes, _) = run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p)],
    );
    assert_no_pad(&shapes, chevron_center(&shapes));
}

/// 工具盒子放得下时整组居中；21 个盒子在 1280 宽窗口放不下，改为单行横向滚动。
#[test]
fn toolbar_button_boxes_are_centered() {
    fn box_rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::Rect> {
        let rects: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Rect(r)
                    if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                        && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        assert!(!rects.is_empty(), "当前选项卡应画出工具盒子");
        rects
    }
    fn assert_bottom_gap(rects: &[egui::Rect], tab: &str) {
        let bottom = TITLEBAR_HEIGHT + TOOLBAR_HEIGHT;
        let max_bottom = rects
            .iter()
            .map(|r| r.max.y)
            .fold(f32::NEG_INFINITY, f32::max);
        let gap = bottom - max_bottom;
        assert!(
            (2.0..18.0).contains(&gap),
            "{tab} 盒子离工具条底部太远或越界：{gap:.1}pt"
        );
    }

    fn center(rects: &[egui::Rect]) -> f32 {
        let left = rects.iter().map(|r| r.left()).fold(f32::INFINITY, f32::min);
        let right = rects
            .iter()
            .map(|r| r.right())
            .fold(f32::NEG_INFINITY, f32::max);
        (left + right) * 0.5
    }

    // 1280 宽：开始页 18 个盒子（含「折叠正文」「高亮」「字体颜色」、列表下拉、大纲、AI助手）可能超出宽度；
    // 无论如何都只占一行，放不下时从左侧铺到右侧（横向滚动），放得下时整组居中。
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let rects = box_rects(&shapes);
    assert_bottom_gap(&rects, "开始页");
    assert!(
        rects.len() <= 18,
        "开始页最多 18 个盒子，实际 {}",
        rects.len()
    );
    let left = rects.iter().map(|r| r.left()).fold(f32::INFINITY, f32::min);
    let right = rects
        .iter()
        .map(|r| r.right())
        .fold(f32::NEG_INFINITY, f32::max);
    if left < 20.0 {
        assert!(
            right > 1250.0,
            "溢出时可见盒子应横向铺满视口，实际 {left}..{right}"
        );
    } else {
        assert!(
            ((left + right) * 0.5 - 640.0).abs() < 3.0,
            "放得下时应整组居中，实际 {left}..{right}"
        );
    }
    assert!(
        rects.iter().all(|r| (r.top() - rects[0].top()).abs() < 0.5),
        "下半区只够一行盒子，不能换行"
    );

    // 1800 宽：全部盒子放得下，整组应在窗口里居中。
    let ctx_wide = egui::Context::default();
    let mut app_wide = test_app();
    app_wide.home = false; // 工具条只在编辑态显示
    let mut frame_wide = eframe::Frame::_new_kittest();
    let (shapes, _) =
        run_real_frame_ext_with_width(&ctx_wide, &mut app_wide, &mut frame_wide, vec![], 1800.0);
    let rects = box_rects(&shapes);
    assert_eq!(
        rects.len(),
        18,
        "宽窗口应画出开始页全部 18 个盒子，实际 {}",
        rects.len()
    );
    let start_center = center(&rects);
    assert!(
        (start_center - 900.0).abs() < 3.0,
        "宽窗口里开始页盒子组应居中，实际中心 {start_center}"
    );

    // 插入页 18 个盒子（「块嵌入」「块引用」在超链接与锚点之间；「HTML 内嵌」已移除；「元数据」移至高级页），1280 宽下仍应居中。
    app.toolbar_tab = ToolbarTab::Insert;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let insert_rects = box_rects(&shapes);
    assert_bottom_gap(&insert_rects, "插入页");
    assert_eq!(
        insert_rects.len(),
        18,
        "插入页应有 18 个盒子，实际 {}",
        insert_rects.len()
    );
    let insert_center = center(&insert_rects);
    assert!(
        (insert_center - 640.0).abs() < 3.0,
        "插入页盒子组也应居中，实际中心 {insert_center}"
    );

    // 图表页：4 个盒子整组居中。
    app.toolbar_tab = ToolbarTab::Charts;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let charts_rects = box_rects(&shapes);
    assert_bottom_gap(&charts_rects, "图表页");
    assert_eq!(
        charts_rects.len(),
        4,
        "图表页应有 4 个盒子，实际 {}",
        charts_rects.len()
    );
    let charts_center = center(&charts_rects);
    assert!(
        (charts_center - 640.0).abs() < 3.0,
        "图表页盒子组也应居中，实际中心 {charts_center}"
    );

    // 「代码和公式」选项卡已隐藏，代码 3 个并入高级页，公式拆成 3 个独立按钮并新增公式识别，
    // 外加元数据、沙箱代码与时光机；高级页共 13 个盒子，1280 宽下应整组居中。
    app.toolbar_tab = ToolbarTab::Advanced;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let advanced_rects = box_rects(&shapes);
    assert_bottom_gap(&advanced_rects, "高级页");
    assert_eq!(
        advanced_rects.len(),
        13,
        "高级页应有 13 个盒子（代码 3 + 行内公式 + 数学公式 + 化学公式 + 公式识别 + 快照/关系图/统计 + 元数据 + 沙箱代码 + 时光机），实际 {}",
        advanced_rects.len()
    );
    let advanced_left = advanced_rects
        .iter()
        .map(|r| r.left())
        .fold(f32::INFINITY, f32::min);
    let advanced_right = advanced_rects
        .iter()
        .map(|r| r.right())
        .fold(f32::NEG_INFINITY, f32::max);
    if advanced_left < 20.0 {
        // 12 个盒子在 1280 宽下放不下时从左侧铺开、横向滚动，不应换行。
        assert!(
            advanced_right > 1250.0,
            "高级页溢出时可见盒子应横向铺满视口，实际 {advanced_left}..{advanced_right}"
        );
    } else {
        let advanced_center = center(&advanced_rects);
        assert!(
            (advanced_center - 640.0).abs() < 3.0,
            "高级页盒子组也应居中，实际中心 {advanced_center}"
        );
    }

    // 工具页：PDF 导出 + 自研PDF + Pandoc 导出 + 图片上云 + 图片瘦身 + Base64 内联 + 链接检查 + 两个比对占位 + 查找和替换 + 简繁/中英切换 + 出版排版/A4打印视图 + 文档加密，共 15 个盒子。
    app.toolbar_tab = ToolbarTab::Tools;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let tools_rects = box_rects(&shapes);
    assert_bottom_gap(&tools_rects, "工具页");
    assert_eq!(
        tools_rects.len(),
        15,
        "工具页应有 15 个盒子，实际 {}",
        tools_rects.len()
    );
    let tools_center = center(&tools_rects);
    assert!(
        (tools_center - 640.0).abs() < 3.0,
        "工具页盒子组也应居中，实际中心 {tools_center}"
    );
}

/// 备份恢复 / 关系图 / 统计已从「开始」迁到「高级」选项卡；「查找和替换」迁到「工具」。
#[test]
fn toolbar_advanced_tab_holds_snapshot_graph_and_stats() {
    // 用宽窗口，保证整组盒子都画得出来（1280 宽下开始页会横向滚动）。
    const WIDTH: f32 = 1800.0;

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    fn paint(
        ctx: &egui::Context,
        app: &mut MarkdApp,
        frame: &mut eframe::Frame,
        events: Vec<egui::Event>,
    ) -> Vec<egui::epaint::ClippedShape> {
        run_real_frame_stable_ext_with_width(ctx, app, frame, events, WIDTH).0
    }

    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            paint(ctx, app, frame, ev);
        }
        for _ in 0..2 {
            paint(ctx, app, frame, vec![]);
        }
    }

    let moved = ["备份恢复", "关系图", "统计"];

    // 开始页：三个迁移按钮与「查找和替换」都不再出现。
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();
    let shapes = paint(&ctx, &mut app, &mut frame, vec![]);
    for label in moved {
        assert!(
            label_pos(&shapes, label).is_none(),
            "「{label}」不该再留在开始页"
        );
    }
    assert!(
        label_pos(&shapes, "查找和替换").is_none(),
        "「查找和替换」已迁到工具页，不该再留在开始页"
    );

    // 高级页：三个按钮都在，且没有「查找和替换」。
    app.toolbar_tab = ToolbarTab::Advanced;
    let shapes = paint(&ctx, &mut app, &mut frame, vec![]);
    for label in moved {
        assert!(
            label_pos(&shapes, label).is_some(),
            "高级页应有独立的「{label}」盒子"
        );
    }
    assert!(
        label_pos(&shapes, "查找和替换").is_none(),
        "高级页不该有「查找和替换」"
    );

    // 工具页：迁移过来的「查找和替换」在，点它要能打开替换面板。
    app.toolbar_tab = ToolbarTab::Tools;
    let shapes = paint(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "查找和替换").expect("工具页应有「查找和替换」盒子");
    click(&ctx, &mut app, &mut frame, p);
    assert!(app.find.open, "点工具页「查找和替换」应打开查找面板");

    // 真实点一下「统计」，确认盒子仍绑定正确命令（纯 UI 状态，不写盘不起线程）。
    app.toolbar_tab = ToolbarTab::Advanced;
    let shapes = paint(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "统计").unwrap_or_else(|| panic!("未找到「统计」"));
    click(&ctx, &mut app, &mut frame, p);
    assert!(app.stats.open, "点高级页「统计」应打开写作统计面板");
}

/// 高级页「沙箱代码」/「时光机」占位入口：点击只给「正在开发中，请稍后」提示，不改文档、不开面板。
#[test]
fn toolbar_advanced_sandbox_button_shows_developing_notice() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Advanced;
    app.doc = Document::new("甲乙丙", None);
    let source_before = app.doc.source().to_string();
    let mut frame = eframe::Frame::_new_kittest();

    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "沙箱代码").expect("高级页应有「沙箱代码」盒子");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    assert_eq!(
        app.status, "正在开发中，请稍后",
        "点击沙箱代码应给出开发中提示"
    );
    assert!(app.toast.is_some(), "应弹出轻提示");
    assert_eq!(
        app.doc.source(),
        source_before,
        "沙箱代码占位按钮不该改动文档"
    );
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 0u64, 0usize))),
        "点沙箱代码后编辑区仍应持有焦点"
    );
}

/// 高级页「公式识别」入口：点击打开公式识别弹窗，不改文档，也不再弹「正在开发中」。
#[test]
fn toolbar_advanced_formula_ocr_button_opens_dialog() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Advanced;
    app.doc = Document::new("甲乙丙", None);
    let source_before = app.doc.source().to_string();
    let mut frame = eframe::Frame::_new_kittest();

    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "公式识别").expect("高级页应有「公式识别」盒子");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    assert!(app.formula_ocr.is_open(), "点击公式识别应打开公式识别弹窗");
    assert_ne!(
        app.status, "正在开发中，请稍后",
        "公式识别已接入，不应再提示开发中"
    );
    assert_eq!(
        app.doc.source(),
        source_before,
        "打开公式识别弹窗不该改动文档"
    );
}

/// 高级页「时光机」占位入口：点击只给「正在开发中，请稍后」提示，不改文档、不开面板。
#[test]
fn toolbar_advanced_time_machine_button_shows_developing_notice() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Advanced;
    app.doc = Document::new("甲乙丙", None);
    let source_before = app.doc.source().to_string();
    let mut frame = eframe::Frame::_new_kittest();

    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "时光机").expect("高级页应有「时光机」盒子");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    assert_eq!(
        app.status, "正在开发中，请稍后",
        "点击时光机应给出开发中提示"
    );
    assert!(app.toast.is_some(), "应弹出轻提示");
    assert_eq!(
        app.doc.source(),
        source_before,
        "时光机占位按钮不该改动文档"
    );
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 0u64, 0usize))),
        "点时光机后编辑区仍应持有焦点"
    );
}

/// 插入选项卡的「换行」盒子：真实点击在段落光标处插裸换行（编辑态即断行），撤销可回退；
/// 表格里点进单元格后再按，标签要写进那一格的源码。
/// 命令面板与标签口径（label / all）也在这里一起验，防止只加了按钮没登记命令。
#[test]
fn toolbar_line_break_box_inserts_tag() {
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

    // 命令登记：命令面板列得出、标签读得通
    assert!(
        Command::all().contains(&Command::LineBreak),
        "命令面板应含「换行」"
    );
    assert_eq!(Command::LineBreak.label(), "换行");

    // 段落：先点进文字左缘把光标落到段首，再按「换行」
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Insert;
    app.editor.active = 0;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let body = body_text_center(&shapes, "第一段文字").expect("编辑态应画出整段源码");
    // 点正文中心偏左 10px：落点必须严格在段中而不是段尾，否则「插到光标处」和
    // 「追加到末尾」这两种实现分不出来。注意不能再往左，行号栏以右才算正文，
    // 落在栏上会被判成点空白、光标直接跳到段尾。
    click(&ctx, &mut app, &mut frame, body - egui::vec2(10.0, 0.0));
    let caret = app.editor.last_cursor;
    assert!(
        (1..4).contains(&caret),
        "点段落前半应把光标落在段中，实际 {caret}"
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    // 图标名写错会掉进 toolbar_icon 的兜底分支，画出一个「?」——这里顺手把
    // 插入页整排盒子的图标名一起验掉，不只验「换行」这一个。
    let fallback_icons: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "?" => {
                let c = t.pos + t.galley.rect.center().to_vec2();
                (c.y > TOOLBOX_AREA_TOP && c.y < TOP_BARS_HEIGHT).then_some(c.to_string())
            }
            _ => None,
        })
        .collect();
    assert!(
        fallback_icons.is_empty(),
        "插入页有盒子落在兜底「?」图标上（图标名拼错）：{fallback_icons:?}"
    );
    let p = label_pos(&shapes, "换行").expect("插入页应有「换行」盒子");
    click(&ctx, &mut app, &mut frame, p);
    let expect: String = {
        let chars: Vec<char> = "第一段文字".chars().collect();
        let mut out: Vec<char> = chars[..caret].to_vec();
        out.push('\n');
        out.extend(&chars[caret..]);
        out.into_iter().collect()
    };
    assert_eq!(app.doc.source(), expect, "点「换行」应在光标处断行");
    app.execute(Command::Undo, &ctx);
    assert_eq!(app.doc.source(), "第一段文字", "换行应可撤销");

    // 表格：先点进单元格，再按「换行」
    let mut app2 = test_app();
    app2.doc = Document::new("| A | B |\n| --- | --- |\n| 甲 | 乙 |", None);
    app2.home = false;
    app2.toolbar_tab = ToolbarTab::Insert;
    app2.editor.active = 0;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app2, &mut frame, vec![]);
    let cell = body_text_center(&shapes, "甲").expect("应画出单元格文字「甲」");
    click(&ctx, &mut app2, &mut frame, cell);
    assert_eq!(
        app2.editor.table_cell.map(|(_, r, c, _)| (r, c)),
        Some((1, 0)),
        "点进单元格后应记住所在格：{:?}",
        app2.editor.table_cell
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app2, &mut frame, vec![]);
    let p = label_pos(&shapes, "换行").expect("插入页应有「换行」盒子");
    click(&ctx, &mut app2, &mut frame, p);
    assert!(
        app2.doc.source().contains("甲<br>") || app2.doc.source().contains("<br>甲"),
        "标签应写进光标所在的单元格：{:?}",
        app2.doc.source()
    );
}

/// 已移除的「插入 → HTML 内嵌」盒子：命令面板不再登记，插入页也不再有这个工具盒，
/// 同组的「内容提示」仍正常保留，元数据入口则在高级页。
#[test]
fn toolbar_html_embed_box_is_removed() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    assert!(
        Command::all()
            .iter()
            .all(|c| !c.label().contains("HTML 内嵌")),
        "命令面板不应再出现「HTML 内嵌」"
    );

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Insert;
    app.editor.active = 0;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        label_pos(&shapes, "HTML 内嵌").is_none(),
        "插入页不应再有「HTML 内嵌」盒子"
    );
    assert!(
        label_pos(&shapes, "内容提示").is_some(),
        "同组的「内容提示」盒子应保留"
    );
    assert!(
        label_pos(&shapes, "元数据").is_none(),
        "「元数据」已移到高级页，插入页不应再显示"
    );
}

/// 工具页「PDF 导出」盒子：点击后先打开配置弹窗，确认再派发后台打印任务。
#[test]
fn toolbar_tools_tab_pdf_button_opens_config_and_dispatches_export() {
    const WIDTH: f32 = 1280.0;

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    assert_eq!(Command::ExportPdf.label(), "导出 PDF");
    assert!(Command::all().contains(&Command::ExportPdf));

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Tools;
    // 不存在的浏览器：后台线程立刻失败，状态栏就能证明命令被派发了。
    app.config.pdf_browser_path = "definitely-not-a-real-browser-xyz".to_string();
    let mut frame = eframe::Frame::_new_kittest();

    let shapes = run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH).0;
    let p = label_pos(&shapes, "PDF 导出").expect("工具页应有 PDF 导出盒子");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, ev, WIDTH);
    }
    assert!(!app.pandoc_dialog.open, "PDF 导出不该走 Pandoc 格式弹窗");
    assert!(app.pdf_export_dialog.open, "点 PDF 导出应先打开配置弹窗");
    assert!(!app.pdf.is_busy(), "用户在弹窗确认前不应启动后台打印");
    // 指定临时输出路径后点弹窗里的「开始导出」。
    app.pdf_export_dialog.target = std::env::temp_dir()
        .join("markd-toolbar-pdf-export.pdf")
        .to_string_lossy()
        .to_string();
    // 配置弹窗由 app.windows 绘制；预热几帧让窗口尺寸稳定后再取按钮坐标。
    let mut dialog_shapes = Vec::new();
    for _ in 0..3 {
        dialog_shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    }
    let confirm = dialog_shapes
        .iter()
        .rev()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "开始导出" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("配置弹窗应有「开始导出」按钮");
    for ev in [
        vec![egui::Event::PointerMoved(confirm)],
        vec![pointer_button(confirm, true)],
        vec![pointer_button(confirm, false)],
    ] {
        run_frame_with_windows(&ctx, &mut app, ev);
    }
    assert!(!app.pdf_export_dialog.open, "确认后应关闭配置弹窗");
    for _ in 0..20 {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
        if app.status.contains("启动浏览器失败") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        app.status.contains("启动浏览器失败"),
        "点 PDF 导出应派发后台任务，实际状态：{}",
        app.status
    );
}

/// 没有安装可用浏览器时：不启动后台任务，改为弹出窗口居中的阻塞式提示，
/// 文案明确要求安装谷歌浏览器或 IE 浏览器；点「知道了」可关闭。
#[test]
fn pdf_export_missing_browser_shows_blocking_centered_prompt() {
    fn text_rect(
        shapes: &[egui::epaint::ClippedShape],
        pred: impl Fn(&str) -> bool,
    ) -> Option<egui::Rect> {
        shapes.iter().rev().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if pred(t.galley.text()) => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("正文", None);
    let mut frame = eframe::Frame::_new_kittest();
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    app.export_pdf_resolved(
        &ctx,
        None,
        PathBuf::from("/tmp/markd-missing-browser.pdf"),
        crate::pdf::PdfOptions::default(),
    );
    assert!(app.pdf_browser_prompt, "找不到浏览器时应弹出阻塞式提示");
    assert!(!app.pdf.is_busy(), "找不到浏览器时不应启动后台导出");
    assert!(
        app.status.contains("谷歌浏览器") && app.status.contains("IE"),
        "提示文案应包含谷歌浏览器或 IE 浏览器，实际：{}",
        app.status
    );

    let mut shapes = Vec::new();
    for _ in 0..3 {
        shapes = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]).0;
    }
    assert!(text_rect(&shapes, |t| t == "无法导出 PDF").is_some());
    let msg = text_rect(&shapes, |t| {
        t.contains("谷歌浏览器") && t.contains("IE 浏览器")
    })
    .expect("提示正文应明确提到谷歌浏览器或 IE 浏览器");
    let ok = text_rect(&shapes, |t| t == "知道了").expect("提示框应有「知道了」按钮");
    // 提示卡片围绕窗口中心：正文与按钮的并集中心应贴近视口中心。
    let card_like = msg.union(ok);
    let center = ctx.content_rect().center();
    assert!(
        (card_like.center().x - center.x).abs() < 120.0
            && (card_like.center().y - center.y).abs() < 120.0,
        "缺少浏览器提示应位于窗口中心，实际 {:?} vs 中心 {center:?}",
        card_like.center()
    );
    assert!(app.editor.read_only, "提示显示期间编辑区应只读（窗口阻塞）");
    let before = app.doc.source();
    app.execute(Command::ToggleSource, &ctx);
    assert!(!app.config.source_mode, "阻塞期间不应执行菜单/快捷键命令");
    assert_eq!(app.doc.source(), before);

    // 点「知道了」关闭提示。
    let p = ok.center();
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    assert!(!app.pdf_browser_prompt, "点「知道了」应关闭提示弹窗");
    let shapes = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]).0;
    assert!(text_rect(&shapes, |t| t == "无法导出 PDF").is_none());
}

/// 导出期间：窗口居中显示阻塞式进度卡片（标题、文件名、百分比、进度条），
/// 编辑区只读、命令被拦截；导出完成后卡片自动收起。
#[cfg(unix)]
#[test]
fn pdf_export_shows_blocking_centered_progress_modal() {
    use std::os::unix::fs::PermissionsExt;

    fn text_rect(
        shapes: &[egui::epaint::ClippedShape],
        pred: impl Fn(&str) -> bool,
    ) -> Option<egui::Rect> {
        shapes.iter().rev().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if pred(t.galley.text()) => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
    }

    let dir = std::env::temp_dir().join(format!("markd-pdf-progress-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("slow-browser.sh");
    std::fs::write(&script, "#!/bin/sh\nsleep 0.7\nexit 1\n").unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let doc_path = dir.join("report.md");

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("正文", Some(doc_path));
    app.config.pdf_browser_path = script.to_string_lossy().to_string();
    let mut frame = eframe::Frame::_new_kittest();
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    app.export_pdf_to(
        &ctx,
        dir.join("report.pdf"),
        crate::pdf::PdfOptions::default(),
    );
    assert!(app.pdf.is_busy(), "点导出后应进入阻塞导出状态");
    assert_eq!(app.pdf.file_name(), "report.pdf");

    let mut shapes = Vec::new();
    for _ in 0..3 {
        shapes = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]).0;
    }
    let title = text_rect(&shapes, |t| t == "正在导出 PDF").expect("应显示导出进度卡片");
    let pct = text_rect(&shapes, |t| t.ends_with('%')).expect("进度卡片应显示百分比");
    let stage = text_rect(&shapes, |t| t.contains("正在生成 PDF")).expect("应显示导出状态文案");
    let has_progress_rect = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Rect(r) => (r.rect.height() - 6.0).abs() < 0.5 && r.rect.width() > 100.0,
        _ => false,
    });
    assert!(has_progress_rect, "进度卡片应绘制横向进度条");
    let card_box = title.union(pct).union(stage);
    let center = ctx.content_rect().center();
    assert!(
        (card_box.center().x - center.x).abs() < 120.0
            && (card_box.center().y - center.y).abs() < 120.0,
        "导出进度卡片应位于窗口中心，实际 {:?} vs 中心 {center:?}",
        card_box.center()
    );
    assert!(app.editor.read_only, "导出期间编辑区应只读（窗口阻塞）");
    let before = app.doc.source();
    app.execute(Command::ToggleSource, &ctx);
    assert!(!app.config.source_mode, "导出期间不应执行命令");
    assert_eq!(app.doc.source(), before);

    let start = std::time::Instant::now();
    while app.pdf.is_busy() && start.elapsed() < std::time::Duration::from_secs(4) {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    assert!(!app.pdf.is_busy(), "导出结束后应解除阻塞状态");
    let shapes = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]).0;
    assert!(
        text_rect(&shapes, |t| t == "正在导出 PDF").is_none(),
        "导出结束后进度卡片应消失"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 点击工具条的选项卡 / 折叠 / 撤销 / 格式按钮，正文焦点与光标都不能被带走。
/// 用户报的症状：点完按钮正文视图跳回文档开头，光标不再闪烁。
#[test]
#[allow(deprecated)] // Id::new 与编辑器实际用的 Id 口径一致
fn toolbar_clicks_keep_editor_focus_and_caret() {
    const WIDTH: f32 = 1280.0;
    let source = (0..30)
        .map(|i| format!("PARA_{i:02} 内容内容"))
        .collect::<Vec<_>>()
        .join("\n\n");

    /// 当前真正画出来的正文块编号范围（只看可见 y），用来抓「视口跳回开头」。
    fn visible_range(shapes: &[egui::epaint::ClippedShape]) -> (String, String) {
        let mut v: Vec<String> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => {
                    let s = t.galley.text().to_string();
                    if s.starts_with("PARA_") {
                        let p = t.pos + t.galley.rect.center().to_vec2();
                        if p.y > TOOLBOX_AREA_TOP && p.y < 800.0 {
                            Some(s)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .collect();
        v.sort();
        v.dedup();
        (
            v.first().cloned().unwrap_or_default(),
            v.last().cloned().unwrap_or_default(),
        )
    }

    /// 按文字找工具条上的点：tab=true 取选项卡行，否则取下半盒子里。
    fn toolbar_pos(shapes: &[egui::epaint::ClippedShape], label: &str, tab: bool) -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    let in_range = if tab {
                        p.y > TITLEBAR_HEIGHT && p.y < TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT
                    } else {
                        p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT
                    };
                    in_range.then_some(p)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("工具条上找不到「{label}」"))
    }

    // 每种点击都用全新的 app，避免上一种的状态干扰。
    // 前两组不编辑文档，光标必须原地不动；加粗会按命令语义移动光标，只验焦点与视口。
    // 原「撤销」图标已按用户要求从工具栏移除，撤销仍走 Cmd+Z 快捷键。
    let cases: [(&str, bool, fn(&[egui::epaint::ClippedShape]) -> egui::Pos2); 3] = [
        ("选项卡", true, |shapes| {
            toolbar_pos(shapes, "插入", true)
        }),
        ("折叠", true, |_| {
            egui::pos2(
                WIDTH - 30.0,
                TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT * 0.5,
            )
        }),
        ("加粗", false, |shapes| toolbar_pos(shapes, "加粗", false)),
    ];
    for (name, passive, locate) in cases {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.home = false;
        app.doc = Document::new(&source, None);
        app.editor.active = 20;
        app.editor.focus_req = Some(20);
        app.editor.last_cursor = 2;
        let mut frame = eframe::Frame::_new_kittest();
        for _ in 0..5 {
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
        }
        // 滚到文档尾部，让光标所在块（20）仍可见但首页不可见。
        for _ in 0..8 {
            run_real_frame_stable_ext_with_width(
                &ctx,
                &mut app,
                &mut frame,
                vec![
                    egui::Event::PointerMoved(egui::pos2(WIDTH * 0.5, 400.0)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, -300.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Wheel,
                        modifiers: Default::default(),
                    },
                ],
                WIDTH,
            );
        }
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
        // 以真实 TextEdit 里落定的光标作基准（程序设的 last_cursor 会被首帧
        // TextEdit 自带的光标范围覆盖，这属正常初始化）。
        let caret_before = app.editor.last_cursor;
        let before = visible_range(&shapes);
        assert!(
            before.0.starts_with("PARA_1"),
            "{name}: 夹具应先滚到文档尾部，实际 {before:?}"
        );
        let pos = locate(&shapes);
        for ev in [
            vec![egui::Event::PointerMoved(pos)],
            vec![pointer_button(pos, true)],
            vec![pointer_button(pos, false)],
        ] {
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, ev, WIDTH);
        }
        for _ in 0..4 {
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
        }
        let (after_shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
        // 折叠工具条会让中央面板变高、顶部多露出几块，这是正常的；
        // 真正要钉住的是视口底部不能回到文档开头。
        assert_eq!(
            visible_range(&after_shapes).1,
            before.1,
            "{name}: 点完工具条视口不应跳回文档开头"
        );
        assert_eq!(
            ctx.memory(|m| m.focused()),
            Some(egui::Id::unique(("block_edit", 0u64, 20usize))),
            "{name}: 光标所在块应继续持有焦点（光标闪烁）"
        );
        if passive {
            assert_eq!(
                app.editor.last_cursor, caret_before,
                "{name}: 点工具条不应把光标改写成行尾"
            );
        }
    }
}

/// 「工具」页的文档比对 / 英文比对是纯占位按钮：只占位置、不挂命令，
/// 点击后不改文档、不开弹窗，但仍按工具条规则把焦点还给编辑区。
#[test]
#[allow(deprecated)] // Id::new 与编辑器实际用的 Id 口径一致
fn toolbar_tools_compare_buttons_are_placeholders() {
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Tools;
    app.doc = Document::new("甲乙丙", None);
    let source_before = app.doc.source().to_string();
    // 只抽查会明显跳出界面的面板；占位按钮一个都不该打开。
    let dialogs = |a: &MarkdApp| {
        (
            a.find.open,
            a.palette.open,
            a.terminal.open,
            a.settings.open,
            a.table_dialog,
            a.link_dialog.open,
            a.pandoc_dialog.open,
            a.about,
            a.ctx_menu.is_some(),
        )
    };
    let dialogs_before = dialogs(&app);

    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in [
        "文档比对",
        "英文比对",
        "简繁切换",
        "中英一键切换",
        "出版排版",
        "A4打印视图",
        "文档加密",
    ] {
        let p = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("工具页应有「{label}」盒子"));
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
        }
        for _ in 0..3 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
    }

    assert_eq!(
        app.doc.source(),
        source_before,
        "占位按钮不该改动文档，实际 {:?}",
        app.doc.source()
    );
    assert_eq!(
        dialogs(&app),
        dialogs_before,
        "占位按钮不该打开任何弹窗或面板"
    );
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 0u64, 0usize))),
        "点占位按钮后编辑区仍应持有焦点"
    );
}

/// 「高级」选项卡的「YAML Front Matter」盒子：点击真的打开 front matter 编辑弹窗，
/// 且只出现在高级页（开始/插入/工具页不该冒出同一个按钮）。
#[test]
fn toolbar_advanced_tab_front_matter_box_inserts_block() {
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
    app.home = false;
    app.doc = Document::new("正文", None);
    app.toolbar_tab = ToolbarTab::Advanced;
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "元数据").expect("高级页应有元数据盒子");
    assert!(
        !shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "?" => {
                let c = t.pos + t.galley.rect.center().to_vec2();
                c.y > TOOLBOX_AREA_TOP && c.y < TOP_BARS_HEIGHT
            }
            _ => false,
        }),
        "高级页有盒子落在兜底「?」图标上（图标名拼错）"
    );
    click(&ctx, &mut app, &mut frame, p);
    assert!(app.yfm_modal.is_some(), "点击工具栏元数据应打开编辑弹窗");
    assert_eq!(app.doc.source(), "正文", "打开弹窗时不应立刻改文档");

    let st = app.yfm_modal.as_ref().unwrap().state.clone();
    app.commit_yfm(&ctx, false, &st);
    assert!(
        app.doc.source().starts_with("---\ntitle: "),
        "提交弹窗后应插入 YAML Front Matter，实际 {:?}",
        app.doc.source()
    );
    assert!(
        app.doc
            .blocks
            .iter()
            .any(|b| matches!(b, crate::ast::Block::FrontMatter { .. })),
        "插入后 AST 应解析出 FrontMatter 块：{:?}",
        app.doc.blocks
    );

    for tab in [ToolbarTab::Start, ToolbarTab::Insert, ToolbarTab::Tools] {
        app.toolbar_tab = tab;
        let shapes = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]).0;
        assert!(
            label_pos(&shapes, "元数据").is_none(),
            "{tab:?} 页不该有元数据按钮"
        );
    }
}

/// 「开始 → 高亮」：点按钮先展开与字体颜色同风格的主题化调色板，
/// 点「默认高亮」才把选中文字套成 `==…==`（与菜单 / 快捷键同一个行为）。
#[test]
fn toolbar_start_tab_highlight_palette_default_wraps_selection() {
    fn any_text(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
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
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("前缀文字中段后缀\n\n第二段文字", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Start;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 真实拖选「文字中段」（所见字符 2..6）。
    let start = point_in_char(&shapes, "前缀文字中段后缀", EDITOR_TOP, 2, 0.2);
    let end = point_at(&shapes, "前缀文字中段后缀", EDITOR_TOP, 6);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    assert_eq!(
        app.editor.cross_sel,
        Some((0, 2, 0, 6)),
        "拖选应覆盖 2..6，实际 {:?}",
        app.editor.cross_sel
    );

    // 点「高亮」盒子：只展开调色板，不应立刻改文档。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let pos = toolbar_pos_for_test(&shapes, "高亮");
    click(&ctx, &mut app, &mut frame, pos);
    assert!(app.highlight_dialog.open, "点「高亮」应展开颜色弹窗");
    assert_eq!(
        app.editor.cross_sel,
        Some((0, 2, 0, 6)),
        "点开高亮弹窗不应改变原选区"
    );
    assert_eq!(
        app.doc.blocks[0].source(),
        "前缀文字中段后缀",
        "只点开弹窗不应直接给文字套高亮"
    );

    // 弹窗里应有默认高亮、色板标题与清除高亮；点「默认高亮」应用 `==…==`。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in ["默认高亮", "清除高亮", "拾色器", "样本", "基本"] {
        assert!(
            any_text(&shapes, label).is_some(),
            "高亮弹窗应有「{label}」"
        );
    }
    let default_pos = any_text(&shapes, "默认高亮").expect("应有「默认高亮」行");
    assert_eq!(
        app.editor.cross_sel,
        Some((0, 2, 0, 6)),
        "绘制弹窗帧不应改变选区"
    );
    click(&ctx, &mut app, &mut frame, default_pos);
    assert_eq!(
        app.doc.blocks[0].source(),
        "前缀==文字中段==后缀",
        "点「默认高亮」应只把选中的那段包起来，实际 {:?}",
        app.doc.blocks[0].source()
    );
    assert!(!app.highlight_dialog.open, "应用后应关闭高亮弹窗");
    let fmt = super::super::toolbar_format::current_format(&app.doc, &app.editor);
    assert!(
        fmt.highlight && fmt.highlight_default,
        "工具条高亮按钮应识别 ==…== 为激活态：{fmt:?}"
    );
}

/// 「开始 → 高亮」色板：选色写背景 span、再开弹窗可清除；
/// 工具条高亮激活态也要识别 `<span style="background:…">`。
#[test]
fn toolbar_start_tab_highlight_palette_applies_color_and_clears() {
    fn any_text(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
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
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("前缀文字中段后缀\n\n第二段文字", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Start;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_in_char(&shapes, "前缀文字中段后缀", EDITOR_TOP, 2, 0.2);
    let end = point_at(&shapes, "前缀文字中段后缀", EDITOR_TOP, 6);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    assert_eq!(app.editor.cross_sel, Some((0, 2, 0, 6)));

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let pos = toolbar_pos_for_test(&shapes, "高亮");
    click(&ctx, &mut app, &mut frame, pos);
    assert!(app.highlight_dialog.open, "点「高亮」应展开颜色弹窗");

    // 点「基本」样本里的薄荷色块 #66FDE5。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let green = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if {
                    let [rr, gg, bb, _] = r.fill.to_srgba_unmultiplied();
                    (rr as i16 - 102).abs() <= 4
                        && (gg as i16 - 253).abs() <= 4
                        && (bb as i16 - 229).abs() <= 4
                } && r.rect.width() > 20.0
                    && r.rect.height() > 10.0 =>
            {
                Some(r.rect.center())
            }
            _ => None,
        })
        .expect("样本色板应有薄荷色块 #66FDE5");
    click(&ctx, &mut app, &mut frame, green);
    assert_eq!(
        app.doc.blocks[0].source(),
        "前缀<span style=\"background:#66fde5\">文字中段</span>后缀",
        "选色应只给选中文字写背景 span，实际 {:?}",
        app.doc.blocks[0].source()
    );
    assert!(!app.highlight_dialog.open, "选色应用后应关闭弹窗");
    let fmt = super::super::toolbar_format::current_format(&app.doc, &app.editor);
    assert!(
        fmt.highlight && !fmt.highlight_default,
        "工具条高亮按钮应识别背景色 span 为激活态：{fmt:?}"
    );

    // 重新选中 span 内正文，点「清除高亮」应剥掉背景 span。
    let open_chars = "前缀<span style=\"background:#66fde5\">".chars().count();
    app.editor.sel = Some((open_chars, open_chars + 4));
    app.editor.last_cursor = open_chars;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let pos = toolbar_pos_for_test(&shapes, "高亮");
    click(&ctx, &mut app, &mut frame, pos);
    assert!(app.highlight_dialog.open);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let clear_pos = any_text(&shapes, "清除高亮").expect("弹窗应有「清除高亮」行");
    click(&ctx, &mut app, &mut frame, clear_pos);
    assert_eq!(
        app.doc.blocks[0].source(),
        "前缀文字中段后缀",
        "「清除高亮」应剥掉背景色 span"
    );

    // 整块默认高亮也能被清除。
    app.doc = Document::new("==整段高亮==", None);
    app.editor = EditorState::default();
    app.editor.active = 0;
    app.editor.last_cursor = 4;
    app.clear_highlight();
    assert_eq!(app.doc.source(), "整段高亮");
    assert_eq!(app.status, "已清除高亮");
}

/// 「开始 → 字体颜色」：命令登记、真实点盒子开弹窗、色板选色写回、
/// 同一行两段不同颜色、同色再点取消与撤销。
#[test]
fn toolbar_font_color_marks_text_with_span() {
    fn label_pos_after(
        shapes: &[egui::epaint::ClippedShape],
        label: &str,
        min_y: f32,
    ) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > min_y).then_some(p)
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

    assert!(Command::all().contains(&Command::FontColor));
    assert_eq!(Command::FontColor.label(), "字体颜色…");

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Start;
    app.doc = Document::new("第一行文字", None);
    app.editor.active = 0;
    let mut frame = eframe::Frame::_new_kittest();

    // 盒子在「开始」页；点它要打开调色板弹窗。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let box_pos =
        label_pos_after(&shapes, "字体颜色", TOOLBOX_AREA_TOP).expect("开始页应有「字体颜色」盒子");
    click(&ctx, &mut app, &mut frame, box_pos);
    assert!(app.font_color_dialog.open, "点盒子应打开调色板");

    // 点盒子应展开统一拾色器小窗口：顶部快捷动作 + HSV/RGB/Hex + 样本色板。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in ["默认", "取色器", "拾色器", "样本", "基本"] {
        assert!(
            label_pos_after(&shapes, label, 150.0).is_some(),
            "拾色器小窗应有「{label}」"
        );
    }
    let default_hex = format!(
        "#{:02X}{:02X}{:02X}",
        app.theme.text.r(),
        app.theme.text.g(),
        app.theme.text.b()
    );
    assert!(
        label_pos_after(&shapes, &default_hex, 150.0).is_some(),
        "默认按钮应标出当前主题默认字色 {default_hex}"
    );

    // 点「基本」样本里的蓝色块 #379FF3：应直接套色并关闭小窗。
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let blue = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if {
                    let [rr, gg, bb, _] = r.fill.to_srgba_unmultiplied();
                    (rr as i16 - 55).abs() <= 4
                        && (gg as i16 - 159).abs() <= 4
                        && (bb as i16 - 243).abs() <= 4
                } && r.rect.width() > 20.0
                    && r.rect.height() > 10.0 =>
            {
                Some(r.rect.center())
            }
            _ => None,
        })
        .expect("样本色板应有蓝色色块 #379FF3");
    click(&ctx, &mut app, &mut frame, blue);
    assert_eq!(app.font_color_dialog.rgb, [55, 159, 243]);
    assert_eq!(
        app.doc.source(),
        "<span style=\"color:#379ff3\">第一行文字</span>"
    );
    assert!(!app.font_color_dialog.open, "点色块应用后应关闭拾色器");

    // 弹窗记住上次颜色：再次应用同色是开关，整行颜色被去掉。
    app.confirm_font_color_dialog();
    assert_eq!(app.doc.source(), "第一行文字", "同色再点一次应取消");

    // 同一行两段不同颜色：先在缓冲区给「甲乙」上红，再给后面的「丙丁」上蓝。
    app.doc = Document::new("甲乙丙丁", None);
    app.editor = EditorState::default();
    app.editor.active = 0;
    app.font_color_dialog.rgb = [0xD9, 0x3A, 0x3A];
    app.confirm_font_color_dialog();
    let red_open = "<span style=\"color:#d93a3a\">";
    assert_eq!(app.doc.source(), format!("{red_open}甲乙丙丁</span>"));
    let off = red_open.chars().count() + 2; // 跳过 span 开标签和「甲乙」
    app.editor.sel = Some((off, off + 2));
    app.font_color_dialog.rgb = [0x3A, 0x6E, 0xD0];
    app.confirm_font_color_dialog();
    assert_eq!(
        app.doc.source(),
        format!("{red_open}甲乙<span style=\"color:#3a6ed0\">丙丁</span></span>")
    );
    let blocks = crate::ast::parse(&app.doc.source());
    assert_eq!(blocks.len(), 1, "两种颜色仍属于同一段");
    assert_eq!(blocks[0].plain(), "甲乙丙丁", "颜色标记不能进所见文本");

    app.execute(Command::Undo, &ctx);
    assert_eq!(
        app.doc.source(),
        format!("{red_open}甲乙丙丁</span>"),
        "上色应可撤销"
    );
}

/// 字体颜色拾色器：默认按钮恢复默认、Hex 输入自定义颜色、取色器进入覆盖层后 Esc 取消。
#[test]
fn font_color_palette_custom_auto_and_eyedropper() {
    fn label_pos_after(
        shapes: &[egui::epaint::ClippedShape],
        label: &str,
        min_y: f32,
    ) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > min_y).then_some(p)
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
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Start;
    app.doc = Document::new("<span style=\"color:#123456\">第一行文字</span>", None);
    app.editor = EditorState::default();
    app.editor.active = 0;
    let mut frame = eframe::Frame::_new_kittest();

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let box_pos =
        label_pos_after(&shapes, "字体颜色", TOOLBOX_AREA_TOP).expect("开始页应有「字体颜色」盒子");
    click(&ctx, &mut app, &mut frame, box_pos);

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in ["默认", "取色器", "拾色器", "样本", "基本"] {
        assert!(
            label_pos_after(&shapes, label, 150.0).is_some(),
            "拾色器小窗应有「{label}」"
        );
    }
    let default_hex = format!(
        "#{:02X}{:02X}{:02X}",
        app.theme.text.r(),
        app.theme.text.g(),
        app.theme.text.b()
    );
    assert!(
        label_pos_after(&shapes, &default_hex, 150.0).is_some(),
        "默认按钮应标出当前主题默认字色 {default_hex}"
    );

    // 「默认」恢复默认颜色：剥掉颜色 span 并关闭小窗。
    let auto = label_pos_after(&shapes, "默认", 150.0).expect("弹窗应有「默认」");
    click(&ctx, &mut app, &mut frame, auto);
    assert_eq!(app.doc.source(), "第一行文字", "默认应去掉颜色 span");
    assert!(!app.font_color_dialog.open);

    // Hex 输入框输入自定义颜色 #123456，实时写回 dialog.rgb。
    app.font_color_dialog.rgb = [0x11, 0x22, 0x33];
    app.open_font_color_dialog();
    for _ in 0..3 {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let hex_pos = label_pos_after(&shapes, "112233", 150.0).expect("拾色器应有 Hex 输入框");
    click(&ctx, &mut app, &mut frame, hex_pos);
    let select_all = egui::Event::Key {
        key: egui::Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![select_all]);
    let _ = run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("123456".to_string())],
    );
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.font_color_dialog.rgb,
        [0x12, 0x34, 0x56],
        "Hex 输入应实时更新拾色器颜色"
    );

    // 取色器：打开覆盖层，Esc 取消。
    app.open_font_color_dialog();
    for _ in 0..2 {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let eyedropper = label_pos_after(&shapes, "取色器", 150.0).expect("弹窗应有「取色器」");
    click(&ctx, &mut app, &mut frame, eyedropper);
    assert!(app.font_color_dialog.eyedropper.active, "应进入取色模式");
    assert!(!app.font_color_dialog.open, "取色时应收起拾色器");
    // 测试环境不等待真实截图回调：跳过准备态，直接验证覆盖层 Esc 退出。
    app.font_color_dialog.eyedropper.capture_pending = false;
    app.font_color_dialog.eyedropper.skip_overlay_frame = false;
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let esc = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![esc]);
    assert!(!app.font_color_dialog.eyedropper.active, "Esc 应退出取色器");
}

/// 插入选项卡的「批注」按钮：真实点击应打开弹窗，填标签与内容后确认写
/// `<span data-note=… data-tag=…>`；同标签同内容再应用一次应取消。
#[test]
fn toolbar_comment_button_inserts_annotation_span() {
    fn label_pos_after(
        shapes: &[egui::epaint::ClippedShape],
        label: &str,
        min_y: f32,
    ) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > min_y).then_some(p)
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

    assert!(Command::all().contains(&Command::Comment));
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Insert;
    app.doc = Document::new("这段文字", None);
    // 选中中间两个字
    app.editor.active = 0;
    app.editor.sel = Some((2, 4));
    app.editor.last_sel = Some((0, 2, 4));
    let mut frame = eframe::Frame::_new_kittest();

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let box_pos = label_pos_after(&shapes, "批注", TOOLBOX_AREA_TOP).expect("插入页应有批注盒");
    click(&ctx, &mut app, &mut frame, box_pos);
    assert!(app.comment_dialog.open, "点批注应打开管理弹窗");
    assert!(
        matches!(
            app.comment_dialog.target,
            CommentTarget::Selection {
                block: 0,
                a: 2,
                z: 4,
                ..
            }
        ),
        "打开时应捕获选中的文字作为文字批注目标，实际：{:?}",
        app.comment_dialog.target
    );

    app.comment_dialog.input = "这里需要补充说明 A > B".to_string();
    app.apply_new_comment(&ctx);
    let src = app.doc.source();
    assert!(
        app.comment_dialog.open,
        "添加批注后弹窗保持打开（对齐参考页）"
    );
    assert!(app.comment_dialog.input.is_empty(), "添加后清空输入框");
    assert!(
        src.contains("data-note=\"这里需要补充说明 A &gt; B\""),
        "应转义批注正文：{src}"
    );
    assert!(
        src.contains("data-tag=\"批注\""),
        "默认标签应是「批注」：{src}"
    );
    assert!(!src.find("这段").is_none(), "源文应保留");
    let cid_a = src.find("data-cid=\"").unwrap() + "data-cid=\"".len();
    let cid_z = src[cid_a..].find('"').unwrap() + cid_a;
    let cid = src[cid_a..cid_z].to_string();
    assert!(!cid.is_empty(), "新批注应写入稳定 data-cid");

    // 编辑正文：只改 data-note，保持文字和标签不变。
    app.comment_dialog.edit_text = "修改后的批注".to_string();
    app.apply_edit_comment(&ctx, &cid);
    assert!(
        app.doc.source().contains("data-note=\"修改后的批注\""),
        "编辑后应更新正文"
    );
    assert!(
        app.doc.source().contains(">文字</span>"),
        "编辑不应破坏包裹的文字"
    );

    // 删除文字批注：只剥标签，保留正文。
    app.apply_delete_comment(&ctx, &cid);
    assert_eq!(app.doc.source(), "这段文字", "删除文字批注应保留原文字");
    assert!(matches!(
        app.comment_dialog.target,
        CommentTarget::Caret { .. }
    ));

    // 光标位置新建位置批注：空 span + data-pin。
    app.editor.last_cursor = 2;
    app.editor.sel = None;
    app.editor.last_sel = None;
    app.editor.cross_sel = None;
    app.open_comment_manager();
    assert!(
        matches!(
            app.comment_dialog.target,
            CommentTarget::Caret { block: 0, pos: 2 }
        ),
        "光标位置应捕获为位置批注目标，实际：{:?}",
        app.comment_dialog.target
    );
    app.comment_dialog.input = "位置批注".to_string();
    app.apply_new_comment(&ctx);
    let src = app.doc.source();
    assert!(
        src.contains("data-pin=\"1\"></span>"),
        "位置批注应写入空 span + data-pin：{src}"
    );
    assert!(
        src.contains("data-note=\"位置批注\""),
        "位置批注正文应写入 data-note：{src}"
    );
}

/// 「AI」选项卡不再是空白占位：4 个能力按钮收进一组胶囊，点击打开右侧 AI 面板。
#[test]
fn toolbar_ai_tab_shows_four_grouped_capabilities() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    // AI 能力是会员权益（`ai.assistant`）：测试注入有效会员缓存以验证点击打开面板。
    grant_test_membership(&mut app, true);
    app.toolbar_tab = ToolbarTab::AI;
    app.new_document();
    app.toolbar_tab = ToolbarTab::AI;
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in ["AI 续写", "AI 润色", "AI 翻译", "AI 总结"] {
        assert!(
            shapes.iter().any(|cs| matches!(&cs.shape,
                egui::Shape::Text(t) if t.galley.text() == label
                    && t.pos.y > TOOLBOX_AREA_TOP && t.pos.y < TOP_BARS_HEIGHT)),
            "AI 页应画出「{label}」按钮"
        );
    }
    // 4 个按钮共享一个胶囊（圆角 14、高 TOOLBOX_HEIGHT + 上下各 3pt 内边距）。
    let capsule = shapes.iter().find(|cs| matches!(&cs.shape,
        egui::Shape::Rect(r) if r.corner_radius.nw == TOOL_GROUP_RADIUS
            && (r.rect.height() - (TOOLBOX_HEIGHT + 2.0 * TOOL_GROUP_PAD_Y)).abs() < 0.5
            && r.rect.min.y > TITLEBAR_HEIGHT && r.rect.bottom() <= TITLEBAR_HEIGHT + TOOLBAR_HEIGHT));
    assert!(capsule.is_some(), "AI 页 4 个按钮应收进浅色胶囊");

    let label = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "AI 总结" => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
        .expect("应找到「AI 总结」按钮文字");
    for ev in [
        vec![egui::Event::PointerMoved(label)],
        vec![pointer_button(label, true)],
        vec![pointer_button(label, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.ai_panel_open, "点击 AI 总结应打开右侧 AI 面板");
    assert!(app.status.contains("AI 总结"), "状态栏应提示当前点击的能力");
}

/// 开始选项卡末尾新增「AI助手」按钮：图标用编译期嵌入的 robot-user.svg，
/// 点击后打开右侧 AI 助手面板并聚焦输入框。
#[test]
fn toolbar_ai_assistant_opens_right_ai_panel() {
    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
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
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    assert!(!app.ai_panel_open, "初始不应打开 AI 面板");
    // 「AI助手」属于会员权益（`ai.assistant`）：注入有效会员缓存后再验证开关面板。
    grant_test_membership(&mut app, true);
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);

    let label = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "AI助手" => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
        .expect("开始页应有「AI助手」按钮文字");
    assert!(
        shapes.iter().all(|cs| !matches!(&cs.shape,
            egui::Shape::Text(t) if t.galley.text() == "换行"
                && t.pos.y > TOOLBOX_AREA_TOP && t.pos.y < TOP_BARS_HEIGHT)),
        "「换行」应只在插入页，不该出现在开始页"
    );

    click(&ctx, &mut app, &mut frame, label);
    assert!(app.ai_panel_open, "第一次点击「AI助手」应打开右侧 AI 面板");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        shapes.iter().any(|cs| matches!(&cs.shape,
            egui::Shape::Text(t) if t.galley.text() == "AI 助手")),
        "右侧面板应显示「AI 助手」标题"
    );
    // 右侧边栏的快捷把手已删除：编辑区里不应再绘制「<」「>」把手符号。
    assert!(
        shapes.iter().all(|cs| !matches!(&cs.shape,
            egui::Shape::Text(t) if (t.galley.text() == "<" || t.galley.text() == ">")
                && t.pos.x > 900.0)),
        "不应再显示右侧 AI 把手"
    );

    // 第二次点击同一个「AI助手」按钮：关闭右侧面板。
    click(&ctx, &mut app, &mut frame, label);
    assert!(!app.ai_panel_open, "第二次点击「AI助手」应关闭右侧 AI 面板");
}

/// 右侧 AI 面板左缘可拖动宽度：向左拖变宽，并受最小/最大宽度约束。
#[test]
fn ai_panel_width_can_be_dragged() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.ai_panel_open = true;
    app.ai_focus = false;
    app.config.ai_panel_width = 340.0;
    let mut frame = eframe::Frame::_new_kittest();

    // 先稳定跑一帧建立面板布局（1280 宽窗口，面板左缘约在 x=940）。
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    let handle = egui::pos2(1280.0 - 340.0, 300.0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(handle)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(handle, true)],
    );
    // 按住不放向左拖 60pt：面板应实时变宽（此帧只测拖动，不松开以免测试写配置）。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(handle - egui::vec2(60.0, 0.0))],
    );
    assert!(
        app.config.ai_panel_width > 350.0,
        "向左拖动后 AI 面板应明显变宽，实际 {}",
        app.config.ai_panel_width
    );
}

/// 状态栏主题按钮复用毛玻璃胶囊：浅色时显示月亮 +「深色模式」，
/// 点击切到深色后变成太阳 +「浅色模式」，再点一次切回浅色。
#[test]
fn statusbar_theme_switch_pill_toggles_theme_and_label() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    let find_text = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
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
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.theme.kind, ThemeKind::Light);
    let p = find_text(&shapes, "深色模式").expect("浅色状态栏应有「深色模式」胶囊按钮");
    click(&ctx, &mut app, &mut frame, p);
    assert_eq!(app.theme.kind, ThemeKind::Dark, "点击后应切换到深色主题");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = find_text(&shapes, "浅色模式").expect("深色状态栏应变成「浅色模式」按钮");
    assert!(
        find_text(&shapes, "深色模式").is_none(),
        "切到深色后不应再显示「深色模式」"
    );
    click(&ctx, &mut app, &mut frame, p);
    assert_eq!(app.theme.kind, ThemeKind::Light, "再点一次应切回浅色主题");
}

/// 状态栏新布局：「深色模式」紧跟在「打字机」后面、中间有一条竖分隔线，
/// 不再放在最右侧；状态栏各图标线条不压字，各文字标签互不重叠。
#[test]
fn statusbar_theme_button_sits_after_typewriter_with_divider() {
    fn walk(sh: &egui::Shape, texts: &mut Vec<(String, egui::Rect)>, lines: &mut Vec<egui::Rect>) {
        match sh {
            egui::Shape::Text(t) => {
                texts.push((t.galley.text().to_owned(), t.visual_bounding_rect()));
            }
            egui::Shape::LineSegment { points, stroke } => {
                let mut r = egui::Rect::from_two_pos(points[0], points[1]);
                r = r.expand(stroke.width * 0.5);
                lines.push(r);
            }
            egui::Shape::Path(line) => {
                for seg in line.points.windows(2) {
                    let mut r = egui::Rect::from_two_pos(seg[0], seg[1]);
                    r = r.expand(line.stroke.width * 0.5);
                    lines.push(r);
                }
            }
            egui::Shape::Vec(v) => {
                for c in v {
                    walk(c, texts, lines);
                }
            }
            _ => {}
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.home = false;
    app.doc = Document::new("# 标题\n\n一段正文", None);
    let mut frame = eframe::Frame::_new_kittest();

    for dark in [false, true] {
        if dark {
            let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
            let mut texts = Vec::new();
            let mut _lines = Vec::new();
            for cs in &shapes {
                walk(&cs.shape, &mut texts, &mut _lines);
            }
            let p = texts
                .iter()
                .find(|(t, _)| t == "深色模式")
                .map(|(_, r)| r.center())
                .unwrap();
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
            }
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }

        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let mut texts = Vec::new();
        let mut lines = Vec::new();
        for cs in &shapes {
            walk(&cs.shape, &mut texts, &mut lines);
        }
        let bottom = ctx.content_rect().bottom();
        texts.retain(|(_, r)| r.center().y > bottom - 45.0);
        lines.retain(|r| r.center().y > bottom - 45.0);

        let find = |label: &str| -> egui::Rect {
            texts
                .iter()
                .find(|(t, _)| t == label)
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("dark={dark} 状态栏应有「{label}」文字"))
        };
        let src = find("源码");
        let focus = find("专注");
        let tw = find("打字机");
        let theme_label = if dark { "浅色模式" } else { "深色模式" };
        let th = find(theme_label);

        assert!(
            src.left() < focus.left() && focus.left() < tw.left() && tw.right() < th.left(),
            "dark={dark} 左起顺序应为 源码 → 专注 → 打字机 → {theme_label}"
        );
        assert!(
            th.left() - tw.right() < 75.0,
            "dark={dark} 主题按钮应紧跟在打字机后面（间距 {}px 不应过大）",
            th.left() - tw.right()
        );
        // 打字机与深色模式之间应有一条竖向细线（高 8~13px、宽 <2.5px）。
        assert!(
            lines.iter().any(|r| {
                r.center().x > tw.right()
                    && r.center().x < th.left()
                    && r.height() > 8.0
                    && r.height() < 14.0
                    && r.width() < 2.5
            }),
            "dark={dark} 打字机与主题按钮之间应有竖分隔线"
        );
        // 最右侧应是统计信息而不是主题按钮。
        let rightmost_text_left = texts
            .iter()
            .map(|(_, r)| r.right())
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            th.right() < rightmost_text_left - 100.0,
            "dark={dark} 主题按钮不应再贴在状态栏最右侧"
        );

        // 文字标签互不重叠。
        for (i, (_, a)) in texts.iter().enumerate() {
            for (_, b) in texts.iter().skip(i + 1) {
                let inter = a.intersect(*b);
                assert!(
                    inter.area() < 0.5,
                    "dark={dark} 状态栏文字「{}」与「{}」重叠: {inter:?}",
                    texts[i].0,
                    texts
                        .iter()
                        .find(|(_, r)| r == b)
                        .map(|(t, _)| t.as_str())
                        .unwrap_or("")
                );
            }
        }
        // 图标线条（源码/专注/打字机左侧区域）不得伸进任何文字包围盒里。
        for lr in &lines {
            if lr.center().x < th.right() {
                for (t, tr) in &texts {
                    assert!(
                        !lr.intersects(*tr),
                        "dark={dark} 图标线条 {lr:?} 压到了文字「{t}」{tr:?}"
                    );
                }
            }
        }
    }
}

/// 工具条格式激活态跟随主编辑区光标：引用块里的加粗文字同时点亮
/// 「引用」和「加粗」，光标移到普通文字后「加粗」熄灭。
#[test]
fn toolbar_marks_current_quote_and_inline_format_following_caret() {
    fn active_fill(shapes: &[egui::epaint::ClippedShape], label: &str) -> bool {
        let p = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("工具条应有「{label}」按钮"));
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
            .unwrap_or_else(|| panic!("「{label}」文字应落在功能盒里"));
        let primaries = [
            Color32::from_rgb(0x63, 0x66, 0xf1),
            Color32::from_rgb(0x8b, 0x93, 0xff),
        ];
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Rect(r) => r.rect.intersects(rect) && primaries.contains(&r.fill),
            egui::Shape::Mesh(m) => {
                m.calc_bounds().intersects(rect)
                    && m.vertices.iter().any(|v| {
                        let [r0, g0, b0, _] = v.color.to_srgba_unmultiplied();
                        primaries.iter().any(|c| {
                            let [pr, pg, pb, _] = c.to_srgba_unmultiplied();
                            (r0 as i16 - pr as i16).abs() <= 20
                                && (g0 as i16 - pg as i16).abs() <= 20
                                && (b0 as i16 - pb as i16).abs() <= 20
                        })
                    })
            }
            _ => false,
        })
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("> 这里有 **加粗** 和 *斜体*", None);
    app.editor.active = 0;
    let buf = crate::editor::block_buffer(&app.doc.blocks[0]);
    app.editor.last_cursor = buf.chars().position(|c| c == '加').unwrap();
    let mut frame = eframe::Frame::_new_kittest();

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(active_fill(&shapes, "引用"), "引用块应点亮「引用」");
    assert!(
        active_fill(&shapes, "加粗"),
        "光标在加粗文字内应点亮「加粗」"
    );
    assert!(!active_fill(&shapes, "斜体"), "斜体不应被误点亮");
    assert!(
        !active_fill(&shapes, "正文段落"),
        "引用块不应点亮「正文段落」"
    );

    app.editor.last_cursor = buf.chars().position(|c| c == '和').unwrap();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        active_fill(&shapes, "引用"),
        "光标移到普通文字仍应点亮「引用」"
    );
    assert!(
        !active_fill(&shapes, "加粗"),
        "光标离开加粗后应熄灭「加粗」"
    );
    assert!(
        !active_fill(&shapes, "斜体"),
        "光标在普通文字时斜体也应熄灭"
    );
}

/// 「导航窗格」与「折叠正文」两个按钮的快捷键：Cmd/Ctrl+Shift+N 同样展开 / 收起
/// 大纲侧栏，Cmd/Ctrl+Shift+T 同样切换整篇折叠正文——效果与点击工具条按钮一致，
/// 且鼠标悬停提示里会标出这两个组合键。
#[test]
fn nav_pane_and_body_fold_shortcuts_toggle_like_toolbar_buttons() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("# 标题\n\n正文内容", None);
    app.home = false;
    app.config.show_sidebar = false;
    app.config.show_outline = false;
    app.side_tab = SideTab::Files;
    let mut frame = eframe::Frame::_new_kittest();
    let mods = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    let press = |k: egui::Key| {
        vec![
            egui::Event::ModifiersChanged(mods),
            egui::Event::Key {
                key: k,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: mods,
            },
        ]
    };
    run_real_frame(&ctx, &mut app, &mut frame, press(egui::Key::N));
    assert!(
        app.config.show_sidebar && app.side_tab == SideTab::Outline && app.config.show_outline,
        "Cmd/Ctrl+Shift+N 应展开大纲侧栏"
    );
    run_real_frame(&ctx, &mut app, &mut frame, press(egui::Key::N));
    assert!(!app.config.show_sidebar, "再按 Cmd/Ctrl+Shift+N 应收起侧栏");

    run_real_frame(&ctx, &mut app, &mut frame, press(egui::Key::T));
    assert!(
        app.editor.body_fold.titles_only,
        "Cmd/Ctrl+Shift+T 应折叠正文（只留标题）"
    );
    run_real_frame(&ctx, &mut app, &mut frame, press(egui::Key::T));
    assert!(
        !app.editor.body_fold.titles_only,
        "再按 Cmd/Ctrl+Shift+T 应展开正文"
    );
}

/// 目录命令对齐参考页 toc()：少于两个一/二级标题时拒绝插入并提示；
/// 满足条件时插入 `[TOC]` 并把光标放到下方空段落，目录块立即处于渲染态。
#[test]
fn toc_command_requires_two_headings_and_keeps_toc_rendered() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();

    // 只有一个一级标题 + 一个三级标题：三级不显示，因此不足两个可显示的标题。
    app.doc = Document::new("# 一级标题\n\n### 三级标题\n\n正文", None);
    app.on_changed();
    app.execute(Command::Toc, &ctx);
    assert!(
        !app.doc.source().contains("[TOC]"),
        "标题不足时不应插入目录：{:?}",
        app.doc.source()
    );
    assert_eq!(app.status, "至少需要两个标题才能生成目录");

    // 一级 + 二级：插入 [TOC]，活动块移到目录下方，TOC 块本身不被当源码编辑。
    app.doc = Document::new("# 一级标题\n\n## 二级标题\n\n正文", None);
    app.on_changed();
    app.editor.active = 0;
    app.execute(Command::Toc, &ctx);
    assert!(
        app.doc.source().contains("[TOC]"),
        "有两个标题时应插入目录：{:?}",
        app.doc.source()
    );
    let toc_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Toc { .. }))
        .expect("应解析出 Toc 块");
    assert_ne!(
        app.editor.active, toc_idx,
        "目录块应保持渲染态而非源码编辑态"
    );
    assert_eq!(app.status, "目录");
}

/// 插入目录后继续给文章新增标题：大纲刷新后，目录卡片下一帧就实时多出该项，
/// 不需要重新插入目录。
#[test]
fn toc_live_updates_when_new_heading_is_added() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    // 目录放在正文段落后面：这样活动段落和目录条目同名时，也能用纵坐标判断
    // 「新标题」是否真的出现在目录卡片内部。
    app.doc = Document::new("# 一级标题\n\n## 二级标题\n\n新标题\n\n[TOC]", None);
    app.home = false;
    app.on_changed();
    app.editor.active = app
        .doc
        .blocks
        .iter()
        .position(|b| {
            matches!(b, crate::ast::Block::Paragraph { .. }) && b.plain().contains("新标题")
        })
        .expect("应找到正文段落「新标题」");
    app.editor.focus_req = Some(app.editor.active);
    let (before, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let toc_title_y = |shapes: &[egui::epaint::ClippedShape]| {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "目录" => Some(t.pos.y),
            _ => None,
        })
    };
    let toc_has_new = |shapes: &[egui::epaint::ClippedShape]| {
        let title_y = toc_title_y(shapes).expect("目录标题「目录」应可见");
        shapes.iter().any(|cs| {
            matches!(
                &cs.shape,
                egui::Shape::Text(t) if t.galley.text() == "新标题" && t.pos.y > title_y
            )
        })
    };
    assert!(!toc_has_new(&before), "新增标题前目录不应包含「新标题」");

    // 把末尾段落变成一级标题：Command::H1 → 文档改动 → on_changed 刷新 outline。
    app.execute(Command::H1, &ctx);
    assert!(
        app.outline
            .iter()
            .any(|it| it.level == 1 && it.title == "新标题"),
        "新增标题后大纲应立即包含它：{:?}",
        app.outline
    );
    let (after, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        toc_has_new(&after),
        "目录应实时渲染出新增的一级标题「新标题」"
    );
}

/// 目录右键菜单：折叠目录、展开全部三级标题、删除目录都能点中并生效。
#[test]
fn toc_context_menu_folds_expands_and_deletes() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("[TOC]\n\n# 一级标题\n\n## 二级标题\n\n### 三级小节", None);
    app.on_changed();
    let idx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Toc { .. }))
        .expect("应解析出 Toc 块");
    let pos = egui::pos2(120.0, 100.0);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));

    let frame = |app: &mut MarkdApp, events: Vec<egui::Event>| {
        let ctx2 = ctx.clone();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |_root| app.toc_context_menu(&ctx2),
        );
        out.textures_delta.clear();
    };
    let click = |app: &mut MarkdApp, p: egui::Pos2| {
        frame(app, vec![egui::Event::PointerMoved(p)]);
        let btn = |pressed: bool| {
            vec![egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]
        };
        frame(app, btn(true));
        frame(app, btn(false));
    };
    let open_menu = |app: &mut MarkdApp| -> egui::Rect {
        app.toc_ctx_menu = Some((idx, pos));
        frame(app, Vec::new());
        ctx.memory(|m| m.area_rect(egui::Id::unique("toc_ctx_menu")))
            .expect("目录右键菜单应完成布局")
    };

    // 第一行：折叠目录。
    let menu = open_menu(&mut app);
    let fold_center = egui::pos2(menu.center().x, menu.top() + 82.0);
    click(&mut app, fold_center);
    assert!(
        markd_ui_render::render::toc_is_folded(&ctx, idx),
        "点击「折叠目录」后目录应进入折叠态"
    );
    assert!(app.toc_ctx_menu.is_none(), "点击菜单项后菜单应关闭");

    // 第二行：展开全部三级标题（同时把整卡展开）。
    let menu = open_menu(&mut app);
    let expand_center = egui::pos2(menu.center().x, menu.top() + 114.0);
    click(&mut app, expand_center);
    assert!(
        !markd_ui_render::render::toc_is_folded(&ctx, idx),
        "展开全部子标题时目录应恢复展开"
    );
    let (can_expand, can_collapse) =
        markd_ui_render::render::toc_children_fold_state(&ctx, idx, &app.outline);
    assert!(
        !can_expand && can_collapse,
        "全部三级标题展开后状态应为「可折叠、不可再展开」"
    );

    // 最后一行：删除目录（保底 30px 行高，距菜单底边 6 + 15）。
    let menu = open_menu(&mut app);
    let delete_center = egui::pos2(menu.center().x, menu.bottom() - 6.0 - 15.0);
    click(&mut app, delete_center);
    assert!(
        !app.doc
            .blocks
            .iter()
            .any(|b| matches!(b, crate::ast::Block::Toc { .. })),
        "点击「删除目录」后目录块应从文档移除：{:?}",
        app.doc.source()
    );
    assert_eq!(app.status, "已删除目录");
    assert!(app.toc_ctx_menu.is_none(), "删除后菜单应关闭");
}

/// 「视图 → 边距」：点击按钮弹出悬浮调节面板，三档预设可一键写入左右边距，
/// 「恢复默认」清掉显式边距回到自适应版心。
#[test]
fn toolbar_view_margin_button_opens_popup_and_applies_presets() {
    fn find_text(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            let _ = run_real_frame_stable_ext(ctx, app, frame, ev);
        }
        let _ = run_real_frame_stable_ext(ctx, app, frame, vec![]);
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.new_document();
    app.config.show_toolbar = true;
    app.toolbar_tab = ToolbarTab::View;
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let margin_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "边距" => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
        .expect("视图页应有「边距」按钮");

    click(&ctx, &mut app, &mut frame, margin_btn);
    assert!(app.margin_popup.is_some(), "点击边距按钮应打开调节面板");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        find_text(&shapes, "调整边距").is_some(),
        "边距面板应显示标题「调整边距」"
    );
    for label in ["左边距", "右边距", "紧凑", "标准", "宽松", "恢复默认"] {
        assert!(
            find_text(&shapes, label).is_some(),
            "边距面板应显示「{label}」"
        );
    }

    let compact = find_text(&shapes, "紧凑").expect("应有紧凑预设");
    click(&ctx, &mut app, &mut frame, compact);
    assert_eq!(app.config.editor_margin_left, Some(36.0));
    assert_eq!(app.config.editor_margin_right, Some(36.0));
    assert_eq!(app.editor.margin_left, Some(36.0));
    assert_eq!(app.editor.margin_right, Some(36.0));

    // 左边距行：数值胶囊宽 68、与右侧「+」按钮间距 6、按钮宽 28，
    // 所以「+」中心在数值文字中心右侧 34 + 6 + 14 = 54px。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let left_value = find_text(&shapes, "36 px").expect("左边距应显示 36 px");
    click(
        &ctx,
        &mut app,
        &mut frame,
        left_value + egui::vec2(54.0, 0.0),
    );
    assert_eq!(
        app.config.editor_margin_left,
        Some(40.0),
        "点「+」左边距应 +4"
    );
    assert_eq!(app.config.editor_margin_right, Some(36.0));
    assert_eq!(app.editor.margin_left, Some(40.0));

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let left_value = find_text(&shapes, "40 px").expect("左边距应更新为 40 px");
    click(
        &ctx,
        &mut app,
        &mut frame,
        left_value - egui::vec2(54.0, 0.0),
    );
    assert_eq!(
        app.config.editor_margin_left,
        Some(36.0),
        "点「−」左边距应 −4"
    );

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let reset = find_text(&shapes, "恢复默认").expect("应有恢复默认");
    click(&ctx, &mut app, &mut frame, reset);
    assert_eq!(app.config.editor_margin_left, None);
    assert_eq!(app.config.editor_margin_right, None);
}

/// 「视图 → 缩略图」：按钮紧挨「边距」，两者收在同一个与左侧大字盒同款的
/// 胶囊里；点击切换 `Config.show_minimap` 并同步到编辑器，连续点击可开/关。
#[test]
fn toolbar_view_minimap_button_sits_beside_margin_in_same_capsule() {
    fn toolbar_label(shapes: &[egui::epaint::ClippedShape], label: &str) -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("视图页应有「{label}」按钮"))
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            let _ = run_real_frame_stable_ext(ctx, app, frame, ev);
        }
        let _ = run_real_frame_stable_ext(ctx, app, frame, vec![]);
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.new_document();
    app.config.show_toolbar = true;
    app.toolbar_tab = ToolbarTab::View;
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    let margin = toolbar_label(&shapes, "边距");
    let minimap = toolbar_label(&shapes, "缩略图");
    // 两个按钮紧挨着、同一行：文字中心距正好是盒子宽 + 组内间距。
    assert!(
        (minimap.x - margin.x - (TOOLBOX_WIDTH + TOOL_GROUP_INNER_GAP)).abs() < 2.0,
        "缩略图应紧挨在边距右侧：margin={margin:?} minimap={minimap:?}"
    );
    assert!((minimap.y - margin.y).abs() < 0.5, "缩略图与边距应在同一行");

    // 视图页应有且仅有两个同款胶囊：左侧 6 个（五种模式 + 全屏），右侧 4 个（边距 + 缩略图 + 状态栏 + 滚动同步）。
    let capsules: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if r.corner_radius.nw == TOOL_GROUP_RADIUS
                    && (r.rect.height() - (TOOLBOX_HEIGHT + 2.0 * TOOL_GROUP_PAD_Y)).abs()
                        < 0.5
                    && r.rect.min.y > TITLEBAR_HEIGHT
                    && r.rect.bottom() <= TITLEBAR_HEIGHT + TOOLBAR_HEIGHT =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    assert_eq!(capsules.len(), 2, "视图页应分为两个分组胶囊：{capsules:?}");
    let left_cap = capsules
        .iter()
        .find(|r| {
            (r.width()
                - (6.0 * TOOLBOX_WIDTH + 5.0 * TOOL_GROUP_INNER_GAP + 2.0 * TOOL_GROUP_PAD_X))
                .abs()
                < 1.0
        })
        .expect("左侧胶囊应包住 6 个盒子");
    let statusbar = toolbar_label(&shapes, "状态栏");
    let scroll_sync = toolbar_label(&shapes, "滚动同步");
    assert!(
        (statusbar.x - minimap.x - (TOOLBOX_WIDTH + TOOL_GROUP_INNER_GAP)).abs() < 2.0,
        "状态栏应紧挨在缩略图右侧：minimap={minimap:?} statusbar={statusbar:?}"
    );
    assert!(
        (statusbar.y - minimap.y).abs() < 0.5,
        "状态栏与缩略图应在同一行"
    );
    assert!(
        (scroll_sync.x - statusbar.x - (TOOLBOX_WIDTH + TOOL_GROUP_INNER_GAP)).abs() < 2.0,
        "滚动同步应紧挨在状态栏右侧：statusbar={statusbar:?} scroll_sync={scroll_sync:?}"
    );
    assert!(
        (scroll_sync.y - statusbar.y).abs() < 0.5,
        "滚动同步与状态栏应在同一行"
    );
    let right_cap = capsules
        .iter()
        .find(|r| {
            (r.width()
                - (4.0 * TOOLBOX_WIDTH + 3.0 * TOOL_GROUP_INNER_GAP + 2.0 * TOOL_GROUP_PAD_X))
                .abs()
                < 1.0
        })
        .expect("右侧胶囊应包住 4 个盒子（边距 + 缩略图 + 状态栏 + 滚动同步）");
    assert!(left_cap.right() < right_cap.left(), "左右两组胶囊不能重叠");
    assert!(
        right_cap.left() < margin.x
            && minimap.x < right_cap.right()
            && statusbar.x < right_cap.right()
            && scroll_sync.x < right_cap.right(),
        "边距、缩略图、状态栏与滚动同步都应落在右侧同一个胶囊里：cap={right_cap:?} margin={margin:?} minimap={minimap:?} statusbar={statusbar:?} scroll_sync={scroll_sync:?}"
    );

    click(&ctx, &mut app, &mut frame, minimap);
    assert!(app.config.show_minimap, "点击缩略图应开启配置项");
    assert!(app.editor.show_minimap, "开启后编辑器应显示缩略图");
    assert!(app.status.contains("缩略图"), "状态栏应提示缩略图已开启");

    click(&ctx, &mut app, &mut frame, minimap);
    assert!(!app.config.show_minimap, "再次点击应关闭缩略图");
    assert!(!app.editor.show_minimap);
}

/// 「视图 → 滚动同步」：默认保持同步；点击按钮弹出两个选项，
/// 点「保持不同步」写入配置并提示，再点「保持同步」恢复默认；
/// 弹层只属于视图页，切换选项卡时自动收起。
#[test]
fn toolbar_view_scroll_sync_popup_defaults_to_synced_and_switches() {
    fn find_text(shapes: &[egui::epaint::ClippedShape], label: &str) -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("应显示「{label}」"))
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            let _ = run_real_frame_stable_ext(ctx, app, frame, ev);
        }
        let _ = run_real_frame_stable_ext(ctx, app, frame, vec![]);
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.new_document();
    app.config.show_toolbar = true;
    app.toolbar_tab = ToolbarTab::View;
    let mut frame = eframe::Frame::_new_kittest();

    assert!(app.config.scroll_sync, "默认应保持同步");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let sync_btn = find_text(&shapes, "滚动同步");
    click(&ctx, &mut app, &mut frame, sync_btn);
    assert!(
        app.scroll_sync_popup.is_some(),
        "点击滚动同步应打开双选项面板"
    );

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(find_text(&shapes, "保持同步").y > 0.0);
    assert!(find_text(&shapes, "保持不同步").y > 0.0);
    assert!(
        shapes.iter().any(
            |cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == "当前：保持同步")
        ),
        "默认选中项应显示为保持同步"
    );

    let off = find_text(&shapes, "保持不同步");
    click(&ctx, &mut app, &mut frame, off);
    assert!(!app.config.scroll_sync, "点保持不同步应关闭同步");
    assert!(app.scroll_sync_popup.is_none(), "选择后面板应收起");
    assert!(
        app.status.contains("保持不同步"),
        "状态栏应提示已保持不同步"
    );

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let sync_btn = find_text(&shapes, "滚动同步");
    click(&ctx, &mut app, &mut frame, sync_btn);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        shapes.iter().any(
            |cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == "当前：保持不同步")
        ),
        "重新打开面板应显示当前为保持不同步"
    );
    let on = find_text(&shapes, "保持同步");
    click(&ctx, &mut app, &mut frame, on);
    assert!(app.config.scroll_sync, "点保持同步应恢复默认");
    assert!(app.scroll_sync_popup.is_none());
    assert!(app.status.contains("保持同步"));

    // 打开面板后切到别的选项卡：弹层必须收起，不能悬在新选项卡上。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let sync_btn = find_text(&shapes, "滚动同步");
    click(&ctx, &mut app, &mut frame, sync_btn);
    assert!(app.scroll_sync_popup.is_some());
    app.toolbar_tab = ToolbarTab::Start;
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        app.scroll_sync_popup.is_none(),
        "切换选项卡后滚动同步面板应收起"
    );
}

/// 缩略图面板：点击 / 拖动右侧面板直接跳转正文偏移，且不穿透触发空白点击或改活动块；
/// 源码模式下同样显示并可通过缩略图跳转。
#[test]
fn editor_minimap_click_and_drag_jump_scroll_without_blank_click() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut src = String::new();
    for i in 0..300 {
        src.push_str(&format!(
            "- 条目 {i}：用于验证右侧文档缩略图的点击与拖动跳转。\n"
        ));
    }
    app.doc = Document::new(&src, None);
    app.outline = app.doc.outline();
    app.config.show_minimap = true;
    app.editor.active = 0;
    let blocks_before = app.doc.blocks.len();
    let source_before = app.doc.source();
    let mut frame = eframe::Frame::_new_kittest();
    let away = egui::pos2(350.0, 420.0);
    for _ in 0..4 {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(away)],
        );
    }
    let panel = app
        .editor
        .last_minimap_rect
        .expect("开启缩略图后应在编辑区右侧画出面板");
    assert!(
        panel.right() > 1200.0 && panel.width() <= 62.5 && panel.height() > 300.0,
        "缩略图应贴在编辑区右侧且足够高：{panel:?}"
    );
    assert_eq!(app.editor.scroll_offset, 0.0, "初始在文档顶部");

    // 点击面板下方 → 视口跳到文档后段，且不穿透成正文空白点击 / 不移动活动块。
    let low = egui::pos2(panel.center().x, panel.top() + panel.height() * 0.82);
    for ev in [
        vec![egui::Event::PointerMoved(low)],
        vec![egui::Event::PointerMoved(low), pointer_button(low, true)],
        vec![egui::Event::PointerMoved(low), pointer_button(low, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(away)],
    );
    let after_click = app.editor.scroll_offset;
    assert!(
        after_click > 400.0,
        "点击缩略图下方应跳转到后段，实际偏移 {after_click}"
    );
    assert_eq!(app.editor.active, 0, "点击缩略图不穿透到正文、不改变活动块");
    assert_eq!(app.doc.blocks.len(), blocks_before, "缩略图点击不应插入块");
    assert_eq!(app.doc.source(), source_before, "缩略图点击不应改动文档");

    // 按住面板上部拖动到下部 → 偏移继续跟着变大。
    let high = egui::pos2(panel.center().x, panel.top() + panel.height() * 0.22);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(high), pointer_button(high, true)],
    );
    for frac in [0.35, 0.55, 0.78, 0.9] {
        let p = egui::pos2(panel.center().x, panel.top() + panel.height() * frac);
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(p)],
        );
    }
    let end = egui::pos2(panel.center().x, panel.top() + panel.height() * 0.9);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(end),
            pointer_button(end, false),
            egui::Event::PointerMoved(away),
        ],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(away)],
    );
    let after_drag = app.editor.scroll_offset;
    assert!(
        after_drag > after_click + 100.0,
        "向下拖动缩略图应继续跳到更后面：click={after_click} drag={after_drag}"
    );
    assert_eq!(app.editor.active, 0, "拖动缩略图不改变活动块");

    // 源码模式：缩略图同样显示，点击可跳转。
    app.config.source_mode = true;
    app.config.show_minimap = true;
    for _ in 0..4 {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(away)],
        );
    }
    let source_panel = app
        .editor
        .last_minimap_rect
        .expect("源码模式也应画出缩略图面板");
    let top = egui::pos2(source_panel.center().x, source_panel.top() + 12.0);
    for ev in [
        vec![egui::Event::PointerMoved(top)],
        vec![egui::Event::PointerMoved(top), pointer_button(top, true)],
        vec![egui::Event::PointerMoved(top), pointer_button(top, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(away)],
    );
    assert!(
        app.editor.scroll_offset < after_drag,
        "源码模式下点击缩略图顶部应回到文档前段：before={after_drag} after={}",
        app.editor.scroll_offset
    );
}

/// 「视图 → 状态栏」：默认显示底部状态栏，并展示光标行列与消息通知铃铛；
/// 点击工具条按钮隐藏状态栏，再点恢复。
#[test]
fn toolbar_statusbar_toggles_bottom_bar_with_cursor_and_notifications() {
    fn label_pos(
        shapes: &[egui::epaint::ClippedShape],
        label: &str,
        bottom_only: bool,
    ) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                let ok = if bottom_only {
                    p.y > 700.0
                } else {
                    p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT
                };
                ok.then_some(p)
            }
            _ => None,
        })
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            let _ = run_real_frame_stable_ext(ctx, app, frame, ev);
        }
        let _ = run_real_frame_stable_ext(ctx, app, frame, vec![]);
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.new_document();
    app.config.show_toolbar = true;
    app.toolbar_tab = ToolbarTab::View;
    app.doc = Document::new("第一行\n第二行", None);
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    // 光标放在第二行「第」后面：0 基字符下标 5（第一行 3 字 + 换行 + 1 字）。
    app.editor.last_cursor = 5;
    app.editor.caret_req = Some((0, 5));
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    assert!(app.config.show_statusbar, "状态栏默认应显示");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let bell_id = egui::Id::unique(crate::app::status_notify::BUTTON_ID);
    assert!(
        label_pos(&shapes, "UTF-8", true).is_none()
            && label_pos(&shapes, "UTF-8 BOM", true).is_none(),
        "底部状态栏不应再显示文件编码文字"
    );
    assert!(
        ctx.read_response(bell_id).is_some(),
        "状态栏最右应显示消息通知铃铛按钮"
    );
    assert!(
        label_pos(&shapes, "行 2，列 2", true).is_some(),
        "状态栏应显示光标行列位置「行 2，列 2」，实际 cursor=({}, {})，底部文字={:?}",
        app.editor.cursor_line,
        app.editor.cursor_col,
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.pos.y > 700.0 => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
    );
    let status_btn = label_pos(&shapes, "状态栏", false).expect("视图页应有「状态栏」按钮");

    click(&ctx, &mut app, &mut frame, status_btn);
    assert!(!app.config.show_statusbar, "点击应关闭状态栏显示");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        label_pos(&shapes, "UTF-8", true).is_none()
            && label_pos(&shapes, "行 2，列 2", true).is_none()
            && label_pos(&shapes, "源码", true).is_none()
            && ctx.read_response(bell_id).is_none(),
        "关闭后底部状态栏（含消息通知铃铛）应整体隐藏"
    );
    // 按钮仍在视图工具条原位，可再次点开。
    let status_btn = label_pos(&shapes, "状态栏", false).expect("状态栏隐藏后按钮仍应在工具条里");
    click(&ctx, &mut app, &mut frame, status_btn);
    assert!(app.config.show_statusbar, "再次点击应恢复状态栏");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        ctx.read_response(bell_id).is_some() && label_pos(&shapes, "行 2，列 2", true).is_some(),
        "恢复后状态栏应重新显示消息通知铃铛与光标行列"
    );

    // 源码模式：整篇一个 TextEdit，状态栏按全文行首表计算行列。
    app.config.source_mode = true;
    app.doc = Document::new("a\nbb\nccc", None);
    let tab_key = app.tabs[app.active].uid;
    let te_id = egui::Id::unique(("source_editor", tab_key));
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    ctx.memory_mut(|m| m.request_focus(te_id));
    let mut ts = egui::TextEdit::load_state(&ctx, te_id).unwrap_or_default();
    ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(
        egui::text::CCursor::new(4),
    )));
    ts.store(&ctx, te_id);
    for _ in 0..8 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let stored_cursor = egui::TextEdit::load_state(&ctx, te_id)
        .and_then(|ts| ts.cursor.char_range())
        .map(|r| r.primary.index.0);
    assert!(
        label_pos(&shapes, "行 2，列 3", true).is_some(),
        "源码模式状态栏应显示光标行列「行 2，列 3」，实际 cursor=({}, {}) te_cursor={:?} focused={:?}",
        app.editor.cursor_line,
        app.editor.cursor_col,
        stored_cursor,
        ctx.memory(|m| m.focused())
    );
}

#[test]
fn embed_dialog_indexes_current_doc_and_inserts_embed_card() {
    use crate::embed::EmbedKind;
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Insert;
    app.doc = Document::open("# 概览\n\n## 架构\n\n这里是架构正文。\n".to_string(), None);
    app.editor = EditorState::default();
    app.outline = app.doc.outline();
    let mut frame = eframe::Frame::_new_kittest();

    app.open_embed_dialog();
    assert!(app.embed_dialog.open);
    let docs = app.embed_index.docs.clone();
    assert!(!docs.is_empty(), "当前文档应进入块引用索引");
    let heading = docs[0]
        .items
        .iter()
        .find(|it| it.kind == EmbedKind::Heading && it.name.contains("架构"))
        .unwrap_or_else(|| {
            panic!(
                "应枚举出「架构」标题章节：docs={} items={:?}",
                docs.len(),
                docs[0]
                    .items
                    .iter()
                    .map(|i| (i.kind, i.name.clone(), i.id.clone()))
                    .collect::<Vec<_>>()
            )
        });
    assert_eq!(heading.syntax, "![[概览#架构]]");
    assert!(
        heading
            .blocks
            .iter()
            .any(|b| b.plain().contains("这里是架构正文")),
        "标题章节预览正文应包含章节正文"
    );
    assert!(
        !heading.blocks.iter().any(|b| b.plain().trim() == "架构"),
        "标题章节预览正文不应再包含标题自身"
    );

    // 弹窗真实跑一帧（搜索框、筛选、列表、预览、语法条、底部按钮都绘制）。
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.embed_dialog.open, "弹窗应保持打开等待确认");

    // 在当前标题块后插入块引用；渲染层跑一帧不崩。
    app.insert_embed_syntax(&heading.syntax);
    assert!(!app.embed_dialog.open);
    assert!(app.doc.source().contains("![[概览#架构]]"));
    let embed_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| b.source().trim() == "![[概览#架构]]")
        .expect("块引用应作为独立块插入");
    app.embed_index_dirty = false;
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);

    // 卡片删除动作：整块移除。
    app.remove_embed_block(embed_idx);
    assert!(
        !app.doc.source().contains("![[概览#架构]]"),
        "删除卡片后源码里不应再保留块引用语法"
    );

    // 索引里能按文档名 + 标题查到位置（「查看来源」依赖它）。
    app.refresh_embed_index();
    assert!(
        app.embed_index.locations.contains_key("概览#架构"),
        "标题引用应登记到 locations"
    );

    // 空段落上插入：直接替换空段落而不留下多余空行。
    app.doc = Document::open(String::new(), None);
    app.editor = EditorState::default();
    app.insert_embed_syntax(&heading.syntax);
    assert_eq!(app.doc.source().trim(), "![[概览#架构]]");
}

/// 块嵌入弹窗的搜索框：占位文字必须与 34pt 搜索框垂直居中，不能贴到顶部。
#[test]
fn embed_dialog_search_placeholder_is_vertically_centered() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::open("# 概览\n\n正文。\n".to_string(), None);
    app.open_embed_dialog();
    for _ in 0..2 {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    fn walk(
        shape: &egui::Shape,
        rects: &mut Vec<egui::Rect>,
        texts: &mut Vec<(String, egui::Pos2, egui::Vec2)>,
    ) {
        match shape {
            egui::Shape::Rect(r) => rects.push(r.rect),
            egui::Shape::Text(t) => {
                texts.push((t.galley.text().to_string(), t.pos, t.galley.size()))
            }
            egui::Shape::Vec(v) => {
                for s in v {
                    walk(s, rects, texts);
                }
            }
            _ => {}
        }
    }
    let mut rects = Vec::new();
    let mut texts = Vec::new();
    for cs in &shapes {
        walk(&cs.shape, &mut rects, &mut texts);
    }
    let search = rects
        .iter()
        .find(|r| (r.width() - 248.0).abs() < 2.0 && (r.height() - 34.0).abs() < 0.5)
        .expect("块嵌入弹窗应绘制 248×34 的搜索框");
    let (_, pos, size) = texts
        .iter()
        .find(|(text, _, _)| text.contains("搜索块名称"))
        .expect("空查询时应绘制搜索占位文字");
    let text_center = pos.y + size.y * 0.5;
    assert!(
        (text_center - search.center().y).abs() <= 1.0,
        "搜索占位文字应与搜索框垂直居中：search={search:?}, text_center={text_center}"
    );
}

#[test]
fn toolbar_insert_embed_button_sits_between_link_and_anchor_and_opens_picker() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Insert;
    app.doc = Document::open("# 概览\n\n## 架构\n\n正文。\n".to_string(), None);
    let mut frame = eframe::Frame::_new_kittest();
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            // macOS 用原生菜单栏，Linux / Windows 在标题栏下方还有应用内「文件」菜单；
            // 只认工具条区域（y > 45）里的文字，避免命中菜单项。
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > 45.0).then_some(p)
            }
            _ => None,
        })
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let mut rects: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                    && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    rects.sort_by(|a, b| a.left().total_cmp(&b.left()));
    assert_eq!(rects.len(), 18, "插入页含块嵌入/块引用共 18 个工具盒");
    // 分组：图片 / 书签 / 标签 / 表情 / 视频 / 文件；超链接 / 块嵌入 / 块引用 / 锚点 / 脚注；…
    let p = label_pos(&shapes, "块嵌入").expect("插入页应有「块嵌入」盒子");
    let p = rects
        .iter()
        .find(|r| r.contains(p))
        .map(|r| r.center())
        .expect("「块嵌入」文字应落在工具盒内");
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p)],
    );
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![pointer_button(p, true)]);
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![pointer_button(p, false)]);
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.embed_dialog.open, "点击「块嵌入」应打开块嵌入选择弹窗");
    assert!(!app.embed_dialog.block_ref, "块嵌入弹窗不应处于块引用模式");
    // 关闭后点击「块引用」：同一选择器切到块引用模式。
    app.embed_dialog.open = false;
    let p = label_pos(&shapes, "块引用").expect("插入页应有「块引用」盒子");
    let p = rects
        .iter()
        .find(|r| r.contains(p))
        .map(|r| r.center())
        .expect("「块引用」文字应落在工具盒内");
    let _ = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p)],
    );
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![pointer_button(p, true)]);
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![pointer_button(p, false)]);
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.embed_dialog.open, "点击「块引用」应打开块引用选择弹窗");
    assert!(app.embed_dialog.block_ref, "块引用弹窗应处于块引用模式");
}

/// 插入页分组与顺序：引用/定位五件套（超链接、块嵌入、块引用、锚点、脚注）同组，
/// 文件紧跟在视频后面，批注/目录留在内容提示前一组。
#[test]
fn toolbar_insert_groups_link_refs_together_and_file_follows_video() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Insert;
    let mut frame = eframe::Frame::_new_kittest();
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            // macOS 用原生菜单栏，Linux / Windows 在标题栏下方还有应用内「文件」菜单；
            // 只认工具条区域（y > 45）里的文字，避免命中菜单项。
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > 45.0).then_some(p)
            }
            _ => None,
        })
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let order = [
        "图片",
        "书签",
        "标签",
        "表情",
        "视频",
        "文件",
        "超链接",
        "块嵌入",
        "块引用",
        "锚点",
        "脚注",
        "表格",
        "活表",
        "分隔线",
        "换行",
        "批注",
        "内容提示",
        "目录",
    ];
    let pts: Vec<(f32, f32, &str)> = order
        .iter()
        .map(|label| {
            let p =
                label_pos(&shapes, label).unwrap_or_else(|| panic!("插入页缺少「{label}」按钮"));
            (p.y, p.x, *label)
        })
        .collect();
    // Linux 下中文字体度量不同可能让按钮换行；按行（y 容差 6px）再按 x 排，
    // 仍严格校验视觉逻辑顺序，而不绑定「必须全部挤在同一行」。
    let mut rows: Vec<Vec<(f32, f32, &str)>> = Vec::new();
    for pt in pts {
        if let Some(row) = rows.iter_mut().find(|r| (r[0].0 - pt.0).abs() < 6.0) {
            row.push(pt);
        } else {
            rows.push(vec![pt]);
        }
    }
    rows.sort_by(|a, b| a[0].0.total_cmp(&b[0].0));
    let actual: Vec<&str> = rows
        .into_iter()
        .flat_map(|mut row| {
            row.sort_by(|a, b| a.1.total_cmp(&b.1));
            row.into_iter()
                .map(|(_, _, label)| label)
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(actual, order, "插入页按钮视觉顺序应与分组一致");
}

/// 插入 → 块引用：弹窗确认得到 `[[文档#目标]]`，插到光标处成为可跳转引用，
/// 并在全文索引里自动收录反向引用、计入引用次数。
#[test]
fn block_ref_button_inserts_reference_and_counts_backlink() {
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("目标段落\n\n插入位置", None);
    app.editor.active = 1;
    app.toolbar_tab = ToolbarTab::Insert;
    // 无路径、无标题的文档在索引里显示为「未命名文档」。
    let name = "未命名文档".to_string();
    let target = format!("^{}", app.doc.block_id(0));
    let syntax = format!("[[{name}#{target}]]");

    app.open_block_ref_dialog();
    assert!(app.embed_dialog.open && app.embed_dialog.block_ref);
    app.insert_block_ref_syntax(&syntax);

    assert!(
        app.doc.source().contains(&syntax),
        "应把块引用插进光标所在段落: {:?}",
        app.doc.source()
    );
    assert!(!app.embed_dialog.open, "确认插入后弹窗应关闭");
    app.refresh_embed_index();
    let links = app.embed_index.backlinks_for(&name, &target);
    assert_eq!(links.len(), 1, "应自动收录一条反向引用: {links:?}");
    assert_eq!(links[0].syntax, syntax);
    assert!(app.embed_index.reference_count() >= 1);
}
