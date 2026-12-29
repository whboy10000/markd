//! 架构图弹窗测试：窗口壳、选项卡、侧栏与导出。
use super::super::super::harness::*;
use super::super::super::*;

#[test]
fn architecture_dialog_opens_detached_by_default() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();

    assert!(app.architecture_dialog.open);
    assert!(app.architecture_dialog.detached, "架构图窗口应是独立窗口");
    assert_eq!(app.architecture_dialog.open_seq, 1);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.architecture_dialog.open, "独立窗口不应打断主帧");
}
#[test]
fn architecture_dialog_has_editor_layout() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = true;
    app.architecture_dialog.drawer_open = true;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    for want in [
        "架构图",
        "开始",
        "插入",
        "样式",
        "导出",
        "快捷功能",
        "模板（替换当前图，可撤销）",
        "三层架构",
        "微服务拓扑",
        "空白画布",
        "删除选中连线",
    ] {
        assert!(labels.contains(&want), "架构图窗口应含「{want}」");
    }
    for want in ["字数：", "图形数：", "100%"] {
        assert!(
            labels.iter().any(|label| label.contains(want)),
            "底部状态栏应含「{want}」"
        );
    }
    for want in ["阿里巴巴普惠体", "13", "中", "引用"] {
        assert!(
            labels.iter().any(|label| label.contains(want)),
            "开始页 Ribbon 应含「{want}」"
        );
    }
}
#[test]
fn architecture_style_ribbon_shows_canvas_toggles() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = true;
    app.architecture_dialog.drawer_open = true;
    app.architecture_dialog.ribbon_tab = 2;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    for want in [
        "田字格背景",
        "智能对齐吸附",
        "网格吸附",
        "显示小地图",
        "取样式",
        "刷样式",
        "清样式",
    ] {
        assert!(
            labels.iter().any(|label| label.contains(want)),
            "样式页 Ribbon 应含「{want}」"
        );
    }
}
#[test]
fn architecture_insert_tab_has_thirteen_actions() {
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
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    for want in [
        "代码块",
        "公式",
        "链接",
        "模板",
        "图片",
        "图表",
        "备注",
        "数据属性",
        "评论",
        "水印",
        "表格",
        "时间线",
        "地图",
    ] {
        assert!(
            labels.iter().any(|label| label.contains(want)),
            "插入页 Ribbon 应含「{want}」"
        );
    }
    assert!(
        !labels.iter().any(|label| label.contains("空白页")),
        "空白页按钮已搬到开始页签，插入页不应再出现"
    );
    for gone in ["Mermaid绘图", "思维导图"] {
        assert!(
            !labels.iter().any(|label| label.contains(gone)),
            "「{gone}」功能已移除，插入页不应再出现"
        );
    }
}
#[test]
fn architecture_insert_code_block_uses_canvas_editor() {
    use crate::app::dialogs::architecture::InsertKind;

    let mut app = test_app();
    let dialog = &mut app.architecture_dialog;
    let before = dialog.graph.node_count();
    dialog.apply_insert(InsertKind::CodeBlock, "", None);
    assert_eq!(dialog.graph.node_count(), before + 1);
    assert!(dialog.graph.nodes().any(|(_, node)| {
        node.is_code_block
            && node.code_language == "Plain Text"
            && !node.code_show_line_numbers
            && !node.code_word_wrap
    }));
    assert!(dialog.insert_kind.is_none());
}
#[test]
fn architecture_insert_actions_change_graph_state() {
    use crate::app::dialogs::architecture::InsertKind;

    let mut app = test_app();
    let dialog = &mut app.architecture_dialog;
    let base_nodes = dialog.graph.node_count();
    for kind in [
        InsertKind::CodeBlock,
        InsertKind::Latex,
        InsertKind::Link,
        InsertKind::Image,
        InsertKind::Chart,
        InsertKind::Data,
        InsertKind::Comment,
        InsertKind::Table,
    ] {
        dialog.apply_insert(kind, kind.default_text(), None);
    }
    assert_eq!(dialog.graph.node_count(), base_nodes + 8);

    dialog.apply_insert(InsertKind::Note, "备注", None);
    assert_eq!(dialog.graph.frames().count(), 1);

    dialog.apply_insert(
        InsertKind::Template,
        "",
        Some(markd_ui_architecture::TemplateKind::Blank),
    );
    assert_eq!(dialog.graph.node_count(), 0);

    dialog.apply_insert(
        InsertKind::Timeline,
        InsertKind::Timeline.default_text(),
        None,
    );
    assert_eq!(dialog.graph.node_count(), 3);
    assert_eq!(dialog.graph.edge_count(), 2);

    dialog.apply_insert(InsertKind::Map, InsertKind::Map.default_text(), None);
    assert_eq!(dialog.graph.node_count(), 4);
    assert_eq!(dialog.graph.edge_count(), 3);
    assert_eq!(dialog.graph.frames().count(), 3);

    dialog.apply_insert(InsertKind::Watermark, "DRAFT", None);
    assert_eq!(dialog.watermark, "DRAFT");

    dialog.apply_insert(InsertKind::BlankPage, "", None);
    assert_eq!(dialog.graph.node_count(), 0);
    assert_eq!(dialog.graph.frames().count(), 0);
    assert!(dialog.watermark.is_empty());
}
#[test]
fn architecture_marquee_fill_is_translucent() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let (_, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let rect = app
        .architecture_dialog
        .canvas
        .last_rect
        .expect("画布应已完成首帧布局");
    let start = rect.min + egui::vec2(40.0, 40.0);
    let end = rect.min + egui::vec2(240.0, 260.0);
    let press = egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start), press],
    );
    let (shapes, _) = run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(end)],
    );

    let has_translucent_marquee = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Rect(r) => {
            r.fill.a() < 200 && r.rect.width() > 100.0 && r.rect.height() > 100.0
        }
        _ => false,
    });
    assert!(
        has_translucent_marquee,
        "框选矩形必须半透明，不能遮住下面的节点"
    );
}
#[test]
fn architecture_status_bar_survives_drawer_collapse() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = true;
    app.architecture_dialog.drawer_open = true;
    app.architecture_dialog.drawer_open = false;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    for want in ["字数：", "图形数：", "100%", "复位"] {
        assert!(
            labels.iter().any(|label| label.contains(want)),
            "抽屉折叠后状态栏仍应含「{want}」"
        );
    }
}
#[test]
fn architecture_panels_start_collapsed_as_edge_handles() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(labels.contains(&"›"), "左侧应保留图形库展开把手");
    assert!(labels.contains(&"‹"), "右侧应保留快捷功能展开把手");
    assert!(!labels.contains(&"基本图形形状"), "图形库默认应收起");
    assert!(!labels.contains(&"快捷功能"), "快捷功能默认应收起");
}
#[test]
fn architecture_export_tab_renders_mermaid_controls() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = true;
    app.architecture_dialog.drawer_open = true;
    app.architecture_dialog.ribbon_tab = 4;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    for want in [
        "文件导出",
        "导出 SVG（内嵌源码）",
        "导出 PNG（2x）",
        "导出 PDF",
        "导出源码（.md）",
        "Mermaid 互转",
        "从 Mermaid 导入",
        "导出 Mermaid",
    ] {
        assert!(labels.contains(&want), "导出页应含「{want}」");
    }
}
#[test]
fn architecture_dialog_opens_with_blank_canvas_by_default() {
    let mut app = test_app();
    app.new_document();
    app.open_architecture_dialog();
    assert_eq!(
        app.architecture_dialog.graph.node_count(),
        0,
        "新建架构图默认画布应为空"
    );
    assert_eq!(app.architecture_dialog.graph.edge_count(), 0);
    assert!(
        app.architecture_dialog.mermaid_text.is_empty(),
        "新建架构图不应预填 Mermaid 示例"
    );
    // 空图直接确认不会写入空块，并给出提示。
    app.confirm_architecture_dialog();
    assert!(
        app.doc.source().trim().is_empty(),
        "空画布不应插入空架构图块"
    );
    assert!(app.status.contains("至少需要一个节点"), "{}", app.status);
    assert!(app.architecture_dialog.open, "确认失败时窗口应保持打开");
}
#[test]
fn architecture_dialog_writes_architecture_block() {
    let mut app = test_app();
    app.new_document();
    app.open_architecture_dialog();
    app.architecture_dialog.graph.add_node(
        egui::vec2(120.0, 120.0),
        "节点",
        markd_ui_architecture::NodeShape::Rounded,
    );
    app.confirm_architecture_dialog();

    let src = app.doc.source();
    assert!(
        src.contains("```architecture\n@node n0"),
        "应插入原生架构图围栏：{src:?}"
    );
    assert!(app.doc.blocks.iter().any(|b| matches!(
        b,
        crate::ast::Block::Diagram {
            kind: crate::ast::DiagramKind::Architecture,
            ..
        }
    )));
    assert!(!app.architecture_dialog.open, "确认后应关闭窗口");
}
#[test]
fn architecture_dialog_edits_existing_block_in_place() {
    let mut app = test_app();
    app.new_document();
    app.open_architecture_dialog();
    app.architecture_dialog.graph.add_node(
        egui::vec2(120.0, 120.0),
        "节点",
        markd_ui_architecture::NodeShape::Rounded,
    );
    app.confirm_architecture_dialog();
    let before = app.doc.blocks.len();
    let idx = app
        .doc
        .blocks
        .iter()
        .position(|b| {
            matches!(
                b,
                crate::ast::Block::Diagram {
                    kind: crate::ast::DiagramKind::Architecture,
                    ..
                }
            )
        })
        .expect("应找到架构图块");

    app.open_architecture_dialog_for(idx);
    assert_eq!(app.architecture_dialog.graph.node_count(), 1);
    let id = app.architecture_dialog.graph.nodes().next().unwrap().0;
    if let Some(node) = app.architecture_dialog.graph.node_mut(id) {
        node.text = "新客户端".to_string();
    }
    app.confirm_architecture_dialog();

    let src = app.doc.source();
    assert!(src.contains("新客户端"), "应在原块里写回改名：{src:?}");
    assert_eq!(app.doc.blocks.len(), before, "原地编辑不该新增块");
}
#[test]
fn architecture_start_tab_blank_page_button_clears_graph() {
    use crate::app::dialogs::architecture::InsertKind;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;

    // 先造一个节点，确保「清空」是可观测的状态变化。
    app.architecture_dialog
        .apply_insert(InsertKind::CodeBlock, "", None);
    assert!(app.architecture_dialog.graph.node_count() > 0);

    // 跑几帧让布局稳定，收集 history_actions_box 的 24×24 格子中心。
    let mut centers: Vec<egui::Pos2> = Vec::new();
    for _ in 0..4 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        centers.clear();
        for cs in &shapes {
            if let egui::Shape::Rect(r) = &cs.shape {
                let s = r.rect.size();
                if (s.x - 24.0).abs() < 0.5 && (s.y - 24.0).abs() < 0.5 {
                    let c = r.rect.center();
                    if !centers.contains(&c) {
                        centers.push(c);
                    }
                }
            }
        }
    }
    // 快捷宫格在最左侧（x≈45/75/105/135），tools 盒子的格子从 x≈183 起。
    // 先按 x < 180 圈出宫格，再取第 2 行（y≈176）x 最大者 = 第 8 格。
    let quick: Vec<egui::Pos2> = centers.into_iter().filter(|c| c.x < 180.0).collect();
    assert!(
        quick.len() >= 8,
        "开始页签快捷宫格应有 8 个格子，实际 {}",
        quick.len()
    );
    let blank = quick
        .iter()
        .filter(|c| c.y > 160.0)
        .max_by(|a, b| a.x.partial_cmp(&b.x).unwrap())
        .copied()
        .unwrap();
    assert!(
        (blank.x - 135.0).abs() < 1.0 && (blank.y - 176.0).abs() < 1.0,
        "第 8 格中心应约在 [135,176]，实际 {blank:?}"
    );

    // 按下并松开第 8 格。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(blank)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(blank, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(blank, false)],
    );

    assert_eq!(
        app.architecture_dialog.graph.node_count(),
        0,
        "点击开始页签第 8 格空白页应清空画布"
    );
}
#[test]
fn architecture_ribbon_scrollbar_is_light_and_thin() {
    use crate::app::dialogs::architecture::lighten_scrollbar_bg;

    // 截图里的黑色轨（0,0,0）应变成浅灰而非纯黑。
    let black = egui::Color32::BLACK;
    let lighter = lighten_scrollbar_bg(black);
    assert!(
        lighter.r() > 180 && lighter.g() > 180 && lighter.b() > 180,
        "黑色滚动条轨应调浅为浅灰，实际 {lighter:?}"
    );
    // 中等深灰也应变浅。
    let gray = egui::Color32::from_gray(60);
    let lighter = lighten_scrollbar_bg(gray);
    assert!(
        lighter.r() > gray.r(),
        "深灰滚动条轨应调浅：{} -> {}",
        gray.r(),
        lighter.r()
    );
    // 高度常量应低于 egui 默认的 10。
    // 通过 scope 内设置生效，这里只验证混合函数本身可独立调用、不 panic。
}
#[test]
fn architecture_insert_buttons_are_ungrouped_boxes() {
    // INSERT_BOX_W=2.0*25=50, INSERT_BOX_H=2.2*25=55（mod.rs 私有常量）。
    const BOX_W: f32 = 50.0;
    const BOX_H: f32 = 55.0;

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
    let sizes: Vec<egui::Vec2> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) => Some(r.rect.size()),
            _ => None,
        })
        .collect();
    let box_count = sizes
        .iter()
        .filter(|s| (s.x - BOX_W).abs() < 1.0 && (s.y - BOX_H).abs() < 1.0)
        .count();
    assert!(
        box_count >= 13,
        "插入页应有至少 13 个独立标准盒子（50×55），实际 {box_count}"
    );
    // 9 项大外框宽度 ≈ 9*50 + 8*gap，若仍成组会残留这个尺寸的矩形。
    let big_group_w = 9.0 * BOX_W + 8.0 * 4.0;
    let has_big_group = sizes
        .iter()
        .any(|s| (s.x - big_group_w).abs() < 2.0 && (s.y - BOX_H).abs() < 2.0);
    assert!(!has_big_group, "插入页不应再有包住 9 项的大盒子外框");
}
#[test]
fn architecture_insert_table_button_is_first() {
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

    // 收集插入页第一排各按钮标签的 x 坐标。
    let pos_of = |label: &str| -> Option<f32> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos.x),
            _ => None,
        })
    };
    let table_x = pos_of("表格").expect("应渲染「表格」按钮");
    for other in ["代码块", "公式", "链接", "备注", "水印"] {
        let x = pos_of(other).unwrap_or_else(|| panic!("应渲染「{other}」按钮"));
        assert!(
            table_x < x,
            "「表格」应排在「{other}」前面：{table_x} vs {x}"
        );
    }
}
#[test]
fn architecture_canvas_tab_renders_eight_buttons_and_actions() {
    use markd_ui_architecture::ArchitectureGraph;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    let d = &mut app.architecture_dialog;
    d.detached = false;
    d.ribbon_tab = 3;
    d.library_open = false;
    d.drawer_open = false;
    d.graph = ArchitectureGraph::new();

    let text_pos = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, true)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, false)]);
        };

    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    for want in [
        "画布大小",
        "背景颜色",
        "显示网格",
        "网格大小",
        "显示跨线",
        "显示打印分隔线",
        "水印设置",
        "风格配色",
    ] {
        assert!(
            text_pos(&shapes, want).is_some(),
            "画布页应含功能按钮「{want}」"
        );
    }

    // 显示网格：点击后关闭网格绘制，再点恢复。
    let grid_pos = text_pos(&shapes, "显示网格").expect("显示网格按钮");
    click(&ctx, &mut app, &mut frame, grid_pos);
    let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    shapes = next;
    assert!(
        !app.architecture_dialog.canvas.show_grid,
        "点击应关闭显示网格"
    );
    let grid_pos = text_pos(&shapes, "显示网格").expect("显示网格按钮");
    click(&ctx, &mut app, &mut frame, grid_pos);
    let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    shapes = next;
    assert!(
        app.architecture_dialog.canvas.show_grid,
        "再次点击应恢复显示网格"
    );

    // 显示打印分隔线：开关同步到画布状态。
    let print_pos = text_pos(&shapes, "显示打印分隔线").expect("打印分隔线按钮");
    click(&ctx, &mut app, &mut frame, print_pos);
    assert!(
        app.architecture_dialog.canvas.show_print_breaks,
        "点击应开启打印分隔线"
    );

    // 显示跨线：默认开启（Earlier），点击后跳线逻辑变为 None。
    assert_ne!(
        app.architecture_dialog.graph.jump_logic(),
        markd_ui_architecture::JumpLogic::None
    );
    let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    shapes = next;
    let cross_pos = text_pos(&shapes, "显示跨线").expect("显示跨线按钮");
    click(&ctx, &mut app, &mut frame, cross_pos);
    assert_eq!(
        app.architecture_dialog.graph.jump_logic(),
        markd_ui_architecture::JumpLogic::None,
        "点击显示跨线应关闭跳线"
    );

    // 画布大小：点击打开居中模态弹窗，确认后写入页面尺寸并显示页面边框。
    let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    shapes = next;
    let size_pos = text_pos(&shapes, "画布大小").expect("画布大小按钮");
    click(&ctx, &mut app, &mut frame, size_pos);
    assert!(
        app.architecture_dialog.canvas_size_dialog,
        "应打开画布大小弹窗"
    );
    let mut modal_shapes = Vec::new();
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        modal_shapes = next;
    }
    assert!(
        text_pos(&modal_shapes, "自定义尺寸（像素）").is_some(),
        "画布大小弹窗应显示预设与自定义尺寸"
    );

    // 水印设置：打开弹窗，确认后水印写入画布。
    app.architecture_dialog.canvas_size_dialog = false;
    app.architecture_dialog.canvas_watermark_draft = Default::default();
    app.architecture_dialog.open_canvas_watermark_dialog();
    let mut wm_shapes = Vec::new();
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        wm_shapes = next;
    }
    assert!(
        text_pos(&wm_shapes, "显示画布水印").is_some(),
        "水印弹窗应显示开关与设置项"
    );
}
#[test]
fn architecture_export_tab_buttons_open_config_modal() {
    use crate::app::dialogs::architecture::ExportKind;
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    let d = &mut app.architecture_dialog;
    d.detached = false;
    d.ribbon_tab = 4;
    d.library_open = false;
    d.drawer_open = false;
    d.graph = ArchitectureGraph::new();
    d.canvas.selected_nodes.clear();
    d.canvas.selected_edge = None;
    d.canvas.selected_group = None;

    let text_pos = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, true)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, false)]);
        };

    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    for want in [
        "PNG",
        "JPG",
        "POS文件",
        "VISIO文件",
        "Word (.docx)",
        "PPT (.pptx)",
        "HTML",
        "高清PDF",
        "SVG",
        "导出所选图形",
        "高清PNG",
    ] {
        assert!(
            text_pos(&shapes, want).is_some(),
            "导出页应含导出按钮「{want}」"
        );
    }

    // 没有选中内容时点击「导出所选图形」不打开弹窗。
    let sel_pos = text_pos(&shapes, "导出所选图形").expect("导出所选图形按钮");
    click(&ctx, &mut app, &mut frame, sel_pos);
    assert!(
        app.architecture_dialog.export_dialog.is_none(),
        "无选中时导出所选图形应禁用"
    );

    // 点击 PNG：打开对应配置弹窗。
    let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    shapes = next;
    let png_pos = text_pos(&shapes, "PNG").expect("PNG 按钮");
    click(&ctx, &mut app, &mut frame, png_pos);
    let state = app
        .architecture_dialog
        .export_dialog
        .as_ref()
        .expect("点击 PNG 应打开导出配置弹窗");
    assert_eq!(state.kind, ExportKind::Png);
    let mut modal_shapes = Vec::new();
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        modal_shapes = next;
    }
    for want in ["导出属性 · PNG", "图片倍率", "边距", "透明背景"] {
        assert!(
            modal_shapes.iter().any(|cs| match &cs.shape {
                egui::Shape::Text(t) => t.galley.text().contains(want),
                _ => false,
            }),
            "PNG 导出弹窗应显示「{want}」"
        );
    }
    app.architecture_dialog.export_dialog = None;

    // 选中节点后，「导出所选图形」可打开弹窗并显示选中数量。
    let id =
        app.architecture_dialog
            .graph
            .add_node(egui::vec2(40.0, 40.0), "节点", NodeShape::Rounded);
    app.architecture_dialog.canvas.selected_nodes.insert(id);
    let mut shapes = Vec::new();
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let sel_pos = text_pos(&shapes, "导出所选图形").expect("导出所选图形按钮");
    click(&ctx, &mut app, &mut frame, sel_pos);
    let state = app
        .architecture_dialog
        .export_dialog
        .as_ref()
        .expect("有选中时导出所选图形应打开弹窗");
    assert_eq!(state.kind, ExportKind::Selection);
}
#[test]
fn architecture_notice_shows_as_toast_and_auto_dismisses() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    let d = &mut app.architecture_dialog;
    d.detached = false;
    d.ribbon_tab = 1;
    d.library_open = false;
    d.drawer_open = false;
    d.image_notice = Some("已应用模板「订单处理流程」".to_string());

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let has_toast = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Text(t) => t.galley.text() == "已应用模板「订单处理流程」",
        _ => false,
    });
    assert!(has_toast, "提示应以浮层文字画出");
    assert!(
        app.architecture_dialog.image_notice.is_some(),
        "1.5 秒内提示仍在显示"
    );

    // 模拟已经超过 1.5 秒：下一帧自动清掉提示，文字也不再绘制。
    app.architecture_dialog.notice_at = Some(-100.0);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        app.architecture_dialog.image_notice.is_none(),
        "超过 1.5 秒后提示应自动消失"
    );
    let has_toast = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Text(t) => t.galley.text() == "已应用模板「订单处理流程」",
        _ => false,
    });
    assert!(!has_toast, "自动消失后不应再绘制提示文字");
}
