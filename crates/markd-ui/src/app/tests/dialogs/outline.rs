//! 大纲侧栏宽度、折叠菜单与大纲交互测试。
use super::super::harness::*;
use super::super::*;

#[test]
fn outline_toggle_roundtrip() {
    // 初始隐藏（文件树）→ 点击 → 显示大纲
    let (show, tab) = outline_toggle(false);
    assert!(show);
    assert_eq!(tab, SideTab::Outline);

    // 再点击 → 隐藏（回到文件树）
    let (show2, tab2) = outline_toggle(show && tab == SideTab::Outline);
    assert!(!show2);
    assert_eq!(tab2, SideTab::Files);

    // 第三次点击 → 又显示
    let (show3, tab3) = outline_toggle(show2 && tab2 == SideTab::Outline);
    assert!(show3);
    assert_eq!(tab3, SideTab::Outline);
}
#[test]
fn sidebar_click_toggles_and_switches() {
    // 1) 收起状态点「文件」→ 展开文件树
    let (show, tab, outline) = sidebar_click(false, SideTab::Outline, SideTab::Files);
    assert!(show, "应收起->展开");
    assert_eq!(tab, SideTab::Files);
    assert!(!outline);

    // 2) 正显示文件树再点「文件」→ 收起
    let (show, tab, outline) = sidebar_click(true, SideTab::Files, SideTab::Files);
    assert!(!show, "再点当前页签应收起侧栏");
    assert_eq!(tab, SideTab::Files);
    assert!(!outline);

    // 3) 正显示文件树点「大纲」→ 切换到大纲
    let (show, tab, outline) = sidebar_click(true, SideTab::Files, SideTab::Outline);
    assert!(show, "切到另一页签应保持展开");
    assert_eq!(tab, SideTab::Outline);
    assert!(outline);

    // 4) 正显示大纲再点「大纲」→ 收起
    let (show, tab, outline) = sidebar_click(true, SideTab::Outline, SideTab::Outline);
    assert!(!show, "再点当前页签应收起侧栏");
    assert_eq!(tab, SideTab::Outline);
    assert!(outline);

    // 5) 收起状态点「大纲」→ 展开大纲
    let (show, tab, outline) = sidebar_click(false, SideTab::Files, SideTab::Outline);
    assert!(show);
    assert_eq!(tab, SideTab::Outline);
    assert!(outline);
}
#[test]
fn outline_width_is_independent_and_wider_by_default() {
    let config = Config::default();
    assert!(
        config.outline_width > config.sidebar_width,
        "大纲标题较长，默认应比文件栏宽"
    );
    assert_eq!(
        crate::app::update::sidebar_width_for(&config, SideTab::Outline),
        302.0
    );
    assert_eq!(
        crate::app::update::sidebar_width_for(&config, SideTab::Files),
        189.0
    );

    let mut config = config;
    config.outline_width = 420.0;
    config.sidebar_width = 200.0;
    assert_eq!(
        crate::app::update::sidebar_width_for(&config, SideTab::Outline),
        420.0
    );
    assert_eq!(
        crate::app::update::sidebar_width_for(&config, SideTab::Files),
        200.0
    );
}
#[test]
fn outline_header_has_no_fold_toggle_icon() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("# 甲\n## 甲一\n# 乙\n## 乙一", None);
    app.outline = app.doc.outline();
    app.config.show_sidebar = true;
    app.side_tab = SideTab::Outline;
    app.config.show_sidebar_header = true;
    app.outline_folded.clear();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for text in ["«", "展开", "折叠"] {
        assert!(
            !shapes.iter().any(
                |cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == text && {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    p.x < 400.0
                })
            ),
            "大纲页头不应再显示「{text}」"
        );
    }
    assert!(app.outline_folded.is_empty());
}
#[test]
fn outline_right_click_menu_expands_and_collapses_all() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("# 甲\n## 甲一\n### 甲一之细\n# 乙\n## 乙一", None);
    app.outline = app.doc.outline();
    app.config.show_sidebar = true;
    app.side_tab = SideTab::Outline;
    app.config.show_outline = true;
    app.config.show_sidebar_header = true;
    app.outline_folded.clear();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let find_outline_text =
        |shapes: &[egui::epaint::ClippedShape], text: &str| -> Option<egui::Pos2> {
            shapes.iter().find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    (p.x < 240.0).then_some(p)
                }
                _ => None,
            })
        };
    let has_text = |shapes: &[egui::epaint::ClippedShape], text: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text() == text,
            _ => false,
        })
    };
    let right_click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers: Default::default(),
                }],
            );
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
            );
            run_real_frame(ctx, app, frame, vec![]);
        };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, true)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            run_real_frame(ctx, app, frame, vec![]);
        };

    // 先在面板空白处右键：空白区域也要能弹出菜单。
    right_click(&ctx, &mut app, &mut frame, egui::pos2(100.0, 400.0));
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        has_text(&shapes, "展开所有小节"),
        "右键菜单应显示「展开所有小节」"
    );
    assert!(
        has_text(&shapes, "折叠所有小节"),
        "右键菜单应显示「折叠所有小节」"
    );

    let collapse_pos =
        find_outline_text(&shapes, "折叠所有小节").expect("「折叠所有小节」应在右键菜单里");
    click(&ctx, &mut app, &mut frame, collapse_pos);
    assert_eq!(
        app.outline_folded,
        [0usize, 1, 3].into_iter().collect::<HashSet<_>>(),
        "点「折叠所有小节」应收起所有含下级的标题"
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(!has_text(&shapes, "折叠所有小节"), "点完菜单项后菜单应关闭");

    let target = find_outline_text(&shapes, "甲").expect("折叠后「甲」仍应显示");
    right_click(&ctx, &mut app, &mut frame, target);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let expand_pos = find_outline_text(&shapes, "展开所有小节").expect("应显示「展开所有小节」");
    click(&ctx, &mut app, &mut frame, expand_pos);
    assert!(
        app.outline_folded.is_empty(),
        "点「展开所有小节」应全部展开"
    );
}
#[test]
fn outline_right_click_menu_folds_and_opens_by_level() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new(
        "# 甲\n## 甲一\n### 甲一之细\n# 乙\n## 乙一\n### 乙一之细",
        None,
    );
    app.outline = app.doc.outline();
    app.config.show_sidebar = true;
    app.side_tab = SideTab::Outline;
    app.config.show_outline = true;
    app.config.show_sidebar_header = true;
    app.outline_folded.clear();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let find_menu_text =
        |shapes: &[egui::epaint::ClippedShape], text: &str| -> Option<egui::Pos2> {
            shapes.iter().find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    (p.x < 260.0).then_some(p)
                }
                _ => None,
            })
        };
    let right_click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers: Default::default(),
                }],
            );
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
            );
            run_real_frame(ctx, app, frame, vec![]);
        };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, true)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            run_real_frame(ctx, app, frame, vec![]);
        };
    let choose =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, label: &str| {
            right_click(ctx, app, frame, egui::pos2(100.0, 420.0));
            let (shapes, _) = run_real_frame_ext(ctx, app, frame, vec![]);
            let pos =
                find_menu_text(&shapes, label).unwrap_or_else(|| panic!("菜单应显示「{label}」"));
            click(ctx, app, frame, pos);
        };
    let set = |ids: &[usize]| ids.iter().copied().collect::<HashSet<_>>();

    // 初始展开：四个分级入口都应出现。
    right_click(&ctx, &mut app, &mut frame, egui::pos2(100.0, 420.0));
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in [
        "折叠一级标题",
        "折叠二级标题",
        "打开二级标题",
        "打开一级标题",
    ] {
        assert!(
            find_menu_text(&shapes, label).is_some(),
            "大纲右键菜单应显示「{label}」"
        );
    }
    click(&ctx, &mut app, &mut frame, egui::pos2(600.0, 500.0)); // 收起菜单
    assert!(app.outline_folded.is_empty());

    // 折叠一级标题：只留一级可见，折叠所有含下级的一级标题（0、3）。
    choose(&ctx, &mut app, &mut frame, "折叠一级标题");
    assert_eq!(app.outline_folded, set(&[0, 3]), "折叠一级标题应只折叠一级");

    // 折叠二级标题：自动展开一级，只折叠二级标题（1、4）→ 显示到二级。
    choose(&ctx, &mut app, &mut frame, "折叠二级标题");
    assert_eq!(app.outline_folded, set(&[1, 4]), "折叠二级标题应只折叠二级");

    // 打开二级标题：展开一级与二级，全部可见。
    choose(&ctx, &mut app, &mut frame, "打开二级标题");
    assert!(app.outline_folded.is_empty(), "打开二级标题应展开一、二级");

    // 打开一级标题：只展开一级，保留更深层级已有的折叠状态。
    app.outline_folded = set(&[4]);
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    choose(&ctx, &mut app, &mut frame, "折叠一级标题");
    assert_eq!(
        app.outline_folded,
        set(&[0, 3, 4]),
        "折叠一级标题应保留二级已有的折叠状态"
    );
    choose(&ctx, &mut app, &mut frame, "打开一级标题");
    assert_eq!(
        app.outline_folded,
        set(&[4]),
        "打开一级标题只展开一级，二级折叠状态保留"
    );

    // 打开二级标题会把一级与二级一起展开。
    app.outline_folded = set(&[0, 3, 4]);
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    choose(&ctx, &mut app, &mut frame, "打开二级标题");
    assert!(app.outline_folded.is_empty(), "打开二级标题应展开一、二级");
}
