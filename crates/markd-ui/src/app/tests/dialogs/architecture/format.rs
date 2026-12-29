//! 架构图弹窗测试：层级、分组、变换与对齐。
use super::super::super::harness::*;
use super::super::super::*;

#[test]
fn architecture_position_dropdown_adjusts_z_order() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape, ZOrderMove};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(40.0, 40.0), "A", NodeShape::Rounded);
    let b = graph.add_node(egui::vec2(60.0, 50.0), "B", NodeShape::Rounded);
    let c = graph.add_node(egui::vec2(80.0, 60.0), "C", NodeShape::Rounded);
    if let Some(node) = graph.node_mut(a) {
        node.style.z_order = Some(0);
    }
    if let Some(node) = graph.node_mut(b) {
        node.style.z_order = Some(1);
    }
    if let Some(node) = graph.node_mut(c) {
        node.style.z_order = Some(2);
    }
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.selected = Some(c);
    app.architecture_dialog.canvas.selected_nodes.clear();
    app.architecture_dialog.canvas.selected_nodes.insert(c);

    let find_text = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };

    // 等布局稳定后找到「位置」按钮（文字在按钮中间偏左，点它即可展开菜单）。
    let mut position_btn = None;
    for _ in 0..4 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        if let Some(p) = find_text(&shapes, "位置") {
            // 排除菜单弹窗里的标题：菜单关闭时只会命中按钮上的文字。
            position_btn = Some(p);
        }
    }
    let position_btn = position_btn.expect("开始页应渲染「位置」按钮");

    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(position_btn)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(position_btn, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(position_btn, false)],
    );

    // 菜单展开后应包含四个层级动作。
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in ["置于顶层", "置于底层", "上移一层", "下移一层"] {
        if find_text(&shapes, label).is_none() {
            let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
            shapes = next;
            assert!(
                find_text(&shapes, label).is_some(),
                "位置下拉菜单应含「{label}」"
            );
        }
    }
    // 当前选中的是最顶层 C：置顶/上移禁用，置底/下移可用。
    assert_eq!(
        app.architecture_dialog.graph.z_order_availability(&[c]),
        (false, true)
    );
    let bottom_item = find_text(&shapes, "置于底层").expect("应找到「置于底层」");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(bottom_item)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(bottom_item, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(bottom_item, false)],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.graph.ordered_node_ids(),
        vec![c, a, b],
        "点击「置于底层」应把选中节点移到最底层"
    );

    // 菜单关闭后再操作一次：C 已在底层，置顶应可用。
    let mut position_btn2 = None;
    for _ in 0..3 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        if find_text(&shapes, "置于顶层").is_none() {
            position_btn2 = find_text(&shapes, "位置");
        }
    }
    let position_btn2 = position_btn2.expect("菜单关闭后应只剩按钮上的「位置」");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(position_btn2)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(position_btn2, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(position_btn2, false)],
    );
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let mut top_item = find_text(&shapes, "置于顶层");
    if top_item.is_none() {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
        top_item = find_text(&shapes, "置于顶层");
    }
    let top_item = top_item.expect("再次展开应找到「置于顶层」");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(top_item)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(top_item, true)],
    );
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(top_item, false)],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.graph.ordered_node_ids(),
        vec![a, b, c],
        "点击「置于顶层」应把选中节点移到最顶层"
    );

    // 连续操作：上移一层 / 下移一层使用同一套层级重排。
    let mut g = app.architecture_dialog.graph.clone();
    assert!(g.apply_z_order(&[a], ZOrderMove::Forward));
    assert_eq!(g.ordered_node_ids(), vec![b, a, c]);
    // b 已在最底层，下移是空操作。
    assert!(!g.apply_z_order(&[b], ZOrderMove::Backward));
    // a 下移一层回到 b 下方。
    assert!(g.apply_z_order(&[a], ZOrderMove::Backward));
    assert_eq!(g.ordered_node_ids(), vec![a, b, c]);
}
#[test]
fn architecture_group_dropdown_groups_and_ungroups_selection() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(60.0, 60.0), "A", NodeShape::Rounded);
    let b = graph.add_node(egui::vec2(90.0, 90.0), "B", NodeShape::Rounded);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    app.architecture_dialog.canvas.selected_nodes.insert(a);
    app.architecture_dialog.canvas.selected_nodes.insert(b);

    let find_texts = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Vec<egui::Pos2> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .collect()
    };
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
            run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(pos)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, true)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, false)]);
        };

    let mut group_btn = None;
    for _ in 0..4 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        if let Some(p) = find_texts(&shapes, "组合").first().copied() {
            group_btn = Some(p);
        }
    }
    let group_btn = group_btn.expect("开始页应渲染「组合」按钮");

    click_at(&ctx, &mut app, &mut frame, group_btn);
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        if find_texts(&shapes, "取消组合").is_empty() {
            let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
            shapes = next;
        }
    }
    let _group_item = find_texts(&shapes, "组合")
        .into_iter()
        .find(|p| p.y > group_btn.y + 6.0)
        .expect("下拉菜单应含「组合」条目");
    let ungroup_item = find_texts(&shapes, "取消组合")
        .into_iter()
        .next()
        .expect("下拉菜单应含「取消组合」条目");

    // 当前还没有分组：点击禁用的「取消组合」不应产生任何变化。
    click_at(&ctx, &mut app, &mut frame, ungroup_item);
    let (mut shapes_after_disabled, _) =
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.graph.groups().count(),
        0,
        "没有分组时取消组合应无效"
    );

    // 若菜单因点击已关闭，则重新展开后再点「组合」。
    let mut group_item = find_texts(&shapes_after_disabled, "组合")
        .into_iter()
        .find(|p| p.y > group_btn.y + 6.0);
    if group_item.is_none() {
        click_at(&ctx, &mut app, &mut frame, group_btn);
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes_after_disabled = next;
        group_item = find_texts(&shapes_after_disabled, "组合")
            .into_iter()
            .find(|p| p.y > group_btn.y + 6.0);
    }
    let group_item = group_item.expect("应能再次找到下拉菜单的「组合」条目");

    // 点击「组合」：应为 A、B 建立分组并记录 selected_group。
    click_at(&ctx, &mut app, &mut frame, group_item);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.graph.groups().count(),
        1,
        "点击「组合」应新建一个分组"
    );
    let (group_id, group) = app.architecture_dialog.graph.groups().next().unwrap();
    assert_eq!(group.members.len(), 2);
    assert!(group.members.contains(&a) && group.members.contains(&b));
    assert_eq!(
        app.architecture_dialog.canvas.selected_group,
        Some(group_id),
        "组合后应选中新建的分组"
    );

    // 重新展开菜单，点击「取消组合」应删除分组。
    let mut group_btn2 = None;
    for _ in 0..3 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        if find_texts(&shapes, "取消组合").is_empty() {
            group_btn2 = find_texts(&shapes, "组合").first().copied();
        }
    }
    let group_btn2 = group_btn2.expect("菜单关闭后应只剩按钮上的「组合」");
    click_at(&ctx, &mut app, &mut frame, group_btn2);
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        if find_texts(&shapes, "取消组合").is_empty() {
            let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
            shapes = next;
        }
    }
    let ungroup_item2 = find_texts(&shapes, "取消组合")
        .into_iter()
        .next()
        .expect("再次展开应找到「取消组合」");
    click_at(&ctx, &mut app, &mut frame, ungroup_item2);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.architecture_dialog.graph.groups().count(),
        0,
        "点击「取消组合」应删除分组"
    );
    assert_eq!(app.architecture_dialog.canvas.selected_group, None);
}
#[test]
fn architecture_flip_dropdown_toggles_horizontal_and_vertical_mirror() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(80.0, 80.0), "箭头", NodeShape::RightTriangle);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    app.architecture_dialog.canvas.selected_nodes.insert(a);

    let text_center = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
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
            run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(pos)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, true)]);
            run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, false)]);
        };

    let mut flip_btn = None;
    for _ in 0..4 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        if let Some(p) = text_center(&shapes, "翻转") {
            flip_btn = Some(p);
        }
    }
    let flip_btn = flip_btn.expect("开始页应渲染「翻转」按钮");

    // 展开下拉菜单：应出现「镜像:」标签与两个图标按钮。
    click_at(&ctx, &mut app, &mut frame, flip_btn);
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        if text_rect(&shapes, "镜像:").is_none() {
            let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
            shapes = next;
        }
    }
    let mirror_label = text_rect(&shapes, "镜像:").expect("下拉菜单应含「镜像:」标签");
    let row_y = mirror_label.center().y;
    let first_x = mirror_label.right() + 27.0;

    // 点击第一个图标按钮（左右镜像）。
    click_at(&ctx, &mut app, &mut frame, egui::pos2(first_x, row_y));
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let node = app.architecture_dialog.graph.node(a).unwrap();
    assert_eq!(
        node.style.flip_h,
        Some(true),
        "点击左右镜像应设置水平翻转标记"
    );
    assert_eq!(node.style.flip_v.unwrap_or(false), false);

    // 重新展开菜单，点击第二个图标按钮（上下镜像）。
    let mut flip_btn2 = None;
    for _ in 0..4 {
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        if text_rect(&shapes, "镜像:").is_none() {
            flip_btn2 = text_center(&shapes, "翻转");
        }
    }
    let flip_btn2 = flip_btn2.expect("菜单关闭后应只剩按钮上的「翻转」");
    click_at(&ctx, &mut app, &mut frame, flip_btn2);
    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        if text_rect(&shapes, "镜像:").is_none() {
            let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
            shapes = next;
        }
    }
    let mirror_label2 = text_rect(&shapes, "镜像:").expect("再次展开应找到「镜像:」");
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(mirror_label2.right() + 61.0, mirror_label2.center().y),
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let node = app.architecture_dialog.graph.node(a).unwrap();
    assert_eq!(node.style.flip_h, Some(true));
    assert_eq!(
        node.style.flip_v,
        Some(true),
        "点击上下镜像应设置垂直翻转标记"
    );
}
#[test]
fn architecture_rotate_dropdown_rotates_resets_and_snaps_selection() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(80.0, 80.0), "A", NodeShape::Rounded);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    app.architecture_dialog.canvas.selected_nodes.insert(a);

    let text_center = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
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
    let find_rotate_button =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame| -> egui::Pos2 {
            let mut found = None;
            for _ in 0..4 {
                let (shapes, _) =
                    run_real_frame_stable_ext_with_width(ctx, app, frame, vec![], 1600.0);
                if text_rect(&shapes, "旋转:").is_none()
                    && let Some(p) = text_center(&shapes, "旋转")
                {
                    found = Some(p);
                }
            }
            found.expect("应能找到「旋转」按钮")
        };
    let open_menu =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame| -> egui::Rect {
            let btn = find_rotate_button(ctx, app, frame);
            click_at(ctx, app, frame, btn);
            let (mut shapes, _) =
                run_real_frame_stable_ext_with_width(ctx, app, frame, vec![], 1600.0);
            for _ in 0..2 {
                if text_rect(&shapes, "旋转:").is_none() {
                    let (next, _) =
                        run_real_frame_stable_ext_with_width(ctx, app, frame, vec![], 1600.0);
                    shapes = next;
                }
            }
            text_rect(&shapes, "旋转:").expect("下拉菜单应含「旋转:」标签")
        };

    for _ in 0..10 {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    }
    // 顺时针 90°：从 0° 转到 π/2 弧度（而不是旧实现里的 90 弧度）。
    let label = open_menu(&ctx, &mut app, &mut frame);
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(label.right() + 23.0, label.center().y),
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let rot = app
        .architecture_dialog
        .graph
        .node(a)
        .unwrap()
        .style
        .rotation
        .expect("顺时针旋转应写入旋转角");
    assert!((rot.to_degrees() - 90.0).abs() < 0.1, "rot = {rot}");

    // 逆时针 90°：回到 0°（回正后清空 rotation）。
    let label = open_menu(&ctx, &mut app, &mut frame);
    let (sh90, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let has90 = sh90.iter().any(|cs| match &cs.shape {
        egui::Shape::Text(t) => t.galley.text().contains("90"),
        _ => false,
    });
    assert!(has90, "角度输入框应显示当前选中节点的旋转角度");
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(label.right() + 56.0, label.center().y),
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        app.architecture_dialog
            .graph
            .node(a)
            .unwrap()
            .style
            .rotation
            .is_none(),
        "逆时针旋转后应回到 0°"
    );

    // 自动调整角度：100° 吸附到最近的 90°（90°）。
    app.architecture_dialog
        .graph
        .node_mut(a)
        .unwrap()
        .style
        .rotation = Some(100.0_f32.to_radians());
    let label = open_menu(&ctx, &mut app, &mut frame);
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(label.right() + 122.0, label.center().y),
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let rot = app
        .architecture_dialog
        .graph
        .node(a)
        .unwrap()
        .style
        .rotation
        .expect("自动调整后仍有旋转角");
    assert!(
        (rot.to_degrees() - 90.0).abs() < 0.1,
        "自动调整应吸附到 90°，实际 {}",
        rot.to_degrees()
    );

    // 回正：直接清空旋转角。
    app.architecture_dialog
        .graph
        .node_mut(a)
        .unwrap()
        .style
        .rotation = Some(120.0_f32.to_radians());
    let label = open_menu(&ctx, &mut app, &mut frame);
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(label.right() + 89.0, label.center().y),
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        app.architecture_dialog
            .graph
            .node(a)
            .unwrap()
            .style
            .rotation
            .is_none(),
        "回正应清空旋转角"
    );
}
#[test]
fn architecture_align_dropdown_aligns_and_shows_three_groups() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(220.0, 90.0), "A", NodeShape::Rounded);
    let b = graph.add_node(egui::vec2(420.0, 210.0), "B", NodeShape::Rounded);
    let c = graph.add_node(egui::vec2(620.0, 150.0), "C", NodeShape::Rounded);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    for id in [a, b, c] {
        app.architecture_dialog.canvas.selected_nodes.insert(id);
    }

    let text_center = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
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
    let find_align_button =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame| -> egui::Pos2 {
            let mut found = None;
            for _ in 0..10 {
                let (shapes, _) =
                    run_real_frame_stable_ext_with_width(ctx, app, frame, vec![], 1600.0);
                if text_rect(&shapes, "对齐 :").is_none()
                    && let Some(p) = text_center(&shapes, "对齐")
                {
                    found = Some(p);
                }
            }
            found.expect("应能找到「对齐」按钮")
        };
    let open_menu =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame| -> egui::Rect {
            let btn = find_align_button(ctx, app, frame);
            click_at(ctx, app, frame, btn);
            let (mut shapes, _) =
                run_real_frame_stable_ext_with_width(ctx, app, frame, vec![], 1600.0);
            for _ in 0..2 {
                if text_rect(&shapes, "对齐 :").is_none() {
                    let (next, _) =
                        run_real_frame_stable_ext_with_width(ctx, app, frame, vec![], 1600.0);
                    shapes = next;
                }
            }
            text_rect(&shapes, "对齐 :").expect("下拉菜单应含「对齐 :」标签")
        };

    let label = open_menu(&ctx, &mut app, &mut frame);
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    assert!(
        text_rect(&shapes, "等距分布 :").is_some(),
        "应显示「等距分布 :」分组"
    );
    assert!(
        text_rect(&shapes, "间距设置 :").is_some(),
        "应显示「间距设置 :」分组"
    );
    assert!(
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains("mm"),
            _ => false,
        }),
        "间距输入框应带 mm 单位"
    );

    // 第一行第一列：左对齐图标按钮。
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(label.left() + 23.0, label.center().y + 23.0),
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let ax = app.architecture_dialog.graph.node(a).unwrap().pos.x;
    let bx = app.architecture_dialog.graph.node(b).unwrap().pos.x;
    let cx = app.architecture_dialog.graph.node(c).unwrap().pos.x;
    assert!(
        (ax - 220.0).abs() < 0.01 && (bx - ax).abs() < 0.01 && (cx - ax).abs() < 0.01,
        "左对齐后三节点 x 应一致：{ax} {bx} {cx}"
    );

    // 重新展开，点击「等距分布」第一行第一列的「垂直等间距（间隙相等）」图标：
    // 首尾节点不动，中间节点按相等间隙排布。
    {
        let g = &mut app.architecture_dialog.graph;
        g.node_mut(a).unwrap().pos.y = 100.0;
        g.node_mut(c).unwrap().pos.y = 220.0;
        g.node_mut(b).unwrap().pos.y = 400.0;
    }
    let _ = open_menu(&ctx, &mut app, &mut frame);
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let dist_label = text_rect(&shapes, "等距分布 :").expect("应找到等距分布标签");
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(dist_label.left() + 17.0, dist_label.center().y + 23.0),
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let g = &app.architecture_dialog.graph;
    let h = g.node(a).unwrap().size.y;
    let ha = g.node(a).unwrap().pos.y;
    let hc = g.node(c).unwrap().pos.y;
    let hb = g.node(b).unwrap().pos.y;
    let gap1 = hc - (ha + h);
    let gap2 = hb - (hc + h);
    assert!(
        (gap1 - gap2).abs() < 0.01 && gap1 > 0.0,
        "垂直等间距后两段间隙应相等：{gap1} vs {gap2}"
    );
}
#[test]
fn architecture_size_dropdown_shows_groups_and_equalizes_size() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(80.0, 80.0), "A", NodeShape::Rounded);
    let b = graph.add_node(egui::vec2(360.0, 200.0), "B", NodeShape::Rounded);
    graph.node_mut(a).unwrap().size = egui::vec2(100.0, 50.0);
    graph.node_mut(b).unwrap().size = egui::vec2(160.0, 90.0);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    app.architecture_dialog.canvas.selected_nodes.insert(a);
    app.architecture_dialog.canvas.selected_nodes.insert(b);

    let text_center = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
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

    let mut size_btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if text_rect(&shapes, "大小 :").is_none()
            && let Some(p) = text_center(&shapes, "大小")
        {
            size_btn = Some(p);
        }
    }
    let size_btn = size_btn.expect("应能找到「大小」按钮");
    click_at(&ctx, &mut app, &mut frame, size_btn);
    let (mut shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    for _ in 0..2 {
        if text_rect(&shapes, "大小 :").is_none() {
            let (next, _) =
                run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
            shapes = next;
        }
    }
    for label in [
        "大小 :",
        "X/Y 位置 :",
        "等大小 :",
        "视图",
        "单位 :",
        "精确度 :",
        "记住我的选择",
    ] {
        assert!(
            text_rect(&shapes, label).is_some(),
            "大小菜单应含「{label}」"
        );
    }
    assert!(
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains("mm"),
            _ => false,
        }),
        "宽高/位置输入框应带 mm 单位"
    );

    // 点击「等大小」第四列「等尺寸」图标：两节点都变成最大宽高。
    let eq_label = text_rect(&shapes, "等大小 :").expect("应找到等大小标签");
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(eq_label.left() + 231.0, eq_label.center().y + 23.0),
    );
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let sa = app.architecture_dialog.graph.node(a).unwrap().size;
    let sb = app.architecture_dialog.graph.node(b).unwrap().size;
    assert!(
        (sa.x - 160.0).abs() < 0.01
            && (sa.y - 90.0).abs() < 0.01
            && (sb.x - 160.0).abs() < 0.01
            && (sb.y - 90.0).abs() < 0.01,
        "等尺寸后两节点宽高应一致：{sa:?} {sb:?}"
    );
}
#[test]
fn architecture_lock_dropdown_has_three_groups_and_one_click_lock() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(120.0, 120.0), "A", NodeShape::Rounded);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();
    app.architecture_dialog.canvas.selected = Some(a);
    app.architecture_dialog.canvas.selected_nodes.insert(a);

    let text_centers = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Vec<egui::Pos2> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .collect()
    };
    let text_center = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        text_centers(shapes, label).into_iter().next()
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

    let mut lock_btn = None;
    for _ in 0..10 {
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        if text_center(&shapes, "锁定高度").is_none()
            && let Some(p) = text_center(&shapes, "锁定")
        {
            lock_btn = Some(p);
        }
    }
    let lock_btn = lock_btn.expect("应能找到「锁定」按钮");
    click_at(&ctx, &mut app, &mut frame, lock_btn);
    let (mut shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    for _ in 0..2 {
        if text_center(&shapes, "锁定高度").is_none() {
            let (next, _) =
                run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
            shapes = next;
        }
    }
    for label in [
        "一键锁定",
        "大小",
        "锁定高度",
        "锁定宽度",
        "锁定纵横比",
        "位置",
        "锁定水平位置",
        "锁定垂直位置",
        "锁定旋转",
        "锁定起点",
        "锁定终点",
    ] {
        assert!(
            text_center(&shapes, label).is_some(),
            "锁定菜单应含「{label}」"
        );
    }
    assert!(
        text_center(&shapes, "阻止取消组合").is_none()
            && text_center(&shapes, "锁定样式").is_none(),
        "锁定菜单只保留三组，不应再有行为/样式分组"
    );

    // 点击「一键锁定」下方的 checkbox（同名文字取最下面那个）。
    let one_click = text_centers(&shapes, "一键锁定")
        .into_iter()
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .expect("一键锁定应出现标题与复选项");
    click_at(&ctx, &mut app, &mut frame, one_click);
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let flags = app
        .architecture_dialog
        .graph
        .node(a)
        .unwrap()
        .style
        .lock_flags
        .unwrap_or(0);
    assert_eq!(
        flags & 0x1FF,
        0x1FF,
        "一键锁定应置位全部大小/位置锁定项：{flags:#x}"
    );
}
#[test]
fn architecture_replace_shape_dropdown_applies_basic_shape() {
    use markd_ui_architecture::{ArchitectureGraph, NodeShape};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 0;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(120.0, 120.0), "A", NodeShape::Rounded);
    graph.node_mut(a).unwrap().size = egui::vec2(160.0, 90.0);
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
        if let Some(r) = text_rect(&shapes, "替换") {
            btn = Some(r);
        }
    }
    let btn = btn.expect("应能找到「替换」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    // 菜单展开后必须还在（点击按钮只展开，不替换）。
    assert!(
        app.architecture_dialog.graph.node(a).unwrap().shape == NodeShape::Rounded,
        "仅展开菜单不应替换形状"
    );
    // 找到第一行第一列（正方形）单元格：按钮左缘 + 菜单内边距 + 半格。
    let btn_left = btn.left() - 16.5;
    let first_cell = egui::pos2(btn_left + 29.0, btn.center().y + 11.0 + 29.0);
    click_at(&ctx, &mut app, &mut frame, first_cell);
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let node = app.architecture_dialog.graph.node(a).unwrap();
    assert_eq!(node.shape, NodeShape::Rect, "点击正方形应替换为矩形形状");
    assert_eq!(
        node.size,
        egui::vec2(90.0, 90.0),
        "正方形应同步为正方形尺寸"
    );
    let _ = shapes;
}
