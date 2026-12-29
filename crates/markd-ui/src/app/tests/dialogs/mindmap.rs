//! 思维导图弹窗、节点编辑、布局与图标测试。
use super::super::harness::*;
use super::super::*;

#[test]
fn insert_tab_mindmap_dialog_writes_mermaid_block() {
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

    assert!(
        Command::all().contains(&Command::MindMap),
        "命令面板应含「插入思维导图」"
    );
    assert_eq!(Command::MindMap.label(), "插入思维导图…");

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Start;
    app.editor.active = 0;

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        label_pos(&shapes, "思维导图").is_none(),
        "「思维导图」只应出现在图表选项卡"
    );

    app.toolbar_tab = ToolbarTab::Charts;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let fallback: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "?" => {
                let c = t.pos + t.galley.rect.center().to_vec2();
                (c.y > TOOLBOX_AREA_TOP && c.y < TOP_BARS_HEIGHT).then_some(c.to_string())
            }
            _ => None,
        })
        .collect();
    assert!(fallback.is_empty(), "图表页出现兜底图标：{fallback:?}");
    let p = label_pos(&shapes, "思维导图").expect("图表页应有「思维导图」盒子");

    click(&ctx, &mut app, &mut frame, p);
    assert!(app.mindmap_dialog.open, "点盒子应打开思维导图弹窗");
    assert!(
        app.mindmap_dialog.text.starts_with("中心主题"),
        "弹窗应预填可编辑大纲"
    );

    app.mindmap_add_child();
    assert!(
        app.mindmap_dialog.text.contains("\n    新节点"),
        "子节点应插在选中行下：{:?}",
        app.mindmap_dialog.text
    );
    app.mindmap_remove();
    assert!(
        !app.mindmap_dialog.text.contains("新节点"),
        "删除应连同刚加的子节点一起去掉"
    );

    app.confirm_mindmap_dialog();
    assert!(!app.mindmap_dialog.open, "确认后应关窗");
    let src = app.doc.source();
    assert!(
        src.starts_with(
            "第一段文字\n```mindmap\n@style layout=both theme=dawn shape=round bg=#fcfcfc font=18 fill=#c7654e border=none bw=1.2 line=none lw=3 skeleton=basic-card connector=curve taper=1 rainbow=1 palette=0 free-layout=1 family=puhuiti bh=60 bv=70 ch=28 cv=14\n@nb 0 1\n中心主题\n    分支主题1\n    分支主题2\n    分支主题3\n    分支主题4\n    分支主题5\n    分支主题6"
        ),
        "应整块插入原生 ```mindmap 围栏：{src:?}"
    );
    assert!(src.contains("\n    分支主题6\n"), "默认应有 6 个子节点");
    assert!(src.trim_end().ends_with("```"), "围栏应闭合");
}
#[test]
fn ctrl_click_toggles_multi_selection() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支一\n    分支二".to_string();
    app.mindmap_toggle_selected_line(1);
    app.mindmap_toggle_selected_line(2);
    assert_eq!(app.mindmap_dialog.selected_lines, vec![1, 2]);
    app.mindmap_toggle_selected_line(1);
    assert_eq!(app.mindmap_dialog.selected_lines, vec![2]);
    assert_eq!(app.mindmap_dialog.selected_line, Some(1));
}
#[test]
fn box_selected_nodes_are_deleted_together() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text =
        "中心主题\n    分支一\n    分支二\n    分支三\n    分支四".to_string();
    app.mindmap_dialog.selected_lines = vec![1, 3];
    app.mindmap_dialog.selected_line = Some(1);
    app.mindmap_remove();
    assert_eq!(
        app.mindmap_dialog.text, "中心主题\n    分支二\n    分支四",
        "框选的多个节点应一起删除"
    );
    assert!(app.mindmap_dialog.selected_lines.is_empty());
}
#[test]
fn mindmap_add_parent_demotes_selected_subtree() {
    let mut app = test_app();
    app.mindmap_dialog.text = "中心\n    子主题\n        孙主题\n    另一个".to_string();
    app.mindmap_dialog.selected_line = Some(1);

    app.mindmap_add_parent();

    // 新节点占据原子主题的位置，原子主题连同整棵子树下降一级。
    assert_eq!(
        app.mindmap_dialog.text,
        "中心\n    新节点\n        子主题\n            孙主题\n    另一个"
    );
    assert_eq!(app.mindmap_dialog.selected_line, Some(1));

    // 中心主题不能再加父主题，内容保持不变。
    let before = app.mindmap_dialog.text.clone();
    app.mindmap_dialog.selected_line = Some(0);
    app.mindmap_add_parent();
    assert_eq!(app.mindmap_dialog.text, before);
    assert!(app.status.contains("中心主题"));
}
#[test]
fn mindmap_editor_reopens_existing_block_and_saves_style() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new(
        "前言\n```mermaid\nmindmap\n    root((旧中心))\n        旧分支\n```",
        None,
    );
    assert_eq!(app.doc.blocks.len(), 2);

    app.open_mindmap_dialog_for(1);
    assert!(app.mindmap_dialog.open);
    assert_eq!(app.mindmap_dialog.target_block, Some(1));
    assert_eq!(app.mindmap_dialog.text, "旧中心\n    旧分支");
    assert_eq!(app.mindmap_dialog.style.dir, crate::render::MindDir::Both);
    assert_eq!(
        app.mindmap_dialog.style.skeleton,
        crate::render::MindSkeleton::Basic(crate::render::BasicStyle::Card),
        "没有 @style 行的旧块也应显示默认实心卡片样式"
    );

    // 双击改文字：只替换那一行，缩进保留。
    app.mindmap_dialog.editing_line = Some(1);
    app.mindmap_dialog.edit_buffer = "新分支".to_string();
    app.mindmap_commit_edit();
    assert_eq!(app.mindmap_dialog.text, "旧中心\n    新分支");

    app.mindmap_dialog.style.dir = crate::render::MindDir::Both;
    app.mindmap_dialog.style.theme = crate::render::MindThemeKind::Forest;
    app.mindmap_dialog.style.bg = Some(egui::Color32::from_rgb(255, 247, 230));
    app.mindmap_add_child();
    app.confirm_mindmap_dialog();

    assert!(!app.mindmap_dialog.open, "完成后应关窗");
    let src = app.doc.source();
    assert!(
        src.contains("@style layout=both theme=forest shape=round bg=#fff7e6"),
        "样式指令应写回围栏：{src:?}"
    );
    assert!(src.contains("新分支"), "画布里改的文字应写回");
    assert!(src.contains("新节点"), "结构操作应写回");
    assert_eq!(app.doc.blocks.len(), 2, "编辑已有块不应新增块");

    // 重新打开应读回保存的样式。
    app.open_mindmap_dialog_for(1);
    assert_eq!(app.mindmap_dialog.style.dir, crate::render::MindDir::Both);
    assert_eq!(
        app.mindmap_dialog.style.theme,
        crate::render::MindThemeKind::Forest
    );
    assert_eq!(
        app.mindmap_dialog.style.bg,
        Some(egui::Color32::from_rgb(255, 247, 230))
    );
    let _ = ctx;
}
#[test]
fn mindmap_drag_positions_are_transient() {
    let mut app = test_app();
    app.open_mindmap_dialog();

    app.mindmap_move_node(1, egui::vec2(220.0, 140.0), egui::vec2(30.0, 12.0), 0.0);
    assert_eq!(
        app.mindmap_dialog.style.position_of(1),
        Some(egui::vec2(220.0, 140.0))
    );
    // 拖出左上角时钳住，节点不会被推到画布外。
    app.mindmap_move_node(1, egui::vec2(-10.0, -10.0), egui::vec2(30.0, 12.0), 0.0);
    assert_eq!(
        app.mindmap_dialog.style.position_of(1),
        Some(egui::vec2(38.0, 20.0))
    );

    app.confirm_mindmap_dialog();
    let src = app.doc.source();
    assert!(
        !src.contains("%% markd-pos"),
        "临时拖动坐标不应写回围栏，否则重开时节点容易重叠：{src:?}"
    );

    let idx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Diagram { .. }))
        .expect("应有思维导图块");
    app.open_mindmap_dialog_for(idx);
    assert_eq!(
        app.mindmap_dialog.style.position_of(1),
        None,
        "重开应回到自动布局"
    );

    app.mindmap_reset_positions();
    assert!(app.mindmap_dialog.style.positions.is_empty());
    app.confirm_mindmap_dialog();
    assert!(
        !app.doc.source().contains("%% markd-pos"),
        "复位后写回的围栏不应再带坐标注释"
    );
}
#[test]
fn card_style_preset_uses_requested_defaults() {
    let mut style = crate::render::default_mindmap_style();
    style.theme = crate::render::MindThemeKind::Forest;
    crate::app::dialogs::mindmap::skeleton::apply_basic_style_defaults(
        &mut style,
        crate::render::BasicStyle::Card,
    );
    assert_eq!(style.fill, Some(egui::Color32::from_rgb(0xC7, 0x65, 0x4E)));
    assert_eq!(style.line_width, 3.0);
    assert_eq!(style.connector, crate::render::MindConnector::Curve);
    assert_eq!(
        style.theme,
        crate::render::MindThemeKind::Forest,
        "切换骨架不应覆盖用户选择的配色方案"
    );
}
#[test]
fn taper_style_preset_uses_compact_sibling_gap() {
    let mut style = crate::render::default_mindmap_style();
    crate::app::dialogs::mindmap::skeleton::apply_basic_style_defaults(
        &mut style,
        crate::render::BasicStyle::TaperLine,
    );
    assert_eq!(
        style.branch_gap_v, 80.0,
        "锥形分支的一级孩子间距应保持紧凑，不能把同侧分支拉得太散"
    );
    assert_eq!(style.child_gap_v, 14.0);
}
#[test]
fn mindmap_inline_edit_stays_inside_node() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.style = crate::render::default_mindmap_style();
    app.mindmap_dialog.style.skeleton =
        crate::render::MindSkeleton::Basic(crate::render::BasicStyle::Card);
    app.mindmap_dialog.zoom = 1.0;
    app.mindmap_dialog.text = "中心主题\n    分支\n        子主题".to_string();
    let rect = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(40.0, 20.0));
    app.mindmap_begin_edit(2, rect);
    assert_eq!(
        app.mindmap_dialog.edit_rect,
        Some(rect),
        "双击编辑应直接在节点内，不再把输入框抬到节点上方"
    );
}
#[test]
fn dragging_first_level_moves_its_children_and_releases_mouse() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支\n        子A\n        子B\n    其它".to_string();
    let rect =
        |x: f32, y: f32| egui::Rect::from_center_size(egui::pos2(x, y), egui::vec2(40.0, 20.0));
    let nodes = vec![
        (0, rect(300.0, 180.0)),
        (1, rect(500.0, 100.0)),
        (2, rect(600.0, 200.0)),
        (3, rect(640.0, 240.0)),
        (4, rect(500.0, 300.0)),
    ];
    app.mindmap_freeze_positions(&nodes, egui::Vec2::ZERO);
    app.mindmap_dialog.drag = Some((
        1,
        egui::vec2(0.0, 0.0),
        egui::pos2(0.0, 0.0),
        egui::vec2(20.0, 10.0),
    ));

    app.mindmap_move_node(1, egui::vec2(120.0, 100.0), egui::vec2(20.0, 10.0), 300.0);
    assert_eq!(
        app.mindmap_dialog.style.position_of(2),
        Some(egui::vec2(0.0, 200.0)),
        "跨侧拖动时孩子应镜像到中心左侧"
    );
    assert_eq!(
        app.mindmap_dialog.style.position_of(3),
        Some(egui::vec2(-40.0, 240.0))
    );
    assert_eq!(
        app.mindmap_dialog.style.position_of(4),
        Some(egui::vec2(500.0, 300.0)),
        "其它分支不应被带动"
    );

    app.mindmap_drop_snap(
        1,
        egui::pos2(130.0, 110.0),
        egui::vec2(20.0, 10.0),
        &nodes,
        egui::Vec2::ZERO,
    );
    assert!(
        app.mindmap_dialog.drag.is_none(),
        "松手必须解除拖动，节点不能粘在鼠标上"
    );
}
#[test]
fn mindmap_freeze_uses_canvas_content_coordinates() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    let node = (
        1,
        egui::Rect::from_center_size(egui::pos2(500.0, 300.0), egui::vec2(40.0, 20.0)),
    );
    app.mindmap_freeze_positions(&[node], egui::vec2(120.0, 80.0));
    assert_eq!(
        app.mindmap_dialog.style.position_of(1),
        Some(egui::vec2(380.0, 220.0)),
        "冻结坐标必须扣掉画布滚动，否则拖中心主题时整张图会被拉开"
    );
}
#[test]
fn mindmap_drag_keeps_other_nodes_in_place_and_frees_first_level_positions() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支\n        子A\n        子B\n    其它".to_string();
    let rect =
        |x: f32, y: f32| egui::Rect::from_center_size(egui::pos2(x, y), egui::vec2(40.0, 20.0));
    let nodes = [
        (1, rect(500.0, 100.0)),
        (2, rect(500.0, 180.0)),
        (3, rect(500.0, 260.0)),
    ];
    app.mindmap_freeze_positions(
        &[(0, rect(300.0, 180.0))]
            .into_iter()
            .chain(nodes)
            .collect::<Vec<_>>(),
        egui::Vec2::ZERO,
    );
    app.mindmap_move_node(1, egui::vec2(120.0, 100.0), egui::vec2(20.0, 10.0), 300.0);
    assert_eq!(
        app.mindmap_dialog.style.position_of(1),
        Some(egui::vec2(120.0, 100.0))
    );

    app.mindmap_drop_snap(
        1,
        egui::pos2(120.0, 100.0),
        egui::vec2(20.0, 10.0),
        &[(0, rect(300.0, 180.0))]
            .into_iter()
            .chain(nodes)
            .collect::<Vec<_>>(),
        egui::Vec2::ZERO,
    );
    let moved = app.mindmap_dialog.style.position_of(1).unwrap();
    assert_eq!(
        moved,
        egui::vec2(120.0, 100.0),
        "一级分支应停在用户拖到的任意位置：{moved:?}"
    );
    assert_eq!(
        app.mindmap_dialog.style.position_of(3),
        Some(egui::vec2(100.0, 260.0)),
        "跨过中心轴后子节点应镜像到左侧"
    );
    assert!(app.mindmap_dialog.drag.is_none(), "松手必须解除拖动");
}
#[test]
fn mindmap_drop_snaps_sibling_into_slot_and_clears_manual_positions() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text =
        "中心主题\n    采集\n        网页剪藏\n        手动录入\n    整理\n        标签体系\n        双向链接\n    输出\n        文章\n        演示文稿"
            .to_string();
    app.mindmap_dialog
        .style
        .set_position(1, egui::vec2(180.0, 180.0));

    let node = |line: usize, y: f32| {
        (
            line,
            egui::Rect::from_center_size(egui::pos2(0.0, y), egui::vec2(40.0, 20.0)),
        )
    };
    // 采集（第 1 行，带两个子节点）拖到整理之后、输出之前。
    app.mindmap_drop_node(1, 180.0, &[node(1, 50.0), node(4, 120.0), node(7, 220.0)]);

    let lines: Vec<&str> = app.mindmap_dialog.text.lines().collect();
    assert_eq!(lines[0].trim(), "中心主题");
    assert_eq!(lines[1].trim(), "整理", "松手后应吸附到下一个槽位");
    assert_eq!(lines[2].trim(), "标签体系", "目标槽位的子树应紧随其后");
    assert_eq!(lines[4].trim(), "采集", "被拖节点连同子树整体移动");
    assert_eq!(lines[5].trim(), "网页剪藏", "子树不能散架");
    assert!(
        app.mindmap_dialog.style.positions.is_empty(),
        "吸附后应交给自动布局，不再保留任意坐标"
    );
    assert!(app.mindmap_dialog.drag.is_none());
}
#[test]
fn mindmap_free_layout_switch_actually_gates_node_dragging() {
    let node_center = |shapes: &[egui::epaint::ClippedShape], label: &str| {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let drag_branch = |ctx: &egui::Context, app: &mut MarkdApp, p: egui::Pos2| {
        let to = p + egui::vec2(70.0, 45.0);
        run_frame_with_windows(ctx, app, vec![egui::Event::PointerMoved(p)]);
        run_frame_with_windows(ctx, app, vec![pointer_button(p, true)]);
        for _ in 0..3 {
            run_frame_with_windows(ctx, app, vec![egui::Event::PointerMoved(to)]);
        }
        run_frame_with_windows(ctx, app, vec![pointer_button(to, false)]);
        run_frame_with_windows(ctx, app, vec![]);
    };

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支".to_string();
    app.mindmap_dialog.style.free_layout = false;

    let mut shapes = Vec::new();
    for _ in 0..8 {
        shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    }
    let p = node_center(&shapes, "分支").expect("画布上应渲染出分支节点");
    drag_branch(&ctx, &mut app, p);
    assert!(
        app.mindmap_dialog.style.positions.is_empty(),
        "关闭自由布局后拖动分支不应留下手动坐标"
    );
    assert!(app.mindmap_dialog.drag.is_none());

    // 打开开关后，同一套拖动必须真的把节点挪走。
    app.mindmap_dialog.style.free_layout = true;
    let mut shapes = Vec::new();
    for _ in 0..4 {
        shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    }
    let p = node_center(&shapes, "分支").expect("打开开关后分支仍应可见");
    drag_branch(&ctx, &mut app, p);
    assert!(
        !app.mindmap_dialog.style.positions.is_empty(),
        "开启自由布局后拖动分支应记录手动坐标"
    );
}
#[test]
fn mindmap_dialog_renders_compact_controls_and_zoom() {
    fn has_text(shapes: &[egui::epaint::ClippedShape], label: &str) -> bool {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text() == label,
            _ => false,
        })
    }
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.open_mindmap_dialog();
    // egui 的 Window 会先按内容量尺寸，再逐帧长到 default_size；多跑几帧再断言。
    let mut shapes = Vec::new();
    for _ in 0..8 {
        shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    }
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        has_text(&shapes, "查找替换"),
        "开始页应有可用的查找替换；实际文字：{texts:?}"
    );
    // 三个功能区页签应整体居中：取首尾页签文字的中点，应落在窗口中线附近。
    // 页签在标题行（最靠上），「插入」同时也是底部确认按钮，所以取 y 最小的那个。
    let text_center_x = |label: &str| -> Option<f32> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some((t.pos.y, t.pos.x + t.galley.size().x / 2.0))
                }
                _ => None,
            })
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
            .map(|(_, x)| x)
    };
    let tab_start = text_center_x("开始").expect("开始页签");
    let tab_end = text_center_x("导出").expect("导出页签");
    let tab_mid = (tab_start + tab_end) / 2.0;
    assert!(
        (tab_mid - 640.0).abs() < 40.0,
        "四个页签应整体居中，实际中点 {tab_mid:.1}（开始 {tab_start:.1} / 导出 {tab_end:.1}）"
    );
    assert!(
        has_text(&shapes, "✕"),
        "弹窗顶部应保留唯一的关闭按钮；实际文字：{texts:?}"
    );
    assert!(
        !has_text(&shapes, "关闭"),
        "不再保留重复的「关闭」按钮；实际文字：{texts:?}"
    );
    assert!(!has_text(&shapes, "导出图片"), "导出图片只在导出页出现");

    app.mindmap_dialog.ribbon_tab = 2;
    for _ in 0..3 {
        shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    }
    assert!(has_text(&shapes, "AI 伴写"));
    assert!(!has_text(&shapes, "导出图片"));

    app.mindmap_dialog.ribbon_tab = 3;
    for _ in 0..3 {
        shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    }
    assert!(has_text(&shapes, "导出图片"));
    assert!(has_text(&shapes, "导出 PDF"));

    app.mindmap_dialog.zoom = 1.2;
    for _ in 0..2 {
        shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    }
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        has_text(&shapes, "120%"),
        "缩放百分比应实时更新；实际文字：{texts:?}"
    );
}
#[test]
fn mindmap_tabs_switch_pages_on_click() {
    fn has_text(shapes: &[egui::epaint::ClippedShape], label: &str) -> bool {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text() == label,
            _ => false,
        })
    }
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.open_mindmap_dialog();
    let mut shapes = Vec::new();
    for _ in 0..8 {
        shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    }
    assert!(has_text(&shapes, "查找替换"), "默认应在开始页");
    // 「样式」只出现在页签上，取它的文字中心点击。
    let p = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "样式" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .next()
        .expect("样式页签");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_frame_with_windows(&ctx, &mut app, ev);
    }
    shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    assert_eq!(app.mindmap_dialog.ribbon_tab, 1, "点击后应切到样式页");
    assert!(has_text(&shapes, "配色"), "样式页的功能按钮应出现");
    assert!(!has_text(&shapes, "查找替换"), "开始页内容应被切走");
}
#[test]
fn enter_in_mindmap_dialog_does_not_edit_main_document() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("第一段\n\n第二段", None);
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    app.open_mindmap_dialog();
    // 弹窗打开后的第一帧让 read_only 生效。
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.editor.read_only, "思维导图弹窗打开时编辑区应只读");
    let before_src = app.doc.source();
    let before_blocks = app.doc.blocks.len();
    // 光标停在弹窗画布上，按回车。
    let canvas = egui::pos2(640.0, 400.0);
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    for ev in [vec![egui::Event::PointerMoved(canvas)], vec![enter], vec![]] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    assert_eq!(
        app.doc.blocks.len(),
        before_blocks,
        "回车不应在主编辑区拆分段落"
    );
    assert_eq!(app.doc.source(), before_src, "回车不应改动主编辑区文档");
}
#[test]
fn mindmap_undo_restores_text_and_clears_selection() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    新节点".to_string();
    app.mindmap_dialog.undo.push("中心主题".to_string());
    app.mindmap_dialog.selected_lines = vec![1];
    app.mindmap_dialog
        .style
        .set_position(1, egui::vec2(300.0, 200.0));
    app.mindmap_undo();
    assert_eq!(app.mindmap_dialog.text, "中心主题");
    assert!(app.mindmap_dialog.selected_lines.is_empty());
    assert!(app.mindmap_dialog.style.positions.is_empty());
    assert_eq!(app.mindmap_dialog.redo.len(), 1);
}
#[test]
fn tab_child_action_creates_grandchild_from_branch() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支主题\n    同级主题".to_string();
    app.mindmap_dialog.selected_line = Some(1);
    app.mindmap_add_child();
    assert_eq!(
        app.mindmap_dialog.text, "中心主题\n    分支主题\n        新节点\n    同级主题",
        "选中一级分支时创建子节点应得到孙子节点"
    );
}
#[test]
fn adding_third_grandchild_auto_collapses_parent() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text =
        "中心主题\n    分支主题\n        子主题 A\n        子主题 B".to_string();
    app.mindmap_dialog.selected_line = Some(1);
    app.mindmap_dialog.style.collapsed.clear();
    app.mindmap_add_child();
    assert_eq!(
        app.mindmap_dialog.text,
        "中心主题\n    分支主题\n        新节点\n        子主题 A\n        子主题 B"
    );
    assert!(
        app.mindmap_dialog.style.collapsed.contains(&1),
        "超过两个孙子节点后应自动折叠分支"
    );
}
#[test]
fn box_selected_nodes_remove_together() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text =
        "中心主题\n    子节点 A\n        孙节点\n    子节点 B\n    子节点 C".to_string();
    app.mindmap_dialog.selected_lines = vec![1, 3];
    app.mindmap_remove();
    assert_eq!(
        app.mindmap_dialog.text, "中心主题\n    子节点 C",
        "框选的 A / B 连同子树应一起删除"
    );
    assert!(
        app.mindmap_dialog.selected_lines.is_empty(),
        "删除后应清空多选"
    );
}
#[test]
fn dragging_node_snaps_to_column_and_sibling_row() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    子节点 A\n    子节点 B".to_string();
    let rect =
        |x: f32, y: f32| egui::Rect::from_center_size(egui::pos2(x, y), egui::vec2(80.0, 30.0));
    let nodes = vec![
        (0, rect(300.0, 100.0)),
        (1, rect(200.0, 160.0)),
        (2, rect(200.0, 220.0)),
    ];

    let snapped =
        app.mindmap_snap_node_center(1, egui::vec2(215.0, 210.0), &nodes, egui::Vec2::ZERO);
    assert_eq!(snapped.x, 200.0, "横向应贴住同层节点的列");
    assert_eq!(snapped.y, 220.0, "纵向应贴住最近兄弟的行");

    let free = app.mindmap_snap_node_center(1, egui::vec2(260.0, 260.0), &nodes, egui::Vec2::ZERO);
    assert_eq!(free, egui::vec2(260.0, 260.0), "超出阈值时保持自由拖动");
}
#[test]
fn mindmap_box_selection_origin_survives_frames() {
    // 框选起点必须存在 dialog 上：drag_started 只在按下那帧上报，
    // 若用局部变量，松开帧起点已丢失，框选永远完成不了。
    let mut app = test_app();
    app.open_mindmap_dialog();
    assert!(app.mindmap_dialog.box_start.is_none());
    let start = egui::Pos2::new(123.0, 456.0);
    app.mindmap_dialog.box_start = Some(start);
    assert_eq!(app.mindmap_dialog.box_start, Some(start));
    // 松开时由帧末逻辑清空。
    app.mindmap_dialog.box_start = None;
    assert!(app.mindmap_dialog.box_start.is_none());
}
#[test]
fn ctrl_click_after_drag_start_still_toggles() {
    // 可拖拽节点在 egui 里按下即报 drag_started、不报 clicked，
    // 因此 Ctrl+点击必须在 drag_start 分支里走 toggle，不能进入拖动。
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支一\n    分支二".to_string();
    app.mindmap_toggle_selected_line(1);
    app.mindmap_toggle_selected_line(2);
    assert_eq!(app.mindmap_dialog.selected_lines, vec![1, 2]);
    // 模拟 Ctrl 再点分支一：应从多选里移除。
    app.mindmap_toggle_selected_line(1);
    assert_eq!(app.mindmap_dialog.selected_lines, vec![2]);
    assert!(
        app.mindmap_dialog.drag.is_none(),
        "Ctrl+点击不应进入节点拖动"
    );
}
#[test]
fn real_frame_ctrl_click_selects_multiple_nodes() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支一\n    分支二".to_string();
    let mut frame = eframe::Frame::_new_kittest();
    // 渲染一帧，拿画布上「分支一」「分支二」的文字位置。
    let mut shapes = Vec::new();
    for _ in 0..4 {
        shapes = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]).0;
    }
    let center = |name: &str| -> Option<egui::Pos2> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .last()
    };
    let (Some(p1), Some(p2)) = (center("分支一"), center("分支二")) else {
        panic!("真实帧里应能找到画布节点文字，否则测试失去意义");
    };
    let mut click = |pos: egui::Pos2, ctrl: bool| {
        let mods = if ctrl {
            egui::Modifiers::CTRL
        } else {
            egui::Modifiers::NONE
        };
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![
                egui::Event::ModifiersChanged(mods),
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: mods,
                },
            ],
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![
                egui::Event::ModifiersChanged(mods),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: mods,
                },
            ],
        );
        for _ in 0..2 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
    };
    click(p1, true);
    click(p2, true);
    assert_eq!(
        app.mindmap_dialog.selected_lines,
        vec![1, 2],
        "Ctrl+点击两个节点应同时选中"
    );
}
#[test]
fn real_frame_box_drag_selects_multiple_nodes() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支一\n    分支二".to_string();
    let mut frame = eframe::Frame::_new_kittest();
    let mut shapes = Vec::new();
    for _ in 0..4 {
        shapes = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]).0;
    }
    let center = |name: &str| -> Option<egui::Pos2> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .last()
    };
    let (Some(p1), Some(p2)) = (center("分支一"), center("分支二")) else {
        panic!("真实帧里应能找到画布节点文字");
    };
    // 从两个节点左上方空白拖到右下方，框住它们。
    let start = egui::Pos2::new(p1.x - 30.0, p1.y - 25.0);
    let end = egui::Pos2::new(p1.x + 100.0, p2.y + 25.0);
    let mk = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    // 按下 + 移动到起点外，触发 drag_started 并设置跨帧 box_start。
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start), mk(start, true)],
    );
    // 中间帧：继续拖（此时 box_start 必须从 dialog 读出来延续）。
    for k in 1..=6 {
        let t = k as f32 / 6.0;
        let pos = start.lerp(end, t);
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(pos)],
        );
    }
    // 松开帧：应完成框选。
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![mk(end, false)]);
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(
        app.mindmap_dialog.selected_lines.contains(&1)
            && app.mindmap_dialog.selected_lines.contains(&2),
        "框选应同时选中两个分支，实际 {:?}",
        app.mindmap_dialog.selected_lines
    );
}
#[test]
fn mindmap_commit_edit_allows_empty_node() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支一\n    分支二".to_string();
    // 双击分支一，清空文字并提交。
    app.mindmap_begin_edit(
        1,
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(80.0, 30.0)),
    );
    app.mindmap_dialog.edit_buffer.clear();
    app.mindmap_commit_edit();
    assert_eq!(
        app.mindmap_dialog.text, "中心主题\n    \"\"\n    分支二",
        "清空文字应写成 \"\" 占位，保留节点行和层级"
    );
    // 清空后不应残留在编辑态。
    assert!(app.mindmap_dialog.editing_line.is_none());
}
#[test]
fn default_mindmap_style_applies_to_new_dialog() {
    let mut app = test_app();
    // 构造一个和默认明显不同的样式，序列化成 @style 行存进配置。
    let mut custom = crate::render::default_mindmap_style();
    custom.font_size = 27;
    custom.italic = true;
    let line = crate::render::with_mind_style("", &custom)
        .lines()
        .next()
        .unwrap()
        .to_string();
    app.config.mindmap_default_style = Some(line);

    app.open_mindmap_dialog();
    assert_eq!(
        app.mindmap_dialog.style.font_size, 27,
        "新建导图应套用用户默认样式"
    );
    assert!(
        app.mindmap_dialog.style.italic,
        "默认样式的其它字段也应生效"
    );
}
#[test]
fn default_mindmap_style_absent_uses_system_default() {
    let mut app = test_app();
    app.config.mindmap_default_style = None;
    app.open_mindmap_dialog();
    assert_eq!(
        app.mindmap_dialog.style.font_size,
        crate::render::default_mindmap_style().font_size,
        "未设置时应使用系统默认"
    );
}
#[test]
fn mindmap_apply_icon_writes_ri_token() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支一\n    分支二".to_string();
    app.mindmap_dialog.selected_line = Some(1);
    app.mindmap_apply_icon("ri:pushpin");
    assert_eq!(
        app.mindmap_dialog.text, "中心主题\n    ri:pushpin 分支一\n    分支二",
        "矢量图标应写成 ri:token"
    );
    // 换成另一个图标时，旧 token 要被替换而不是叠加。
    app.mindmap_apply_icon("ri:star");
    assert_eq!(
        app.mindmap_dialog.text, "中心主题\n    ri:star 分支一\n    分支二",
        "换图标应替换旧 token"
    );
}
#[test]
fn editing_ri_marked_node_hides_token_and_keeps_it() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    ri:circle 分支主题1".to_string();
    app.mindmap_begin_edit(
        1,
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(80.0, 30.0)),
    );
    // 编辑框里只显示纯文字，不能露出 ri: 源码。
    assert_eq!(app.mindmap_dialog.edit_buffer, "分支主题1");
    assert_eq!(app.mindmap_dialog.edit_mark_prefix, "ri:circle");
    // 改文字并提交，标记要原样保留。
    app.mindmap_dialog.edit_buffer = "新主题".to_string();
    app.mindmap_commit_edit();
    assert_eq!(app.mindmap_dialog.text, "中心主题\n    ri:circle 新主题");
}
#[test]
fn editing_emoji_marked_node_hides_token_and_keeps_it() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    📌 标记主题".to_string();
    app.mindmap_begin_edit(
        1,
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(80.0, 30.0)),
    );
    assert_eq!(app.mindmap_dialog.edit_buffer, "标记主题");
    assert_eq!(app.mindmap_dialog.edit_mark_prefix, "📌");
    app.mindmap_dialog.edit_buffer = "新标记".to_string();
    app.mindmap_commit_edit();
    assert_eq!(app.mindmap_dialog.text, "中心主题\n    📌 新标记");
}
#[test]
fn ri_icons_are_drawn_on_canvas_with_colors() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    ri:pushpin 标记\n    ri:check 完成".to_string();
    let mut frame = eframe::Frame::_new_kittest();
    let mut shapes = Vec::new();
    for _ in 0..6 {
        shapes = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]).0;
    }

    // egui 0.37 的 convex_polygon 产出 Shape::Path，图标是带填充色的 Path。
    fn colored_paths(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Path(p) => {
                    if p.fill.a() > 0 {
                        out.push(format!("{:?}", p.fill));
                    }
                }
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for cs in shapes {
            walk(&cs.shape, &mut out);
        }
        out
    }

    let paths = colored_paths(&shapes);
    assert!(
        paths.iter().any(|c| c.contains("E1_2D_4A")),
        "画布上应有红色图钉图标：{paths:?}"
    );
    assert!(
        paths.iter().any(|c| c.contains("1B_A8_50")),
        "画布上应有绿色对勾图标：{paths:?}"
    );
    // 画布文字干净，不露 token 源码。
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        !texts.iter().any(|t| t.contains("ri:")),
        "画布不应显示 token 源码：{texts:?}"
    );
}
#[test]
fn mindmap_apply_icon_replaces_colored_ri_token() {
    let mut app = test_app();
    app.open_mindmap_dialog();
    app.mindmap_dialog.text = "中心主题\n    分支一".to_string();
    app.mindmap_dialog.selected_line = Some(1);
    app.mindmap_apply_icon("ri:flag:f33c53");
    assert_eq!(
        app.mindmap_dialog.text,
        "中心主题\n    ri:flag:f33c53 分支一"
    );
    // 换成另一种颜色/图标时，旧 token 要整体替换。
    app.mindmap_apply_icon("ri:heart:26b647");
    assert_eq!(
        app.mindmap_dialog.text, "中心主题\n    ri:heart:26b647 分支一",
        "带颜色后缀的 token 应被完整替换"
    );
}
#[test]
fn mindmap_image_menu_shows_two_source_options() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_mindmap_dialog();
    app.mindmap_dialog.detached = false;
    // 直接置菜单打开（工具栏按钮在窄视口会被裁剪，测菜单本身更稳定）。
    app.mindmap_dialog.image_menu_open = true;

    let mut shapes = Vec::new();
    for _ in 0..3 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let texts: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t.contains("上传网络图片（推荐）")),
        "菜单应推荐网络图片"
    );
    assert!(
        texts.iter().any(|t| t.contains("上传本地图片")),
        "菜单应有本地图片选项"
    );
    assert!(
        texts.iter().any(|t| t.contains("推荐：上传到图床")),
        "菜单应有引导语"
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
        "网络图片应排在本地图片前面：{net_y} vs {local_y}"
    );
}
