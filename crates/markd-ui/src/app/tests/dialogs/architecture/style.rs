//! 架构图弹窗测试：跳转样式、主题与美化。
use super::super::super::harness::*;
use super::super::super::*;

#[test]
fn architecture_jump_style_dropdown_updates_logic_and_style() {
    use markd_ui_architecture::{ArchitectureGraph, JumpLogic, JumpStyle};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 2;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    assert_eq!(
        app.architecture_dialog.graph.jump_logic(),
        JumpLogic::Earlier
    );
    assert_eq!(app.architecture_dialog.graph.jump_style(), JumpStyle::Gap);

    let find_text = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley
                    .text()
                    .trim_start_matches(|c: char| c == '✓' || c == ' ')
                    == label =>
            {
                Some(t.visual_bounding_rect())
            }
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
    let frame_shapes = |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame| {
        run_real_frame_stable_ext_with_width(ctx, app, frame, vec![], 1600.0).0
    };

    let mut shapes = Vec::new();
    for _ in 0..10 {
        shapes = frame_shapes(&ctx, &mut app, &mut frame);
    }
    let jump_btn = find_text(&shapes, "跳线样式").expect("样式页应有「跳线样式」按钮");
    click_at(&ctx, &mut app, &mut frame, jump_btn.center());
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    assert!(
        find_text(&shapes, "设置跳线逻辑").is_some(),
        "下拉应有「设置跳线逻辑」分组"
    );
    assert!(
        find_text(&shapes, "交点样式").is_some(),
        "下拉应有「交点样式」分组"
    );
    let mut has_checked_earlier = false;
    for cs in &shapes {
        if let egui::Shape::Text(t) = &cs.shape {
            let text = t.galley.text();
            if text.contains("显示在先添加的线条上") && text.contains('✓') {
                has_checked_earlier = true;
            }
        }
    }
    assert!(has_checked_earlier, "默认应勾选「显示在先添加的线条上」");
    for want in [
        "无",
        "显示在水平线条上",
        "显示在垂直线条上",
        "显示在后添加的线条上",
        "显示在先添加的线条上",
    ] {
        assert!(find_text(&shapes, want).is_some(), "跳线逻辑应有「{want}」");
    }
    for want in ["弧线", "间隙", "正方形", "两面", "三面", "黑点"] {
        assert!(find_text(&shapes, want).is_some(), "交点样式应有「{want}」");
    }
    let horizontal = find_text(&shapes, "显示在水平线条上").expect("应有「显示在水平线条上」");
    click_at(&ctx, &mut app, &mut frame, horizontal.center());
    assert_eq!(
        app.architecture_dialog.graph.jump_logic(),
        JumpLogic::Horizontal
    );

    // 重新点开下拉选择交点样式「弧线」。
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let btn = find_text(&shapes, "跳线样式").expect("应有「跳线样式」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let arc = find_text(&shapes, "弧线").expect("应有「弧线」");
    click_at(&ctx, &mut app, &mut frame, arc.center());
    assert_eq!(app.architecture_dialog.graph.jump_style(), JumpStyle::Arc);

    // 持久化：非默认值写入源码，往返解析保持一致；默认值不写多余指令。
    let mut graph = ArchitectureGraph::new();
    graph.set_jump_logic(JumpLogic::Later);
    graph.set_jump_style(JumpStyle::Square);
    let source = graph.to_source();
    assert!(source.contains("@jump_logic later"), "{source}");
    assert!(source.contains("@jump_style square"), "{source}");
    let parsed = ArchitectureGraph::from_source(&source);
    assert_eq!(parsed.jump_logic(), JumpLogic::Later);
    assert_eq!(parsed.jump_style(), JumpStyle::Square);
    assert_eq!(parsed.to_source(), source);

    let mut defaults = ArchitectureGraph::new();
    assert!(!defaults.to_source().contains("@jump"));
    defaults.set_jump_logic(JumpLogic::None);
    let source = defaults.to_source();
    assert!(source.contains("@jump_logic none"), "{source}");
    let parsed = ArchitectureGraph::from_source(&source);
    assert_eq!(parsed.jump_logic(), JumpLogic::None);
    assert_eq!(parsed.jump_style(), JumpStyle::Gap);
    for style in JumpStyle::ALL {
        let mut g = ArchitectureGraph::new();
        g.set_jump_style(style);
        let parsed = ArchitectureGraph::from_source(&g.to_source());
        assert_eq!(parsed.jump_style(), style);
    }
}
#[test]
fn architecture_theme_picker_previews_and_applies_themes() {
    use markd_ui_architecture::{
        ArchitectureGraph, ArchitectureStyle, NodeShape, arch_theme_by_id, arch_themes,
    };

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 2;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;

    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(120.0, 120.0), "A", NodeShape::Rounded);
    let n = graph.node_mut(a).unwrap();
    n.size = egui::vec2(120.0, 60.0);
    n.style.fill = Some(egui::Color32::from_rgb(250, 200, 100));
    n.style.stroke = Some(egui::Color32::from_rgb(200, 50, 50));
    n.style.stroke_width = Some(3.0);
    n.style.text_color = Some(egui::Color32::WHITE);
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();

    let find_text = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect()),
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

    let mut shapes = Vec::new();
    for _ in 0..10 {
        let (next, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
        shapes = next;
    }
    for want in ["主题样式", "颜色", "连接线", "文本"] {
        assert!(
            find_text(&shapes, want).is_some(),
            "样式页 Ribbon 应含「{want}」"
        );
    }

    // 点开主题下拉：应显示分类与多张主题卡片。
    let theme_btn = find_text(&shapes, "主题样式").expect("应有主题样式按钮");
    let btn = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if r.rect.contains(theme_btn.center())
                    && r.rect.width() >= 60.0
                    && r.rect.width() <= 72.0
                    && r.rect.height() >= 70.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .min_by(|a, b| a.area().partial_cmp(&b.area()).unwrap())
        .map(|r| r.center())
        .unwrap_or(theme_btn.center());
    click_at(&ctx, &mut app, &mut frame, btn);
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    for want in [
        "全部",
        "商务风",
        "工程风",
        "时尚风",
        "简约风",
        "当前：默认主题",
    ] {
        assert!(
            find_text(&shapes, want).is_some(),
            "主题下拉应显示分类/当前状态「{want}」"
        );
    }
    let card_rects = |shapes: &[egui::epaint::ClippedShape]| -> Vec<egui::Rect> {
        let mut rects: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Rect(r)
                    if (r.rect.width() - 84.0).abs() < 0.5
                        && (r.rect.height() - 58.0).abs() < 0.5 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        rects.sort_by(|a, b| {
            a.top()
                .partial_cmp(&b.top())
                .unwrap()
                .then(a.left().partial_cmp(&b.left()).unwrap())
        });
        rects.dedup_by(|a, b| a.center().distance(b.center()) < 1.0);
        rects
    };
    let total_cards = card_rects(&shapes).len();
    assert!(
        total_cards >= 24,
        "全部主题应平铺多张预览卡片，实际 {total_cards}"
    );
    // 分类筛选：点「工程风」后只剩工程风主题的卡片。
    let cat = find_text(&shapes, "工程风").expect("应有「工程风」分类");
    click_at(&ctx, &mut app, &mut frame, cat.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let eng_cards = card_rects(&shapes).len();
    assert_eq!(eng_cards, 7, "工程风分类应只显示工程风主题卡片");

    // 切换分类到「全部」后点击第二张卡片（商务蓝）：主题应用并写入源码。
    let all = find_text(&shapes, "全部").expect("应有「全部」分类");
    click_at(
        &ctx,
        &mut app,
        &mut frame,
        all.center() + egui::vec2(8.0, 0.0),
    );
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let cards = card_rects(&shapes);
    assert!(cards.len() >= 2, "全部主题应含默认主题 + 商务蓝");
    click_at(&ctx, &mut app, &mut frame, cards[1].center());
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);

    assert_eq!(app.architecture_dialog.graph.theme_id(), Some("biz-blue"));
    let node = app.architecture_dialog.graph.node(a).unwrap();
    assert!(node.style.fill.is_none(), "应用主题应清除节点填充色覆盖");
    assert!(node.style.stroke.is_none());
    assert!(node.style.stroke_width.is_none());
    assert!(node.style.text_color.is_none());

    // 源码首行带 @theme，往返解析保持一致。
    let source = app.architecture_dialog.graph.to_source();
    assert!(
        source.starts_with("@theme biz-blue\n"),
        "源码应以 @theme 开头：{source}"
    );
    let parsed = ArchitectureGraph::from_source(&source);
    assert_eq!(parsed.theme_id(), Some("biz-blue"));
    assert_eq!(parsed.to_source(), source);

    // 应用后样式字段应取主题配色，可再次换主题。
    let style = ArchitectureStyle::default();
    let theme = arch_theme_by_id("biz-blue").unwrap();
    let mut applied = style;
    applied.apply_theme(theme);
    assert_eq!(applied.background, theme.background);
    assert_eq!(applied.shape_fill, theme.shape_fill);
    assert_eq!(applied.shape_stroke, theme.shape_stroke);
    assert_eq!(applied.line, theme.line);
    assert_eq!(applied.text, theme.text);
    app.architecture_dialog
        .apply_theme_pick(crate::app::dialogs::architecture::ThemePick::Theme(
            arch_theme_by_id("dark-night-blue").unwrap(),
        ));
    assert_eq!(
        app.architecture_dialog.graph.theme_id(),
        Some("dark-night-blue")
    );
    assert!(arch_themes().len() >= 24, "应提供足够多的内置主题");

    // 恢复默认主题：清空 @theme 并给出提示。
    app.architecture_dialog
        .apply_theme_pick(crate::app::dialogs::architecture::ThemePick::Default);
    assert_eq!(app.architecture_dialog.graph.theme_id(), None);
    assert!(
        !app.architecture_dialog
            .graph
            .to_source()
            .contains("@theme ")
    );
    assert!(
        app.architecture_dialog
            .image_notice
            .as_deref()
            .is_some_and(|s| s.contains("默认主题")),
        "应提示已恢复默认主题"
    );
}
#[test]
fn architecture_beautify_dropdown_has_four_actions_and_all_work() {
    use markd_ui_architecture::{ArchitectureGraph, ArchitectureStyle, NodeShape, TextAlignH};

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_architecture_dialog();
    app.architecture_dialog.detached = false;
    app.architecture_dialog.ribbon_tab = 2;
    app.architecture_dialog.library_open = false;
    app.architecture_dialog.drawer_open = false;
    let mut graph = ArchitectureGraph::new();
    let a = graph.add_node(egui::vec2(300.0, 300.0), "A", NodeShape::Rounded);
    let b = graph.add_node(egui::vec2(50.0, 80.0), "B", NodeShape::Rect);
    let c = graph.add_node(egui::vec2(500.0, 120.0), "C", NodeShape::Rounded);
    let d = graph.add_node(egui::vec2(220.0, 520.0), "D", NodeShape::Rect);
    for id in [a, b, c, d] {
        let n = graph.node_mut(id).unwrap();
        n.size = egui::vec2(120.0, 60.0);
    }
    app.architecture_dialog.graph = graph;
    app.architecture_dialog.canvas.clear_selection();

    let find_text = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Rect> {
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
        if let Some(r) = find_text(&shapes, "一键美化") {
            btn = Some(r);
        }
    }
    let btn = btn.expect("样式页应能找到「一键美化」按钮");
    click_at(&ctx, &mut app, &mut frame, btn.center());
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let layout_item = find_text(&shapes, "一键调整布局").expect("下拉应有「一键调整布局」");
    assert!(
        find_text(&shapes, "批量替换颜色").is_some(),
        "下拉应有「批量替换颜色」"
    );
    assert!(
        find_text(&shapes, "一键整理").is_some(),
        "下拉应有「一键整理」"
    );

    // 通过下拉菜单真实点击「一键调整布局」，节点应被排成 2×2 网格。
    click_at(&ctx, &mut app, &mut frame, layout_item.center());
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1600.0);
    let pos: Vec<egui::Vec2> = [a, b, c, d]
        .iter()
        .map(|id| app.architecture_dialog.graph.node(*id).unwrap().pos)
        .collect();
    let ys = pos.iter().filter(|p| (p.y - pos[0].y).abs() < 0.01).count();
    assert_eq!(ys, 2, "4 个节点应排成两行两列：{pos:?}");
    assert!(pos.iter().all(|p| p.x.fract() == 0.0 && p.y.fract() == 0.0));

    // 1) 一键美化：所有节点获得统一风格的配色/圆角，且并非同一个颜色。
    let style = ArchitectureStyle::default();
    let beautified = app.architecture_dialog.apply_beautify();
    assert_eq!(beautified, 4);
    let fill_a = app
        .architecture_dialog
        .graph
        .node(a)
        .unwrap()
        .style
        .fill
        .unwrap();
    let fill_b = app
        .architecture_dialog
        .graph
        .node(b)
        .unwrap()
        .style
        .fill
        .unwrap();
    assert_ne!(fill_a, fill_b, "相邻节点应有不同配色");
    let node_a = app.architecture_dialog.graph.node(a).unwrap();
    assert_eq!(node_a.style.corner_radius, Some(10.0));
    assert_eq!(node_a.style.stroke_width, Some(1.5));
    assert!(node_a.style.shadow.is_some());

    // 2) 批量替换颜色：打开弹窗能收集到图中的颜色，替换后节点填充色更新。
    app.architecture_dialog.open_replace_color_dialog(&style);
    {
        let state = app
            .architecture_dialog
            .replace_color_dialog
            .as_ref()
            .expect("应打开批量替换颜色弹窗");
        assert!(!state.colors.is_empty(), "应收集到图中使用的颜色");
        assert!(state.colors.iter().any(|(c, _)| *c == fill_a));
    }
    {
        let state = app
            .architecture_dialog
            .replace_color_dialog
            .as_mut()
            .unwrap();
        state.target = Some(fill_a);
        state.replacement = egui::Color32::from_rgb(1, 2, 3);
        state.replace_fill = true;
        state.replace_stroke = false;
        state.replace_text = false;
        state.selected_only = false;
    }
    let state = app
        .architecture_dialog
        .replace_color_dialog
        .clone()
        .unwrap();
    let replaced = app
        .architecture_dialog
        .apply_color_replacement(&state, &style);
    assert!(replaced >= 1);
    assert_eq!(
        app.architecture_dialog.graph.node(a).unwrap().style.fill,
        Some(egui::Color32::from_rgb(1, 2, 3))
    );
    app.architecture_dialog.replace_color_dialog = None;

    // 3) 一键整理：仅选中同一行两个节点，顶边对齐并保持 48 的水平间距。
    app.architecture_dialog.canvas.selected_nodes.clear();
    app.architecture_dialog.canvas.selected_nodes.insert(a);
    app.architecture_dialog.canvas.selected_nodes.insert(b);
    if let Some(na) = app.architecture_dialog.graph.node_mut(a) {
        na.pos = egui::vec2(100.0, 100.0);
    }
    if let Some(nb) = app.architecture_dialog.graph.node_mut(b) {
        nb.pos = egui::vec2(330.0, 112.0);
    }
    app.architecture_dialog.apply_tidy_up();
    let pa = app.architecture_dialog.graph.node(a).unwrap().pos;
    let pb = app.architecture_dialog.graph.node(b).unwrap().pos;
    assert_eq!(pa.y, pb.y, "同行节点应顶对齐");
    // 按 x 排序后两点水平间距应为 节点宽 120 + 间距 48。
    let xs = [pa.x.min(pb.x), pa.x.max(pb.x)];
    assert!(
        (xs[1] - xs[0] - 168.0).abs() < 0.01,
        "水平间距应为 48：{pa:?} {pb:?}"
    );

    // 4) 样式页的字体/字形相关状态不受这些操作影响（占位确认文本方向保持默认）。
    assert_eq!(
        app.architecture_dialog.graph.node(a).unwrap().style.h_align,
        None
    );
    let _ = TextAlignH::Left;
}
