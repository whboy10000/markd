//! 架构图弹窗测试：插入表格、模板、公式、超链接与图片。
use super::super::super::harness::*;
use super::super::super::*;

#[test]
fn architecture_insert_table_via_dialog() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    // 找到「表格」按钮标签中心并点击。
    let table_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "表格" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应找到表格按钮");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(table_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(table_btn, false)],
    );
    assert!(
        app.architecture_dialog.table_dialog.is_some(),
        "点击表格按钮应打开输入行列弹窗"
    );

    // 弹窗默认 5 行 3 列；跑几帧让窗口渲染，点击「确定」。
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let confirm_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "确定" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("弹窗应有「确定」按钮");
    let before = app.architecture_dialog.graph.nodes().count();
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(confirm_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(confirm_btn, false)],
    );

    assert!(
        app.architecture_dialog.table_dialog.is_none(),
        "确定后弹窗应关闭"
    );
    assert_eq!(
        app.architecture_dialog.graph.nodes().count(),
        before + 1,
        "确定后应新增一个表格节点"
    );
    let has_table = app
        .architecture_dialog
        .graph
        .nodes()
        .any(|(_, n)| n.table.is_some());
    assert!(has_table, "新增节点应是表格");
    let table = app
        .architecture_dialog
        .graph
        .nodes()
        .find_map(|(_, n)| n.table.clone())
        .unwrap();
    assert_eq!((table.rows, table.cols), (5, 3));
}
#[test]
fn architecture_double_click_table_cell_edits_and_commits() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        d.graph.add_table(egui::vec2(100.0, 100.0), 5, 3);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;

    // 表格节点：pos=(100,100) size=(390,220)，5 行 3 列 → 每格 130×44。
    // 双击第 0 行第 1 列中心：world=(100+130*1.5, 100+22)=(295,122)。
    let cell_world = egui::vec2(295.0, 122.0);
    let target = egui::pos2(
        min.x + pan.x + cell_world.x * zoom,
        min.y + pan.y + cell_world.y * zoom,
    );
    for _ in 0..2 {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(target)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![pointer_button(target, true)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![pointer_button(target, false)],
        );
    }

    let info = app.architecture_dialog.canvas.editing_cell_info();
    assert!(info.is_some(), "双击表格单元格应进入单元格编辑态");
    let (_, row, col, _) = info.unwrap();
    assert_eq!((row, col), (0, 1), "应命中第 0 行第 1 列");

    // 输入文字并提交（Enter）。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("表头".to_string())],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );

    let table = app
        .architecture_dialog
        .graph
        .nodes()
        .find_map(|(_, n)| n.table.clone())
        .unwrap();
    assert_eq!(table.cell(0, 1), "表头", "文字应写回对应单元格");
    assert_eq!(table.cell(0, 0), "", "其它单元格不应受影响");
}
#[test]
fn architecture_template_button_opens_browser_dialog() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let template_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "模板" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应找到模板按钮");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(template_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(template_btn, false)],
    );

    assert!(
        app.architecture_dialog.template_dialog,
        "点击模板按钮应打开模板选择弹窗"
    );
    let has_text = |shapes: &[egui::epaint::ClippedShape], needle: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    let find_text = |shapes: &[egui::epaint::ClippedShape], needle: &str| {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == needle => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    assert!(has_text(&shapes, "插入模板"), "弹窗应显示标题");
    assert!(has_text(&shapes, "推荐模板"), "左栏应有分类");
    assert!(has_text(&shapes, "社区精选"), "左栏应有社区精选");
    assert!(
        has_text(&shapes, "业务战略执行模型BEM"),
        "默认分类应展示示例卡片"
    );

    // 点击左栏「通用」展开并切到「流程图」。
    let general = find_text(&shapes, "通用").expect("应找到通用分类");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(general, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(general, false)],
    );
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    assert!(has_text(&shapes, "流程图"), "点击通用应展开子分类");
    assert!(
        has_text(&shapes, "审批流程图"),
        "点击分类后应显示该分类的示例"
    );

    // 点击示例卡片：替换画布并关闭弹窗。
    let card = find_text(&shapes, "审批流程图").expect("应找到示例卡片标题");
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(card, true)]);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(card, false)],
    );
    assert!(
        !app.architecture_dialog.template_dialog,
        "选中模板后应关闭弹窗"
    );
    assert!(
        app.architecture_dialog.graph.node_count() >= 4,
        "应把模板节点写入画布"
    );
    assert!(
        app.architecture_dialog.image_notice.is_some(),
        "应提示已应用模板"
    );
}
#[test]
fn architecture_template_catalog_is_complete_and_parseable() {
    for cat in crate::app::dialogs::architecture::template_debug_categories() {
        assert!(!cat.1.is_empty(), "分类 {} 至少应有一个示例", cat.0);
        for (title, source) in cat.1 {
            let g = markd_ui_architecture::ArchitectureGraph::from_source(source);
            assert!(g.node_count() >= 2, "示例「{title}」应能解析出节点");
        }
    }
}
#[test]
fn architecture_formula_button_opens_source_preview_dialog() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let formula_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "公式" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应找到标签为「公式」的按钮");
    // 确认不再显示旧标签「LaTeX方程式」。
    assert!(
        !shapes.iter().any(
            |cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == "LaTeX方程式")
        ),
        "插入页签按钮不应再显示「LaTeX方程式」"
    );

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(formula_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(formula_btn, false)],
    );
    assert!(
        app.architecture_dialog.latex_dialog.is_some(),
        "点击公式按钮应打开源码+预览弹窗"
    );

    // 弹窗渲染出「LaTeX 源码」「预览」两个区域与插入按钮。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t.contains("LaTeX 源码")),
        "弹窗应有源码输入区"
    );
    assert!(texts.iter().any(|t| t.contains("预览")), "弹窗应有预览区");

    // 点「插入到画布」应生成节点。
    let insert_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "插入到画布" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("弹窗应有「插入到画布」按钮");
    let before = app.architecture_dialog.graph.nodes().count();
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(insert_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(insert_btn, false)],
    );
    assert!(
        app.architecture_dialog.latex_dialog.is_none(),
        "插入后弹窗应关闭"
    );
    assert_eq!(
        app.architecture_dialog.graph.nodes().count(),
        before + 1,
        "插入后应新增一个公式节点"
    );
    let (formula_id, formula_node) = app
        .architecture_dialog
        .graph
        .nodes()
        .last()
        .expect("应有公式节点");
    assert!(
        formula_node.is_formula(),
        "新节点应是公式节点而不是普通文本"
    );
    assert_eq!(
        formula_node.formula_source(),
        Some("E = mc^2"),
        "公式源码不应带 $$ 定界符"
    );
    assert!(
        formula_node.text.is_empty(),
        "公式节点的 text 不应再保存 $$...$$ 源码"
    );
    assert!(
        !formula_node.formula_source().unwrap().contains("$$"),
        "画布不应露出 $$ 源码"
    );

    // 画布帧里应出现公式排版出来的网格图元（RaTeX 字形轮廓），而不是只画文字源码。
    let (canvas_shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let has_mesh = canvas_shapes
        .iter()
        .any(|cs| matches!(cs.shape, egui::Shape::Mesh(_)));
    assert!(has_mesh, "画布应把公式渲染成矢量网格图元");

    // 重新打开公式节点：弹窗应带出源码并进入「编辑公式」模式，不再手动加 $$。
    app.architecture_dialog.open_formula_editor(formula_id);
    let state = app
        .architecture_dialog
        .latex_dialog
        .clone()
        .expect("应能打开已有公式节点");
    assert_eq!(state.node, Some(formula_id));
    assert_eq!(state.source, "E = mc^2");
}
#[test]
fn architecture_link_button_opens_input_dialog() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let link_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "链接" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应找到标签为「链接」的按钮");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(link_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(link_btn, false)],
    );
    assert!(
        app.architecture_dialog.link_dialog.is_some(),
        "点击链接按钮应打开链接输入窗"
    );

    // 输入链接文本。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("https://example.com/page".to_string())],
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let has_label = shapes.iter().any(
        |cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text().contains("链接地址")),
    );
    assert!(has_label, "弹窗应有「链接地址」输入区");

    let insert_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "确定" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("弹窗应有「确定」按钮");
    let before = app.architecture_dialog.graph.nodes().count();
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(insert_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(insert_btn, false)],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        app.architecture_dialog.link_dialog.is_none(),
        "插入后弹窗应关闭"
    );
    assert_eq!(
        app.architecture_dialog.graph.nodes().count(),
        before + 1,
        "插入后应新增一个节点"
    );
}
#[test]
fn architecture_link_dialog_inserts_current_input() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
    // 直接设定弹窗状态（绕过 TextEdit 焦点模拟），验证确定时用当前输入插入。
    app.architecture_dialog.link_dialog = Some("https://example.org/doc".to_string());
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "确定" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("弹窗应有「确定」按钮");
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(btn, true)]);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(btn, false)]);

    let has = app
        .architecture_dialog
        .graph
        .nodes()
        .any(|(_, n)| n.text == "https://example.org/doc");
    assert!(has, "确定后应把输入的链接插入为新节点文字");
    let has_link = app
        .architecture_dialog
        .graph
        .nodes()
        .any(|(_, n)| n.link.as_deref() == Some("https://example.org/doc"));
    assert!(has_link, "插入的链接节点应带上可跳转的 link 元数据");
}
#[test]
fn architecture_image_bottom_text_editing() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        // 用一个内嵌 SVG data URI（本地图片转 SVG 后的形态）建图片节点。
        let uri = "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSI0MCIgaGVpZ2h0PSIyMCI+PC9zdmc+";
        d.graph.add_image(egui::vec2(100.0, 100.0), uri, 0.5);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;

    // 图片节点 pos=(100,100) size=(260, 260*0.5+26=156)。底部文字区 y≈100+156-13=243。
    let target_world = egui::vec2(230.0, 243.0);
    let target = egui::pos2(
        min.x + pan.x + target_world.x * zoom,
        min.y + pan.y + target_world.y * zoom,
    );
    for _ in 0..2 {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(target)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![pointer_button(target, true)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![pointer_button(target, false)],
        );
    }
    assert!(
        app.architecture_dialog.canvas.editing_text_info().is_some(),
        "双击图片节点应进入文字编辑态"
    );

    // 输入文字并提交。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("河马".to_string())],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );

    let node = app.architecture_dialog.graph.nodes().next().unwrap().1;
    assert!(node.image.is_some(), "编辑后图片仍应保留");
    assert_eq!(node.text, "河马", "底部文字应写回 node.text");
}
#[test]
fn architecture_image_button_shows_two_source_options() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    // 找到「图片」按钮标签中心并点击。
    let image_btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "图片" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应找到图片按钮");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(image_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(image_btn, false)],
    );
    assert!(
        app.architecture_dialog.image_menu_open,
        "点击图片按钮应打开来源选择菜单"
    );

    // 菜单渲染出两个选项。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t.contains("上传本地图片")),
        "菜单应有「上传本地图片」选项"
    );
    assert!(
        texts.iter().any(|t| t.contains("上传网络图片")),
        "菜单应有「上传网络图片」选项"
    );
    // 引导用户优先选网络图片：带「推荐」标识、有引导语，且排在前面（y 更小）。
    assert!(
        texts.iter().any(|t| t.contains("上传网络图片（推荐）")),
        "网络图片选项应标注「推荐」"
    );
    assert!(
        texts.iter().any(|t| t.contains("推荐：上传到图床")),
        "菜单应有引导文字"
    );
    let y_of = |needle: &str| -> Option<f32> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) => Some(t.pos.y),
            _ => None,
        })
    };
    let net_y = y_of("上传网络图片（推荐）").expect("网络图片选项");
    let local_y = y_of("上传本地图片").expect("本地图片选项");
    assert!(
        net_y < local_y,
        "网络图片应排在本地图片前面引导用户：{net_y} vs {local_y}"
    );
}
#[test]
fn architecture_network_image_requires_host_config() {
    use crate::app::dialogs::architecture::validate_network_host;

    let mut config = crate::workspace::Config::default();
    // 默认未选图床平台 → 应提示去设置。
    let err = validate_network_host(&config).unwrap_err();
    assert!(
        err.contains("设置 → 图像 → 平台"),
        "未配置提示应指向设置：{err}"
    );

    // 选了平台但字段不全 → 应提示配置不完整。
    config.image_host = crate::image_host::ImageHostKind::Gitee;
    let err = validate_network_host(&config).unwrap_err();
    assert!(
        err.contains("配置不完整"),
        "字段不全应提示配置不完整：{err}"
    );
}
