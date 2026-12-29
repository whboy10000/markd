//! 架构图弹窗测试：画布拖拽、连线、吸附与文本交互。
use super::super::super::harness::*;
use super::super::super::*;

#[test]
fn architecture_drag_from_connector_creates_edge() {
    use markd_ui_architecture::NodeShape;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    // 放两个节点：源在左、目标在右，正中间高度对齐。
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        let a = d
            .graph
            .add_node(egui::vec2(100.0, 200.0), "源", NodeShape::Rect);
        let _b = d
            .graph
            .add_node(egui::vec2(500.0, 200.0), "目标", NodeShape::Rect);
        d.canvas.selected = Some(a);
    }

    // 先跑几帧让文本布局把节点尺寸撑到稳定值（节点宽会随文字增长）。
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

    // 源节点右侧连接点（选中态：节点框右边 + 4px expand + 14px offset）。
    let src = app.architecture_dialog.graph.nodes().next().unwrap().1;
    let src_size = src.size;
    let node_right_world = src.pos.x + src_size.x;
    let node_cy_world = src.pos.y + src_size.y / 2.0;
    let start = egui::pos2(
        min.x + pan.x + (node_right_world + 4.0 + 14.0) * zoom,
        min.y + pan.y + node_cy_world * zoom,
    );
    // 目标节点中心。
    let target = app.architecture_dialog.graph.nodes().nth(1).unwrap().1;
    let target_size = target.size;
    let end = egui::pos2(
        min.x + pan.x + (target.pos.x + target_size.x / 2.0) * zoom,
        min.y + pan.y + (target.pos.y + target_size.y / 2.0) * zoom,
    );

    // 按 drag_select 的成熟口径：先单独一帧移动到位，再单独一帧按下，然后分步拖动。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(egui::pos2(
            start.x + 30.0,
            start.y,
        ))],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(end)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );

    assert_eq!(
        app.architecture_dialog.graph.edge_count(),
        1,
        "从连接点拖到目标节点应生成一条带箭头的边"
    );
}
#[test]
fn architecture_drag_from_connector_to_blank_keeps_arrow() {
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
        let a = d
            .graph
            .add_node(egui::vec2(100.0, 200.0), "源", NodeShape::Rect);
        d.canvas.selected = Some(a);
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

    let src = app.architecture_dialog.graph.nodes().next().unwrap().1;
    let start = egui::pos2(
        min.x + pan.x + (src.pos.x + src.size.x + 4.0 + 14.0) * zoom,
        min.y + pan.y + (src.pos.y + src.size.y / 2.0) * zoom,
    );
    // 松手在远处空白处（远离所有节点）。
    let end = egui::pos2(min.x + pan.x + 700.0 * zoom, min.y + pan.y + 380.0 * zoom);

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(egui::pos2(
            start.x + 30.0,
            start.y,
        ))],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(end)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );

    assert_eq!(
        app.architecture_dialog.graph.free_arrows().len(),
        1,
        "从连接点拖到空白处松手，应留下一条自由箭头（不能消失）"
    );
    // 自由箭头应从连接点(右锚边)出发、到松手点结束。
    let arrow = &app.architecture_dialog.graph.free_arrows()[0];
    assert!(
        arrow.end.x > arrow.start.x,
        "向右拖出的箭头终点应在起点右侧：{arrow:?}"
    );
}
#[test]
fn architecture_repeat_connector_controls_tool_persistence() {
    use markd_ui_architecture::NodeShape;

    fn draw_one_arrow(repeat: bool) -> bool {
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
            let a = d
                .graph
                .add_node(egui::vec2(100.0, 200.0), "源", NodeShape::Rect);
            d.canvas.selected = Some(a);
            d.canvas.free_arrow_mode = true;
            d.canvas.repeat_connector = repeat;
        }
        for _ in 0..4 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let rect = app.architecture_dialog.canvas.last_rect.unwrap();
        let min = rect.min;
        let zoom = app.architecture_dialog.canvas.zoom;
        let pan = app.architecture_dialog.canvas.pan;
        let src = app.architecture_dialog.graph.nodes().next().unwrap().1;
        let start = egui::pos2(
            min.x + pan.x + (src.pos.x + src.size.x + 4.0 + 14.0) * zoom,
            min.y + pan.y + (src.pos.y + src.size.y / 2.0) * zoom,
        );
        let end = egui::pos2(min.x + pan.x + 700.0 * zoom, min.y + pan.y + 380.0 * zoom);
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(start)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(egui::pos2(
                start.x + 30.0,
                start.y,
            ))],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(end)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(
            app.architecture_dialog.graph.free_arrows().len(),
            1,
            "应画出一条自由箭头"
        );
        app.architecture_dialog.canvas.free_arrow_mode
    }

    assert!(
        !draw_one_arrow(false),
        "关闭重复工具：画完一条线后应退出自由箭头模式"
    );
    assert!(
        draw_one_arrow(true),
        "开启重复工具：画完一条线后应保持自由箭头模式可连续画"
    );
}
#[test]
fn architecture_drag_rotate_handle_rotates_node() {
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
        let a = d
            .graph
            .add_node(egui::vec2(300.0, 300.0), "圆角方块", NodeShape::Rounded);
        d.canvas.selected = Some(a);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;

    let node = app.architecture_dialog.graph.nodes().next().unwrap().1;
    let center_w = node.center();
    let center = egui::pos2(
        min.x + pan.x + center_w.x * zoom,
        min.y + pan.y + center_w.y * zoom,
    );
    // 旋转手柄在节点框顶边上方 32px 处（sel=rect.expand(4)）。
    let top_w = node.pos.y - 4.0 - 32.0;
    let handle = egui::pos2(center.x, min.y + pan.y + top_w * zoom);

    // 从手柄往下拖到中心右方（约 90°）。
    let end = egui::pos2(center.x + 60.0, center.y);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(handle)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: handle,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(egui::pos2(
            handle.x + 20.0,
            handle.y + 20.0,
        ))],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(end)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );

    let rot = app
        .architecture_dialog
        .graph
        .nodes()
        .next()
        .unwrap()
        .1
        .style
        .rotation;
    assert!(
        rot.is_some_and(|r| r.abs() > 0.3),
        "拖动旋转手柄应写入旋转角: {rot:?}"
    );
}
#[test]
fn architecture_endpoint_snap_shows_guide_and_clears_on_release() {
    use markd_ui_architecture::{ArchFreeArrow, ArchitectureGraph};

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
        d.graph = ArchitectureGraph::new();
        // 水平箭头：起点(200,200)、终点(500,200)，无色无节点，端点手柄可直接命中。
        d.graph.add_free_arrow(ArchFreeArrow::new(
            egui::vec2(200.0, 200.0),
            egui::vec2(500.0, 200.0),
        ));
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let to_screen =
        |w: egui::Vec2| egui::pos2(min.x + pan.x + w.x * zoom, min.y + pan.y + w.y * zoom);

    let start = to_screen(egui::vec2(200.0, 200.0)); // 起点手柄
    let away = to_screen(egui::vec2(200.0, 232.0)); // 先甩开触发 drag_started
    let near = to_screen(egui::vec2(200.0, 204.0)); // 再贴近参照高度(差4<8)触发吸附

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    // 甩开（不吸附）：此时不应有参考线。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(away)],
    );
    assert!(
        app.architecture_dialog.canvas.alignment_guides().is_empty(),
        "端点远离参照高度时不应有参考线"
    );
    // 贴近水平线：应吸附并出现一条水平参考线。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(near)],
    );
    let guides = app.architecture_dialog.canvas.alignment_guides();
    assert_eq!(guides.len(), 1, "吸附命中应出现一条参考线");
    assert!(!guides[0].vertical, "水平箭头应出现水平参考线");
    assert!(
        (guides[0].value - 200.0).abs() < 0.5,
        "参考线应在另一端的高度 y=200：{:?}",
        guides[0]
    );
    // 端点应被吸附回 y=200。
    let arrow = &app.architecture_dialog.graph.free_arrows()[0];
    assert!(
        (arrow.start.y - 200.0).abs() < 0.01,
        "端点应吸附到参照高度：{arrow:?}"
    );

    // 松手：参考线消失。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: near,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(
        app.architecture_dialog.canvas.alignment_guides().is_empty(),
        "松手后虚拟参考线应消失"
    );
}
#[test]
fn architecture_drag_node_moves_attached_free_arrow() {
    use markd_ui_architecture::{AnchorSide, NodeShape};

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
        let a = d
            .graph
            .add_node(egui::vec2(200.0, 200.0), "源", NodeShape::Rect);
        // 起点精确放在该节点右侧锚边中点，末端悬空在右边。
        let start = markd_ui_architecture::anchor_pos(d.graph.node(a).unwrap(), AnchorSide::Right);
        d.graph
            .add_free_arrow(markd_ui_architecture::ArchFreeArrow::new(
                start,
                egui::vec2(500.0, 200.0),
            ));
        d.canvas.selected = Some(a);
        d.canvas.selected_nodes.insert(a);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let to_screen =
        |w: egui::Vec2| egui::pos2(min.x + pan.x + w.x * zoom, min.y + pan.y + w.y * zoom);
    let before = app.architecture_dialog.graph.free_arrows()[0].clone();

    // 从节点中心按下，拖动 +60,+40（屏幕像素 → 世界 shift = /zoom）。
    let grab = to_screen(egui::vec2(200.0 + 50.0, 200.0 + 20.0)); // 节点内部一点
    let moved = egui::pos2(grab.x + 60.0, grab.y + 40.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(grab)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: grab,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(moved)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: moved,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );

    let after = app.architecture_dialog.graph.free_arrows()[0].clone();
    let expect_shift = egui::vec2(60.0 / zoom, 40.0 / zoom);
    assert!(
        (after.start - (before.start + expect_shift)).length() < 2.0,
        "附着箭头起点应随节点平移 {expect_shift:?}：before={before:?} after={after:?}"
    );
    assert!(
        (after.end - (before.end + expect_shift)).length() < 2.0,
        "整条箭头末端也应跟随平移：before={before:?} after={after:?}"
    );
}
#[test]
fn architecture_drag_node_moves_edge_waypoints() {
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
        let a = d
            .graph
            .add_node(egui::vec2(200.0, 200.0), "A", NodeShape::Rect);
        let b = d
            .graph
            .add_node(egui::vec2(500.0, 200.0), "B", NodeShape::Rect);
        d.graph.connect(a, b);
        d.graph.add_waypoint(a, b, egui::vec2(350.0, 300.0));
        d.canvas.selected = Some(a);
        d.canvas.selected_nodes.insert(a);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let to_screen =
        |w: egui::Vec2| egui::pos2(min.x + pan.x + w.x * zoom, min.y + pan.y + w.y * zoom);
    let before_wp = app.architecture_dialog.graph.edges()[0].waypoints[0];

    let grab = to_screen(egui::vec2(250.0, 220.0));
    let moved = egui::pos2(grab.x + 60.0, grab.y + 40.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(grab)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: grab,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(moved)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: moved,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );

    let after_wp = app.architecture_dialog.graph.edges()[0].waypoints[0];
    // 期望位移以「节点实际位移」为准（吸附可能修正 drag delta），拐点必须与节点同步。
    let node_after = app.architecture_dialog.graph.nodes().next().unwrap().1.pos;
    let node_shift = node_after - egui::vec2(200.0, 200.0);
    assert!(
        node_shift.length() > 1.0,
        "节点应确实被拖动了：{node_shift:?}"
    );
    assert!(
        (after_wp - (before_wp + node_shift)).length() < 1.0,
        "连线拐点位移应与节点位移一致 node={node_shift:?}：before={before_wp:?} after={after_wp:?}"
    );
}
#[test]
fn architecture_freehand_sketch_follows_pointer_trail() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
    app.architecture_dialog.canvas.freehand_mode = true;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    // 画布中部的三段折线轨迹（斜向，非正交）。
    let p0 = egui::pos2(min.x + 120.0, min.y + 120.0);
    let p1 = egui::pos2(min.x + 220.0, min.y + 190.0);
    let p2 = egui::pos2(min.x + 340.0, min.y + 150.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p0)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p0,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p1)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p2)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p2,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let sketches = app.architecture_dialog.graph.sketches();
    assert_eq!(sketches.len(), 1, "应生成一条手绘草图");
    let pts = &sketches[0].points;
    assert!(pts.len() >= 3, "轨迹应记录多个点：{pts:?}");
    // 首末点方向保持斜向：dx/dy 都不为 0，说明没有被纠正成正交。
    let dx = (pts.last().unwrap().x - pts[0].x).abs();
    let dy = (pts.last().unwrap().y - pts[0].y).abs();
    assert!(dx > 1.0 && dy > 1.0, "手绘方向不应被纠正：{pts:?}");
}
#[test]
fn architecture_edge_fold_handle_creates_waypoints() {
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
        let a = d
            .graph
            .add_node(egui::vec2(100.0, 200.0), "源", NodeShape::Rect);
        let b = d
            .graph
            .add_node(egui::vec2(600.0, 200.0), "目标", NodeShape::Rect);
        d.graph.connect(a, b);
        let edge = d.graph.edges()[0].clone();
        d.canvas.selected_edge = Some(edge);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let edge = app.architecture_dialog.graph.edges()[0].clone();
    let handle = markd_ui_architecture::edge_fold_handle(&app.architecture_dialog.graph, &edge)
        .expect("应能算出折叠手柄");
    let handle_screen = egui::pos2(
        min.x + pan.x + handle.x * zoom,
        min.y + pan.y + handle.y * zoom,
    );
    // 拖到手柄下方 90px，制造竖直折线。
    let target = egui::pos2(handle_screen.x, handle_screen.y + 90.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(handle_screen)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: handle_screen,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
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
        vec![egui::Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let wps = &app.architecture_dialog.graph.edges()[0].waypoints;
    assert_eq!(wps.len(), 2, "折叠应生成两个拐点：{wps:?}");
    assert!(
        (wps[0].x - wps[1].x).abs() < 0.01,
        "两个拐点应共用同一竖直折线 x：{wps:?}"
    );
}
#[test]
fn architecture_curve_tool_drag_creates_s_curve() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
    app.architecture_dialog.canvas.curve_mode = true;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let p0 = egui::pos2(min.x + 80.0, min.y + 150.0);
    let p1 = egui::pos2(min.x + 320.0, min.y + 150.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p0)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p0,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p1)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p1,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let curves = app.architecture_dialog.graph.curves();
    assert_eq!(curves.len(), 1, "一拉应生成一条平滑曲线：{curves:?}");
    let c = curves[0].clone();
    let y0 = c.p0.y;
    assert!(c.at(0.25).y < y0, "前段应上凸：{c:?}");
    assert!(c.at(0.75).y > y0, "后段应下凹：{c:?}");
    assert!((c.p3.x - c.p0.x).abs() > 100.0, "终点应跟随拖拽：{c:?}");
}
#[test]
fn architecture_insert_text_node_is_editable_and_anchorless() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    let id = app.architecture_dialog.canvas.add_node_at_center(
        &mut app.architecture_dialog.graph,
        "",
        markd_ui_architecture::NodeShape::Text,
    );
    let node = app.architecture_dialog.graph.node(id).unwrap();
    assert_eq!(node.shape, markd_ui_architecture::NodeShape::Text);
    assert!(node.text.is_empty(), "插入后应为空文本等待输入");
    assert_eq!(
        app.architecture_dialog.canvas.selected,
        Some(id),
        "插入后应选中该文本节点"
    );

    // 连接点命中（无锚点）已在 architecture crate 的 text_node_has_no_connect_anchors 覆盖。
}
#[test]
fn architecture_active_tool_survives_dialog_roundtrip() {
    use crate::app::dialogs::architecture::ActiveTool;

    let mut app = test_app();
    app.home = false;
    app.open_architecture_dialog();
    assert_eq!(
        app.architecture_dialog.active_tool,
        ActiveTool::Select,
        "默认应激活选择工具"
    );

    for tool in [ActiveTool::Shape, ActiveTool::Text, ActiveTool::Connector] {
        app.architecture_dialog.active_tool = tool;
        // 重新打开走 detach 路径，验证 active_tool 被正确搬运（不会丢回默认 Select）。
        app.open_architecture_dialog();
        assert_eq!(
            app.architecture_dialog.active_tool, tool,
            "往返后激活工具应保持：{tool:?}"
        );
    }
}
#[test]
fn architecture_select_tool_marquee_selects_multiple_nodes() {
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
        d.graph.add_node(
            egui::vec2(120.0, 120.0),
            "A",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.graph.add_node(
            egui::vec2(320.0, 120.0),
            "B",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.canvas.selected = None;
    }
    assert_eq!(
        app.architecture_dialog.active_tool,
        crate::app::dialogs::architecture::ActiveTool::Select,
        "默认应激活选择工具"
    );
    assert!(
        !app.architecture_dialog.canvas.shape_draw_mode,
        "选择工具下不应画矩形，空白处拖拽用于框选"
    );
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    // 框选范围包住两个节点（世界坐标 100..400, 90..200）。
    let p0 = egui::pos2(min.x + pan.x + 80.0 * zoom, min.y + pan.y + 80.0 * zoom);
    let p1 = egui::pos2(min.x + pan.x + 420.0 * zoom, min.y + pan.y + 220.0 * zoom);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p0)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p0,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p1)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: p1,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert_eq!(
        app.architecture_dialog.graph.node_count(),
        2,
        "框选不应新增节点"
    );
    assert_eq!(
        app.architecture_dialog.canvas.selected_nodes.len(),
        2,
        "空白处拖拽应同时选中两个节点"
    );
}
#[test]
fn architecture_ime_chinese_input_keeps_text() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    let id = {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        let id = d.graph.add_node(
            egui::vec2(100.0, 100.0),
            "",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.canvas.selected = Some(id);
        id
    };
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    // 进入编辑态（模拟双击后的状态）。
    app.architecture_dialog
        .canvas
        .start_editing(&app.architecture_dialog.graph, id);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    // 模拟中文输入法多帧拼音组合（每帧 preedit），这是真实 IME 的行为。
    // 如果每帧 request_focus() 打断 IME，这些 preedit 会被清空。
    for preedit_text in ["c", "ce", "ces", "cesh", "ceshi"] {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::Ime(egui::ImeEvent::Preedit {
                text: preedit_text.into(),
                active_range_chars: Some(0..preedit_text.len()),
            })],
        );
    }
    // 按空格选词 → IME Commit 最终文字。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Ime(egui::ImeEvent::Commit("测试".into()))],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    // 按 Enter 提交编辑，验证节点文字保留了中文（没被空格/IME 抖动清空）。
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
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let text = app
        .architecture_dialog
        .graph
        .node(id)
        .map(|n| n.text.clone())
        .unwrap_or_default();
    assert!(
        text.contains("测试"),
        "中文文字应保留在节点上，不能因空格/IME 抖动消失：{text:?}"
    );
}
#[test]
fn architecture_lasso_selects_nodes_inside_trail() {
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
        d.graph.add_node(
            egui::vec2(120.0, 120.0),
            "A",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.graph.add_node(
            egui::vec2(320.0, 120.0),
            "B",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.graph.add_node(
            egui::vec2(700.0, 120.0),
            "圈外",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.canvas.clear_selection();
        d.canvas.lasso_mode = true;
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    // 世界坐标里画一个包住 A、B 但不包含"圈外"的矩形轨迹。
    let w2s = |x: f32, y: f32| egui::pos2(min.x + pan.x + x * zoom, min.y + pan.y + y * zoom);
    let trail = [
        w2s(80.0, 80.0),
        w2s(300.0, 80.0),
        w2s(500.0, 80.0),
        w2s(500.0, 200.0),
        w2s(300.0, 200.0),
        w2s(80.0, 200.0),
        w2s(80.0, 80.0),
    ];
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(trail[0])],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: trail[0],
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    for p in trail.iter().skip(1) {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(*p)],
        );
    }
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: *trail.last().unwrap(),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert_eq!(
        app.architecture_dialog.canvas.selected_nodes.len(),
        2,
        "套索应选中圈内的两个节点，实际 {:?}",
        app.architecture_dialog.canvas.selected_nodes.len()
    );
}
#[test]
fn architecture_text_menu_three_options_take_effect() {
    use markd_ui_architecture::NodeShape;

    let mut app = test_app();
    app.home = false;
    app.open_architecture_dialog();
    let id = {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        let id = d
            .graph
            .add_node(egui::vec2(0.0, 0.0), "短", NodeShape::Text);
        d.canvas.selected_nodes.insert(id);
        id
    };
    let style = markd_ui_architecture::ArchitectureStyle::default();

    // 1) 根据文字调整：设为长文字后应用，尺寸应增大。
    if let Some(node) = app.architecture_dialog.graph.node_mut(id) {
        node.text = "很长很长的一段文本内容用于验证文本框自动适应内容".to_string();
    }
    app.architecture_dialog.apply_text_size_mode(true, &style);
    let fitted = app.architecture_dialog.graph.node(id).unwrap().size;
    assert!(fitted.x > 100.0, "贴合文字后宽度应增大：{fitted:?}");
    assert!(
        app.architecture_dialog
            .graph
            .node(id)
            .unwrap()
            .text_auto_size,
        "尺寸策略应为贴合"
    );

    // 2) 不自动调整：再改更长文字，切到固定策略后尺寸保持贴合后的值。
    if let Some(node) = app.architecture_dialog.graph.node_mut(id) {
        node.text = "更加更加更加长的内容不应该改变已经固定的尺寸".to_string();
    }
    app.architecture_dialog.apply_text_size_mode(false, &style);
    let fixed = app.architecture_dialog.graph.node(id).unwrap().size;
    assert_eq!(fixed, fitted, "固定尺寸策略不应改变节点尺寸");
    assert!(
        !app.architecture_dialog
            .graph
            .node(id)
            .unwrap()
            .text_auto_size,
        "尺寸策略应为固定"
    );

    // 3) 自动换行：apply(true) 后节点换行开启，apply(false) 后关闭。
    app.architecture_dialog.apply_text_wrap(true);
    assert!(
        app.architecture_dialog.graph.node(id).unwrap().text_wrap,
        "自动换行应开启"
    );
    app.architecture_dialog.apply_text_wrap(false);
    assert!(
        !app.architecture_dialog.graph.node(id).unwrap().text_wrap,
        "自动换行应关闭"
    );
}
#[test]
fn architecture_text_menu_defaults_match_node_defaults() {
    let mut app = test_app();
    app.home = false;
    app.open_architecture_dialog();
    assert!(app.architecture_dialog.auto_wrap.is_none());
    assert!(app.architecture_dialog.text_auto_size.is_none());

    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
    // 走真实"文本按钮插入"路径。
    let id = app.architecture_dialog.insert_text_node();
    let node = app.architecture_dialog.graph.node(id).unwrap();
    assert!(
        !node.text_auto_size,
        "文本按钮插入默认不自动调整大小（下拉第一项）"
    );
    assert!(node.text_wrap, "新节点默认自动换行");
}
