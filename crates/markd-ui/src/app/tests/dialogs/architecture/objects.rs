//! 架构图弹窗测试：图表、地图、时间线与文本批注对象。
use super::super::super::harness::*;
use super::super::super::*;

#[test]
fn architecture_click_link_node_opens_in_browser() {
    use markd_ui_architecture::NodeShape;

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
        let id = d.graph.add_node(
            egui::vec2(120.0, 160.0),
            "https://example.com/click",
            NodeShape::Rounded,
        );
        if let Some(n) = d.graph.node_mut(id) {
            n.link = Some("https://example.com/click".to_string());
        }
    }

    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app
        .architecture_dialog
        .canvas
        .last_rect
        .expect("画布应完成布局");
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let node = app.architecture_dialog.graph.nodes().next().unwrap().1;
    let center = egui::pos2(
        min.x + pan.x + (node.pos.x + node.size.x / 2.0) * zoom,
        min.y + pan.y + (node.pos.y + node.size.y / 2.0) * zoom,
    );

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(center)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(center, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(center, false)],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    assert!(
        app.status.contains("已打开链接 https://example.com/click"),
        "单击链接节点应请求浏览器打开：{}",
        app.status
    );
}
#[test]
fn architecture_chart_button_opens_dropdown_with_two_options() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    let base_nodes = app.architecture_dialog.graph.node_count();

    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let chart_pos = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "图表" && t.pos.y > 100.0 => {
                Some(t.galley.rect.center() + t.pos.to_vec2())
            }
            _ => None,
        })
        .expect("插入页应渲染「图表」按钮文字");

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(chart_pos)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(chart_pos, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(chart_pos, false)],
    );
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        labels.iter().any(|l| l == "图示图表"),
        "下拉菜单应含「图示图表」：{labels:?}"
    );
    assert!(
        labels.iter().any(|l| l == "金融图表"),
        "下拉菜单应含「金融图表」：{labels:?}"
    );
    assert_eq!(
        app.architecture_dialog.graph.node_count(),
        base_nodes,
        "点击图表按钮本身不应插入节点"
    );
}
#[test]
fn architecture_chart_diagram_dialog_inserts_chart_node() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    let base_nodes = app.architecture_dialog.graph.node_count();

    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let text_pos = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label && t.pos.y > 100.0 => {
                Some(t.galley.rect.center() + t.pos.to_vec2())
            }
            _ => None,
        })
    };
    let chart_pos = text_pos(&shapes, "图表").expect("插入页应渲染「图表」按钮文字");
    let click = |app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
        run_real_frame_stable_ext(&ctx, app, frame, vec![egui::Event::PointerMoved(pos)]);
        run_real_frame_stable_ext(&ctx, app, frame, vec![pointer_button(pos, true)]);
        run_real_frame_stable_ext(&ctx, app, frame, vec![pointer_button(pos, false)]);
    };
    click(&mut app, &mut frame, chart_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let diagram_pos = text_pos(&shapes, "图示图表").expect("下拉菜单应出现「图示图表」");
    click(&mut app, &mut frame, diagram_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert!(
        app.architecture_dialog.chart_dialog.is_some(),
        "点击图示图表应打开图表弹窗"
    );
    assert!(
        app.architecture_dialog
            .chart_dialog
            .as_ref()
            .is_some_and(|d| d.node.is_none()),
        "弹窗应为新建图表状态"
    );
    let ok_pos = text_pos(&shapes, "确定").expect("图表弹窗应有「确定」按钮");
    click(&mut app, &mut frame, ok_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert!(
        app.architecture_dialog.chart_dialog.is_none(),
        "确定后应关闭图表弹窗"
    );
    assert_eq!(
        app.architecture_dialog.graph.node_count(),
        base_nodes + 1,
        "确定后画布应新增一个图表节点"
    );
    assert!(
        app.architecture_dialog
            .graph
            .nodes()
            .any(|(_, n)| n.chart.is_some()),
        "新增节点应带 chart 数据"
    );
    let _ = shapes;
}
#[test]
fn architecture_finance_chart_template_opens_prefilled_dialog() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;

    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let find_text = |shapes: &[egui::epaint::ClippedShape], needle: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) && t.pos.y > 100.0 => {
                Some(t.galley.rect.center() + t.pos.to_vec2())
            }
            _ => None,
        })
    };
    let click = |app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
        run_real_frame_stable_ext(&ctx, app, frame, vec![egui::Event::PointerMoved(pos)]);
        run_real_frame_stable_ext(&ctx, app, frame, vec![pointer_button(pos, true)]);
        run_real_frame_stable_ext(&ctx, app, frame, vec![pointer_button(pos, false)]);
    };
    let chart_pos = find_text(&shapes, "图表").expect("插入页应渲染「图表」按钮文字");
    // 找到的可能是「图表」按钮或其它含"图表"的文字，优先精确匹配按钮。
    let exact_chart = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "图表" && t.pos.y > 100.0 => {
                Some(t.galley.rect.center() + t.pos.to_vec2())
            }
            _ => None,
        })
        .unwrap_or(chart_pos);
    click(&mut app, &mut frame, exact_chart);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let finance_pos = find_text(&shapes, "金融图表").expect("下拉菜单应出现「金融图表」");
    click(&mut app, &mut frame, finance_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert!(
        app.architecture_dialog.finance_dialog,
        "点击金融图表应打开模板弹窗"
    );
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        labels.iter().any(|l| l.contains("金融图表模板")),
        "模板弹窗标题应出现：{labels:?}"
    );
    let renko_pos = find_text(&shapes, "Renko 砖形图").expect("模板列表应含 Renko 砖形图");
    click(&mut app, &mut frame, renko_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert!(
        !app.architecture_dialog.finance_dialog,
        "选模板后应关闭模板弹窗"
    );
    let dialog = app
        .architecture_dialog
        .chart_dialog
        .as_ref()
        .expect("选模板后应打开图表弹窗");
    assert_eq!(dialog.kind, markd_ui_architecture::ChartKind::Renko);
    assert!(dialog.node.is_none(), "模板应为新建图表");
    assert!(!dialog.data.is_empty(), "模板应预填示例数据");
    let _ = shapes;
}
#[test]
fn architecture_map_button_opens_dialog_and_inserts_map_node() {
    use markd_ui_architecture::MapCategory;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    let base_nodes = app.architecture_dialog.graph.node_count();

    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let find_text = |shapes: &[egui::epaint::ClippedShape], needle: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == needle => {
                Some(t.galley.rect.center() + t.pos.to_vec2())
            }
            _ => None,
        })
    };
    let click = |app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
        run_real_frame_stable_ext(&ctx, app, frame, vec![egui::Event::PointerMoved(pos)]);
        run_real_frame_stable_ext(&ctx, app, frame, vec![pointer_button(pos, true)]);
        run_real_frame_stable_ext(&ctx, app, frame, vec![pointer_button(pos, false)]);
    };
    let map_pos = find_text(&shapes, "地图").expect("插入页应渲染「地图」按钮文字");
    click(&mut app, &mut frame, map_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert!(
        app.architecture_dialog.map_dialog.is_some(),
        "点击地图按钮应打开地图选择弹窗"
    );
    for cat in MapCategory::ALL {
        assert!(
            find_text(&shapes, cat.label()).is_some(),
            "地图弹窗左侧应有「{}」分类",
            cat.label()
        );
    }
    let city_pos = find_text(&shapes, "中国城市").expect("应有中国城市分类");
    click(&mut app, &mut frame, city_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert_eq!(
        app.architecture_dialog
            .map_dialog
            .as_ref()
            .map(|d| d.category),
        Some(MapCategory::ChinaCity)
    );
    // 「插入」同时是 Ribbon 页签名，弹窗在更上层（后绘制），取最后一个匹配。
    let insert_pos = shapes
        .iter()
        .rev()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "插入" => {
                Some(t.galley.rect.center() + t.pos.to_vec2())
            }
            _ => None,
        })
        .expect("地图弹窗应有插入按钮");
    click(&mut app, &mut frame, insert_pos);
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert!(
        app.architecture_dialog.map_dialog.is_none(),
        "插入后应关闭地图弹窗"
    );
    assert_eq!(
        app.architecture_dialog.graph.node_count(),
        base_nodes + 1,
        "插入后画布应新增一个地图节点"
    );
    assert!(
        app.architecture_dialog
            .graph
            .nodes()
            .any(|(_, n)| n.map.is_some()),
        "新增节点应带 map 数据"
    );
    let _ = shapes;
}
#[test]
fn architecture_timeline_button_opens_template_dialog_and_inserts_vertical_template() {
    use markd_ui_architecture::ArchitectureGraph;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = ArchitectureGraph::new();

    let text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };

    let mut btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if let Some(r) = text_rect(&shapes, "时间线") {
            btn = Some(r);
        }
    }
    let btn = btn.expect("插入页应能找到「时间线」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        app.architecture_dialog.timeline_dialog.is_some(),
        "点击时间线应打开模板弹窗"
    );
    assert!(text_rect(&shapes, "插入时间线").is_some());
    assert!(text_rect(&shapes, "水平时间线").is_some());
    assert!(text_rect(&shapes, "垂直时间线").is_some());
    assert!(text_rect(&shapes, "同时打开时间线相关图库").is_some());

    // 点击「垂直时间线」第一张卡片（标题下方 8px 间距 + 半张卡片高度）。
    let v_heading = text_rect(&shapes, "垂直时间线").expect("应有垂直时间线分组标题");
    let card = egui::pos2(v_heading.left() + 151.0, v_heading.bottom() + 8.0 + 64.0);
    click_at(&ctx, &mut app, &mut frame, card);
    assert_eq!(
        app.architecture_dialog
            .timeline_dialog
            .as_ref()
            .map(|s| s.selected),
        Some(crate::app::dialogs::architecture::TimelineTemplate::VerticalPlain),
        "点击垂直时间线第一张卡片应选中经典垂直时间线"
    );

    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let ok = text_rect(&shapes, "确定").expect("应有确定按钮");
    click_at(&ctx, &mut app, &mut frame, ok.center());
    assert!(
        app.architecture_dialog.timeline_dialog.is_none(),
        "确定后应关闭弹窗"
    );
    let graph = &app.architecture_dialog.graph;
    assert!(
        graph.node_count() >= 7,
        "垂直时间线应插入轴点、日期与说明节点"
    );
    assert!(graph.edge_count() >= 2, "垂直时间线轴点之间应有连接线");
    assert!(
        graph.nodes().any(|(_, n)| n.text == "2024"),
        "应插入垂直时间线模板的年份内容"
    );
    assert!(
        app.architecture_dialog.library_open,
        "默认勾选时应打开时间线相关图库"
    );
}
#[test]
fn architecture_timeline_templates_survive_source_roundtrip() {
    use markd_ui_architecture::ArchitectureGraph;
    for template in crate::app::dialogs::architecture::TimelineTemplate::ALL_HORIZONTAL
        .into_iter()
        .chain(crate::app::dialogs::architecture::TimelineTemplate::ALL_VERTICAL)
    {
        let graph = template.build_graph();
        assert!(
            graph.node_count() >= 8,
            "{:?} 应包含多个排好版的节点",
            template
        );
        assert!(graph.edge_count() >= 2, "{:?} 应包含连接线", template);
        let source = graph.to_source();
        let parsed = ArchitectureGraph::from_source(&source);
        assert_eq!(
            parsed.node_count(),
            graph.node_count(),
            "{:?} 节点往返丢失",
            template
        );
        assert_eq!(
            parsed.edge_count(),
            graph.edge_count(),
            "{:?} 连线往返丢失",
            template
        );
    }
}
#[test]
fn architecture_vector_text_button_opens_dialog_and_inserts_styled_text() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = ArchitectureGraph::new();

    let text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };

    let mut btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if let Some(r) = text_rect(&shapes, "矢量文本") {
            btn = Some(r);
        }
    }
    let btn = btn.expect("插入页应能找到「矢量文本」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        app.architecture_dialog.vector_text_dialog.is_some(),
        "点击矢量文本应打开弹窗"
    );
    assert!(text_rect(&shapes, "添加矢量文本").is_some());
    assert!(text_rect(&shapes, "添加文本").is_some());
    for label in ["B", "I", "U", "X²", "X₂", "取消", "确定"] {
        assert!(
            text_rect(&shapes, label).is_some(),
            "矢量文本弹窗应显示「{label}」控件"
        );
    }

    // 输入框打开后自动聚焦，直接输入文字。
    run_real_frame_stable_ext_with_width(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("矢量文本测试".to_string())],
        1600.0,
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert_eq!(
        app.architecture_dialog
            .vector_text_dialog
            .as_ref()
            .map(|s| s.text.as_str()),
        Some("矢量文本测试"),
        "输入框应接收键入的文字"
    );

    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let modal_text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> egui::Rect {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(egui::Rect::from_min_size(
                        t.pos + t.galley.rect.min.to_vec2(),
                        t.galley.rect.size(),
                    ))
                }
                _ => None,
            })
            .find(|r| r.center().y > 300.0)
            .unwrap_or_else(|| panic!("弹窗内应能找到「{label}」"))
    };
    for label in ["B", "U", "X²"] {
        let r = modal_text_rect(&shapes, label);
        click_at(&ctx, &mut app, &mut frame, r.center());
    }
    let state = app
        .architecture_dialog
        .vector_text_dialog
        .as_ref()
        .expect("点击字形按钮后弹窗仍打开");
    assert!(state.bold && state.underline && state.superscript && !state.subscript);

    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let ok = text_rect(&shapes, "确定").expect("应有确定按钮");
    click_at(&ctx, &mut app, &mut frame, ok.center());
    assert!(
        app.architecture_dialog.vector_text_dialog.is_none(),
        "确定后应关闭弹窗"
    );
    let (_, node) = app
        .architecture_dialog
        .graph
        .nodes()
        .next()
        .expect("确定后应插入一个矢量文本节点");
    assert_eq!(node.text, "矢量文本测试");
    assert_eq!(node.shape, NodeShape::Text);
    assert_eq!(node.style.font_size, Some(36.0));
    assert!(
        node.style
            .font_family
            .as_deref()
            .unwrap_or("")
            .contains("arial")
    );
    assert_eq!(node.style.bold, Some(true));
    assert_eq!(node.style.underline, Some(true));
    assert_eq!(node.style.superscript, Some(true));
    assert_eq!(node.style.subscript, Some(false));
    assert_eq!(
        node.style.vector_text,
        Some(true),
        "矢量文本应标记为轮廓描边绘制"
    );
}
#[test]
fn architecture_comment_button_opens_dialog_and_attaches_comment_to_selected_node() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(180.0, 140.0), "节点A", NodeShape::Rect);
    graph.node_mut(a).unwrap().size = egui::vec2(160.0, 100.0);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();

    let text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };

    // 未选中节点时点击评论：不打开弹窗，给出提示。
    let mut btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if let Some(r) = text_rect(&shapes, "评论") {
            btn = Some(r);
        }
    }
    let btn = btn.expect("插入页应能找到「评论」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(app.architecture_dialog.comment_dialog.is_none());
    assert_eq!(
        app.architecture_dialog.image_notice.as_deref(),
        Some("请先选中要评论的节点")
    );

    // 选中节点后再点击评论：弹出「插入评论」输入窗。
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    app.architecture_dialog.canvas.selected_nodes.insert(a);
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let btn = text_rect(&shapes, "评论").expect("插入页仍应能找到评论按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        app.architecture_dialog.comment_dialog.is_some(),
        "应打开插入评论弹窗"
    );
    assert!(text_rect(&shapes, "插入评论").is_some());
    assert!(text_rect(&shapes, "发送").is_some());

    run_real_frame_stable_ext_with_width(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("请补充接口说明".to_string())],
        1600.0,
    );
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let send = text_rect(&shapes, "发送").expect("应有发送按钮");
    click_at(&ctx, &mut app, &mut frame, send.center());
    assert!(
        app.architecture_dialog.comment_dialog.is_none(),
        "发送后应关闭弹窗"
    );
    assert_eq!(
        app.architecture_dialog
            .graph
            .node(a)
            .unwrap()
            .comment
            .as_deref(),
        Some("请补充接口说明")
    );
    // 评论应写入源码并在重新解析后保留。
    let source = app.architecture_dialog.graph.to_source();
    assert!(source.contains("@comment n0 请补充接口说明"));
    let parsed = ArchitectureGraph::from_source(&source);
    assert_eq!(
        parsed.nodes().next().unwrap().1.comment.as_deref(),
        Some("请补充接口说明")
    );
}
#[test]
fn architecture_annotation_button_opens_rich_dialog_and_attaches_annotation() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(180.0, 140.0), "节点A", NodeShape::Rect);
    graph.node_mut(a).unwrap().size = egui::vec2(160.0, 100.0);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    app.architecture_dialog.canvas.selected_nodes.insert(a);

    let text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let modal_text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> egui::Rect {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(egui::Rect::from_min_size(
                        t.pos + t.galley.rect.min.to_vec2(),
                        t.galley.rect.size(),
                    ))
                }
                _ => None,
            })
            .find(|r| r.center().y > 140.0)
            .unwrap_or_else(|| panic!("弹窗内应能找到「{label}」"))
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };

    let mut btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if let Some(r) = text_rect(&shapes, "注释") {
            btn = Some(r);
        }
    }
    let btn = btn.expect("插入页应能找到「注释」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        app.architecture_dialog.annotation_dialog.is_some(),
        "应打开插入注释弹窗"
    );
    assert!(text_rect(&shapes, "插入注释").is_some());
    for label in ["B", "I", "U", "S", "取消", "确定"] {
        let _ = modal_text_rect(&shapes, label);
    }

    // 输入框默认聚焦，直接输入注释内容。
    run_real_frame_stable_ext_with_width(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("这是注释".to_string())],
        1600.0,
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert_eq!(
        app.architecture_dialog
            .annotation_dialog
            .as_ref()
            .map(|s| s.text.as_str()),
        Some("这是注释")
    );

    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    for label in ["B", "U"] {
        let r = modal_text_rect(&shapes, label);
        click_at(&ctx, &mut app, &mut frame, r.center());
    }
    let state = app
        .architecture_dialog
        .annotation_dialog
        .as_ref()
        .expect("弹窗应保持打开");
    assert!(state.bold && state.underline);
    // 工具栏输入变化应进入撤销栈，点撤销可回到输入前的内容。
    assert!(!state.undo.is_empty(), "输入后应有撤销记录");

    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let ok = modal_text_rect(&shapes, "确定");
    click_at(&ctx, &mut app, &mut frame, ok.center());
    assert!(app.architecture_dialog.annotation_dialog.is_none());
    let annot = app
        .architecture_dialog
        .graph
        .node(a)
        .unwrap()
        .annotation
        .clone()
        .expect("节点应挂上注释");
    assert_eq!(annot.text, "这是注释");
    assert!(annot.bold && annot.underline);
    assert_eq!(annot.font_size, Some(10.0));

    // 注释数据写入架构图源码并在重新解析后完整保留。
    let source = app.architecture_dialog.graph.to_source();
    assert!(source.contains("@annotation n0 "), "{source}");
    let parsed = ArchitectureGraph::from_source(&source);
    let round = parsed
        .nodes()
        .next()
        .unwrap()
        .1
        .annotation
        .clone()
        .expect("源码应保留注释");
    assert_eq!(round.text, "这是注释");
    assert!(round.bold && round.underline);
    assert_eq!(round.font_size, Some(10.0));
}
#[test]
fn architecture_vertical_text_button_opens_dialog_and_inserts_stacked_text() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape, TextAlignH, TextDirection};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 1;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = ArchitectureGraph::new();

    let text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(egui::Rect::from_min_size(
                t.pos + t.galley.rect.min.to_vec2(),
                t.galley.rect.size(),
            )),
            _ => None,
        })
    };
    let modal_text_rect = |shapes: &[egui::epaint::ClippedShape], label: &str| -> egui::Rect {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(egui::Rect::from_min_size(
                        t.pos + t.galley.rect.min.to_vec2(),
                        t.galley.rect.size(),
                    ))
                }
                _ => None,
            })
            .find(|r| r.center().y > 140.0)
            .unwrap_or_else(|| panic!("弹窗内应能找到「{label}」"))
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(pos)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, true)],
                1600.0,
            );
            run_real_frame_stable_ext_with_width(
                ctx,
                app,
                frame,
                vec![pointer_button(pos, false)],
                1600.0,
            );
        };

    let mut btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if let Some(r) = text_rect(&shapes, "竖排文本") {
            btn = Some(r);
        }
    }
    let btn = btn.expect("插入页应能找到「竖排文本」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        app.architecture_dialog.vertical_text_dialog.is_some(),
        "应打开添加竖排文本弹窗"
    );
    assert!(text_rect(&shapes, "添加竖排文本").is_some());

    run_real_frame_stable_ext_with_width(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("我是竖排".to_string())],
        1600.0,
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let state = app
        .architecture_dialog
        .vertical_text_dialog
        .as_ref()
        .expect("弹窗应保持打开");
    assert_eq!(state.text, "我是竖排");
    assert_eq!(state.align, TextAlignH::Center);

    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let b = modal_text_rect(&shapes, "B");
    click_at(&ctx, &mut app, &mut frame, b.center());
    assert!(
        app.architecture_dialog
            .vertical_text_dialog
            .as_ref()
            .unwrap()
            .bold
    );

    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let ok = modal_text_rect(&shapes, "确定");
    click_at(&ctx, &mut app, &mut frame, ok.center());
    assert!(app.architecture_dialog.vertical_text_dialog.is_none());
    let (id, node) = app
        .architecture_dialog
        .graph
        .nodes()
        .next()
        .expect("应插入一个竖排文本节点");
    assert_eq!(node.shape, NodeShape::Text);
    assert_eq!(node.text, "我是竖排");
    assert_eq!(node.style.text_direction, Some(TextDirection::VerticalLtr));
    assert_eq!(node.style.bold, Some(true));
    assert_eq!(node.style.h_align, Some(TextAlignH::Center));
    assert_eq!(node.style.font_size, Some(36.0));
    assert!(
        !node.text_auto_size,
        "竖排文本应固定尺寸，不按一行文字自动撑宽"
    );
    assert!(node.size.y > node.size.x * 2.0, "竖排节点应为竖长条");
    let _ = id;

    // 竖排方向写入架构图源码，重新解析后依然保留。
    let source = app.architecture_dialog.graph.to_source();
    assert!(source.contains(" v_ltr "), "{source}");
    let parsed = ArchitectureGraph::from_source(&source);
    let restored = parsed.nodes().next().unwrap().1;
    assert_eq!(restored.text, "我是竖排");
    assert_eq!(
        restored.style.text_direction,
        Some(TextDirection::VerticalLtr)
    );
    assert_eq!(restored.style.bold, Some(true));
}
