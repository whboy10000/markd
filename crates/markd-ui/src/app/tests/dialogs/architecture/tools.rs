//! 架构图弹窗测试：绘图工具、多选与快捷键。
use super::super::super::harness::*;
use super::super::super::*;

#[test]
fn architecture_shape_tool_draws_shapes_by_drag() {
    use markd_ui_architecture::NodeShape;

    // 辅助：在给定 shape_kind 下拖一个矩形，返回画出的节点形状与尺寸。
    fn draw_one(
        app: &mut crate::app::MarkdApp,
        ctx: &egui::Context,
        frame: &mut eframe::Frame,
        kind: NodeShape,
        repeat: bool,
    ) -> (NodeShape, egui::Vec2, bool) {
        app.home = false;
        app.open_architecture_dialog();
        app.architecture_dialog.detached = false;
        app.architecture_dialog.library_open = false;
        app.architecture_dialog.drawer_open = false;
        app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
        app.architecture_dialog.canvas.shape_draw_mode = true;
        app.architecture_dialog.canvas.shape_draw_kind = kind;
        app.architecture_dialog.canvas.repeat_shape = repeat;
        for _ in 0..4 {
            run_real_frame_stable_ext(ctx, app, frame, vec![]);
        }
        let rect = app.architecture_dialog.canvas.last_rect.unwrap();
        let min = rect.min;
        let p0 = egui::pos2(min.x + 80.0, min.y + 80.0);
        let p1 = egui::pos2(min.x + 220.0, min.y + 160.0);
        run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(p0)]);
        run_real_frame_stable_ext(
            ctx,
            app,
            frame,
            vec![egui::Event::PointerButton {
                pos: p0,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(p1)]);
        run_real_frame_stable_ext(
            ctx,
            app,
            frame,
            vec![egui::Event::PointerButton {
                pos: p1,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let nodes: Vec<_> = app.architecture_dialog.graph.nodes().collect();
        let (shape, size) = nodes
            .first()
            .map(|(_, n)| (n.shape, n.size))
            .unwrap_or((NodeShape::Rounded, egui::Vec2::ZERO));
        (shape, size, app.architecture_dialog.canvas.shape_draw_mode)
    }

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();

    // 四种形状各自正确生成。
    let mut app = test_app();
    let (shape, size, _) = draw_one(&mut app, &ctx, &mut frame, NodeShape::Rounded, true);
    assert_eq!(shape, NodeShape::Rounded, "矩形工具应画圆角矩形");
    assert!(size.x > 80.0 && size.y > 40.0, "尺寸应跟随拖拽：{size:?}");

    let mut app = test_app();
    let (shape, _, _) = draw_one(&mut app, &ctx, &mut frame, NodeShape::Ellipse, true);
    assert_eq!(shape, NodeShape::Ellipse, "椭圆工具应画椭圆");

    let mut app = test_app();
    let (shape, _, _) = draw_one(&mut app, &ctx, &mut frame, NodeShape::Rect, true);
    assert_eq!(shape, NodeShape::Rect, "线条/曲线工具应画 Rect 形状");

    // 重复工具关闭 → 画完退出；开启 → 保持。
    let mut app = test_app();
    let (_, _, mode) = draw_one(&mut app, &ctx, &mut frame, NodeShape::Rounded, false);
    assert!(!mode, "关闭重复工具后画完应退出绘制模式");
    let mut app = test_app();
    let (_, _, mode) = draw_one(&mut app, &ctx, &mut frame, NodeShape::Rounded, true);
    assert!(mode, "开启重复工具后画完应保持绘制模式");
}
#[test]
fn architecture_multi_select_populates_all_selected_nodes() {
    use markd_ui_architecture::NodeShape;

    let mut app = test_app();
    app.home = false;
    app.open_architecture_dialog();
    {
        let d = &mut app.architecture_dialog;
        d.graph = markd_ui_architecture::ArchitectureGraph::new();
        d.graph.add_node(egui::vec2(0.0, 0.0), "A", NodeShape::Rect);
        d.graph
            .add_node(egui::vec2(200.0, 0.0), "B", NodeShape::Rect);
        d.graph
            .add_node(egui::vec2(400.0, 0.0), "C", NodeShape::Rect);
    }
    let total = app.architecture_dialog.graph.node_count();

    // 全选 action：选中全部节点。
    app.architecture_dialog
        .canvas
        .select_all(&app.architecture_dialog.graph);
    assert_eq!(
        app.architecture_dialog.canvas.selected_nodes.len(),
        total,
        "全选应选中全部 {total} 个节点"
    );
    assert!(
        app.architecture_dialog.canvas.selected.is_some(),
        "应有一个主选中节点用于手柄"
    );

    // 套索收尾的多选状态：直接验证 selected_nodes 可容纳多个且主节点是其中之一。
    app.architecture_dialog.canvas.clear_selection();
    let ids: Vec<_> = app
        .architecture_dialog
        .graph
        .nodes()
        .map(|(id, _)| id)
        .collect();
    for id in &ids {
        app.architecture_dialog.canvas.selected_nodes.insert(*id);
    }
    app.architecture_dialog.canvas.selected = ids.first().copied();
    assert_eq!(app.architecture_dialog.canvas.selected_nodes.len(), total);
    assert!(ids.contains(&app.architecture_dialog.canvas.selected.unwrap()));
}
#[test]
fn architecture_curve_can_be_selected_and_deleted_while_tool_active() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();
    // 曲线工具保持激活（模拟用户画完一条后工具仍开着）。
    app.architecture_dialog.canvas.curve_mode = true;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let p0 = egui::pos2(min.x + 80.0, min.y + 150.0);
    let p1 = egui::pos2(min.x + 320.0, min.y + 150.0);
    // 画一条曲线。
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
    assert_eq!(app.architecture_dialog.graph.curves().len(), 1);

    // 点曲线中点（曲线上的真实点，S 形中点仍在 y0 附近）以选中。
    let mid_world = app.architecture_dialog.graph.curves()[0].at(0.5);
    let mid_screen = egui::pos2(
        min.x + pan.x + mid_world.x * zoom,
        min.y + pan.y + mid_world.y * zoom,
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(mid_screen)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: mid_screen,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: mid_screen,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    // 点击曲线不应再新建一条曲线（应仍是 1 条），且应被选中。
    assert_eq!(
        app.architecture_dialog.graph.curves().len(),
        1,
        "点击已有曲线不应新建曲线"
    );

    // 点击曲线后应处于选中态。
    assert!(
        app.architecture_dialog
            .canvas
            .selected_curve_index()
            .is_some(),
        "点击曲线应选中它"
    );
    // 按 Delete 删除选中的曲线：先单独一帧保持 hover，再发按键。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(mid_screen)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.graph.curves().len(),
        0,
        "选中曲线后按 Delete 应删除"
    );
}
#[test]
fn architecture_four_tools_switch_modes_exclusively() {
    use crate::app::dialogs::architecture::ActiveTool;

    let mut app = test_app();
    app.home = false;
    app.open_architecture_dialog();
    // 模拟曲线工具激活（用户画过曲线）。
    app.architecture_dialog.active_tool = ActiveTool::Connector;
    app.architecture_dialog.canvas.curve_mode = true;
    assert!(app.architecture_dialog.canvas.curve_mode);

    // 切到"选择"：所有绘制模式都要关闭。
    app.architecture_dialog.activate_tool(ActiveTool::Select);
    {
        let c = &app.architecture_dialog.canvas;
        assert_eq!(app.architecture_dialog.active_tool, ActiveTool::Select);
        assert!(!c.curve_mode, "切到选择后曲线模式应关闭");
        assert!(!c.shape_draw_mode && !c.lasso_mode && !c.freehand_mode && !c.free_arrow_mode);
    }

    // 切到"形状"：shape_draw_mode 开启，其余关闭。
    app.architecture_dialog.activate_tool(ActiveTool::Shape);
    {
        let c = &app.architecture_dialog.canvas;
        assert_eq!(app.architecture_dialog.active_tool, ActiveTool::Shape);
        assert!(c.shape_draw_mode, "形状工具应开启绘制模式");
        assert!(!c.curve_mode && !c.lasso_mode && !c.freehand_mode && !c.free_arrow_mode);
    }

    // 切到"文本"：所有绘制模式关闭（文本是点主体插入）。
    app.architecture_dialog.activate_tool(ActiveTool::Text);
    {
        let c = &app.architecture_dialog.canvas;
        assert!(
            !c.shape_draw_mode
                && !c.curve_mode
                && !c.lasso_mode
                && !c.freehand_mode
                && !c.free_arrow_mode
        );
    }

    // 切到"连接线"：free_arrow_mode 开启，其余关闭。
    app.architecture_dialog.activate_tool(ActiveTool::Connector);
    {
        let c = &app.architecture_dialog.canvas;
        assert!(c.free_arrow_mode, "连接线工具应开启自由箭头模式");
        assert!(!c.shape_draw_mode && !c.curve_mode && !c.lasso_mode && !c.freehand_mode);
    }
}
#[test]
fn architecture_double_click_curve_opens_text_editor() {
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
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let p0 = egui::pos2(min.x + 80.0, min.y + 150.0);
    let p1 = egui::pos2(min.x + 300.0, min.y + 150.0);

    // 画一条曲线。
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
    assert_eq!(app.architecture_dialog.graph.curves().len(), 1);

    // 双击曲线中点：两次完整的按下+松开。
    let mid_world = app.architecture_dialog.graph.curves()[0].at(0.5);
    let mid = egui::pos2(
        min.x + pan.x + mid_world.x * zoom,
        min.y + pan.y + mid_world.y * zoom,
    );
    for _ in 0..2 {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(mid)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: mid,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: mid,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
    let info = app.architecture_dialog.canvas.editing_free_text_info();
    assert!(info.is_some(), "双击曲线应进入文字编辑态，实际 {info:?}");
    assert_eq!(
        info.unwrap().0,
        markd_ui_architecture::FreeTextTarget::Curve
    );
}
#[test]
fn architecture_ctrl_a_selects_all_nodes() {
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
        d.graph
            .add_node(egui::vec2(100.0, 100.0), "A", NodeShape::Rect);
        d.graph
            .add_node(egui::vec2(300.0, 100.0), "B", NodeShape::Rect);
        d.graph
            .add_node(egui::vec2(500.0, 100.0), "C", NodeShape::Rect);
        let first = d.graph.nodes().next().unwrap().0;
        d.canvas.selected_nodes.insert(first);
        d.canvas.selected = Some(first);
    }
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let hover = egui::pos2(
        rect.min.x + rect.width() * 0.5,
        rect.min.y + rect.height() * 0.5,
    );

    // 鼠标移到画布上（满足 hover 前提），按 Ctrl+A。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(hover)],
    );
    let mods = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(mods),
            egui::Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: mods,
            },
        ],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.canvas.selected_nodes.len(),
        3,
        "Ctrl+A 应选中画布上全部 3 个节点"
    );
}
#[test]
fn architecture_ctrl_a_after_rotate_selects_all() {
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
        d.graph
            .add_node(egui::vec2(100.0, 100.0), "A", NodeShape::Rounded);
        d.graph
            .add_node(egui::vec2(300.0, 100.0), "B", NodeShape::Rounded);
        let first = d.graph.nodes().next().unwrap().0;
        d.canvas.selected = Some(first);
        d.canvas.selected_nodes.insert(first);
    }
    for _ in 0..3 {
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
    let handle = egui::pos2(center.x, min.y + pan.y + (node.pos.y - 4.0 - 32.0) * zoom);

    // 模拟旋转：按下手柄→拖动→松开。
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
            handle.x + 40.0,
            center.y,
        ))],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: egui::pos2(handle.x + 40.0, center.y),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    // 旋转后按 Ctrl+A。
    let mods = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::ModifiersChanged(mods)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: mods,
        }],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.canvas.selected_nodes.len(),
        2,
        "旋转节点后 Ctrl+A 应全选全部 2 个节点"
    );
}
#[test]
fn architecture_command_a_selects_all_nodes() {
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
            egui::vec2(100.0, 100.0),
            "A",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.graph.add_node(
            egui::vec2(300.0, 100.0),
            "B",
            markd_ui_architecture::NodeShape::Rect,
        );
    }
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let hover = egui::pos2(
        rect.min.x + rect.width() * 0.5,
        rect.min.y + rect.height() * 0.5,
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(hover)],
    );
    let mods = egui::Modifiers {
        mac_cmd: true,
        ..Default::default()
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::ModifiersChanged(mods)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: mods,
        }],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.canvas.selected_nodes.len(),
        2,
        "Command+A 应选中全部 2 个节点"
    );
}
#[test]
fn architecture_ctrl_a_delete_removes_free_shapes() {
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
            egui::vec2(50.0, 50.0),
            "节点",
            markd_ui_architecture::NodeShape::Rect,
        );
        d.graph
            .add_curve(markd_ui_architecture::ArchCurve::from_drag(
                egui::vec2(0.0, 150.0),
                egui::vec2(250.0, 150.0),
            ));
        d.graph.add_sketch(markd_ui_architecture::ArchSketch {
            points: vec![
                egui::vec2(0.0, 250.0),
                egui::vec2(120.0, 270.0),
                egui::vec2(250.0, 250.0),
            ],
            text: String::new(),
        });
        d.graph
            .add_free_arrow(markd_ui_architecture::ArchFreeArrow::new(
                egui::vec2(0.0, 350.0),
                egui::vec2(250.0, 350.0),
            ));
    }
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let hover = egui::pos2(
        rect.min.x + rect.width() * 0.5,
        rect.min.y + rect.height() * 0.5,
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(hover)],
    );

    // Ctrl+A 全选。
    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::ModifiersChanged(ctrl)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: ctrl,
        }],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.architecture_dialog.canvas.selected_curves.len(), 1);
    assert_eq!(app.architecture_dialog.canvas.selected_sketches.len(), 1);
    assert_eq!(app.architecture_dialog.canvas.selected_free_arrows.len(), 1);

    // Delete 删除全部：先清空修饰键并保持 hover。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            egui::Event::PointerMoved(hover),
        ],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.architecture_dialog.graph.node_count(), 0, "节点应删除");
    assert_eq!(
        app.architecture_dialog.graph.curves().len(),
        0,
        "曲线应删除"
    );
    assert_eq!(
        app.architecture_dialog.graph.sketches().len(),
        0,
        "草图应删除"
    );
    assert_eq!(
        app.architecture_dialog.graph.free_arrows().len(),
        0,
        "箭头应删除"
    );
}
#[test]
fn architecture_marquee_selects_free_shapes() {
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
        d.graph
            .add_curve(markd_ui_architecture::ArchCurve::from_drag(
                egui::vec2(120.0, 120.0),
                egui::vec2(300.0, 120.0),
            ));
        d.graph.add_sketch(markd_ui_architecture::ArchSketch {
            points: vec![
                egui::vec2(120.0, 180.0),
                egui::vec2(200.0, 190.0),
                egui::vec2(300.0, 180.0),
            ],
            text: String::new(),
        });
        d.canvas.clear_selection();
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let w2s = |x: f32, y: f32| egui::pos2(min.x + pan.x + x * zoom, min.y + pan.y + y * zoom);
    // 框住曲线和草图（世界 100..330, 90..220）。
    let p0 = w2s(80.0, 80.0);
    let p1 = w2s(340.0, 220.0);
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
        app.architecture_dialog.canvas.selected_curves.len(),
        1,
        "框选应选中曲线"
    );
    assert_eq!(
        app.architecture_dialog.canvas.selected_sketches.len(),
        1,
        "框选应选中草图"
    );
}
#[test]
fn architecture_line_and_bezier_tools_full_lifecycle() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    app.architecture_dialog.graph = markd_ui_architecture::ArchitectureGraph::new();

    // 辅助：在给定绘制模式下拖一条线。
    fn draw_one(app: &mut crate::app::MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame) {
        for _ in 0..3 {
            run_real_frame_stable_ext(ctx, app, frame, vec![]);
        }
        let rect = app.architecture_dialog.canvas.last_rect.unwrap();
        let min = rect.min;
        let p0 = egui::pos2(min.x + 80.0, min.y + 150.0);
        let p1 = egui::pos2(min.x + 300.0, min.y + 150.0);
        run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(p0)]);
        run_real_frame_stable_ext(
            ctx,
            app,
            frame,
            vec![egui::Event::PointerButton {
                pos: p0,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(p1)]);
        run_real_frame_stable_ext(
            ctx,
            app,
            frame,
            vec![egui::Event::PointerButton {
                pos: p1,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }

    // 线条工具：无箭头直线。
    app.architecture_dialog.canvas.line_draw_mode = true;
    draw_one(&mut app, &ctx, &mut frame);
    assert_eq!(
        app.architecture_dialog.graph.lines().len(),
        1,
        "应画出一条直线"
    );
    assert_eq!(app.architecture_dialog.graph.beziers().len(), 0);
    assert!(
        app.architecture_dialog
            .canvas
            .selected_line_index()
            .is_some(),
        "画完应选中直线"
    );

    // 贝塞尔工具：拱形曲线。
    app.architecture_dialog.canvas.line_draw_mode = false;
    app.architecture_dialog.canvas.bezier_draw_mode = true;
    draw_one(&mut app, &ctx, &mut frame);
    assert_eq!(
        app.architecture_dialog.graph.beziers().len(),
        1,
        "应画出一条贝塞尔曲线"
    );
    assert!(
        app.architecture_dialog
            .canvas
            .selected_bezier_index()
            .is_some(),
        "画完应选中曲线"
    );

    // 双击贝塞尔曲线中点 → 进入文字编辑。
    let rect = app.architecture_dialog.canvas.last_rect.unwrap();
    let min = rect.min;
    let zoom = app.architecture_dialog.canvas.zoom;
    let pan = app.architecture_dialog.canvas.pan;
    let mid_w = app.architecture_dialog.graph.beziers()[0].at(0.5);
    let mid = egui::pos2(
        min.x + pan.x + mid_w.x * zoom,
        min.y + pan.y + mid_w.y * zoom,
    );
    for _ in 0..2 {
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(mid)],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: mid,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: mid,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
    let info = app.architecture_dialog.canvas.editing_free_text_info();
    assert!(info.is_some(), "双击贝塞尔应进入文字编辑：{info:?}");
    assert_eq!(
        info.unwrap().0,
        markd_ui_architecture::FreeTextTarget::Bezier
    );

    // 全选 + Delete 应删掉直线和贝塞尔。
    app.architecture_dialog.canvas.cancel_free_text_edit();
    let hover = egui::pos2(min.x + rect.width() * 0.5, min.y + rect.height() * 0.5);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(hover)],
    );
    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::ModifiersChanged(ctrl)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: ctrl,
        }],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            egui::Event::PointerMoved(hover),
        ],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.graph.lines().len(),
        0,
        "直线应被删除"
    );
    assert_eq!(
        app.architecture_dialog.graph.beziers().len(),
        0,
        "贝塞尔应被删除"
    );
}
