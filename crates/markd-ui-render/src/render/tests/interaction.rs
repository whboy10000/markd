use super::*;

/// 表格宽度跟随可用宽度：三列应铺满编辑区，而不是被内容挤成一个小方块。
#[test]
fn table_resizes_with_available_width() {
    use crate::ast::Align;
    let theme = Theme::get(ThemeKind::Dark);
    let mut images = ImageCache::new();
    let outline: Vec<OutlineItem> = Vec::new();
    let mk = |s: &str| vec![Inline::Text(s.to_string())];
    let block = Block::Table {
        caption: String::new(),
        head: vec![mk("名称"), mk("说明"), mk("状态")],
        rows: vec![vec![mk("a"), mk("b"), mk("c")]],
        align: vec![Align::Left, Align::Left, Align::Left],
        source: String::new().into(),
    };
    egui::__run_test_ui(|ui| {
        ui.set_width(800.0);
        let ctx = ui.ctx().clone();
        let mut actions: Vec<Action> = Vec::new();
        let folded: HashSet<usize> = HashSet::new();
        let mut env = RenderEnv {
            theme: &theme,
            ctx: &ctx,
            images: &mut images,
            base_dir: None,
            outline: &outline,
            actions: &mut actions,
            max_width: 800.0,
            cross_sel: None,
            folded: &folded,
            group_tab: 0,
            code_wrap: false,
            quote_first: true,
            quote_last: true,
        };
        let resp = render_block(ui, 0, &block, &mut env, false);
        let w = resp.rect.width();
        assert!(w > 700.0, "表格应铺满可用宽度，实际 {w}");
    });
}

/// 单击链接不跳转，只把光标放进链接（随后露出源码供修改）；
/// 只有 Cmd 或 Ctrl+单击才真正打开链接。
#[test]
fn clicking_link_requires_command_or_ctrl() {
    let theme = Theme::get(ThemeKind::Light);
    let outline: Vec<OutlineItem> = Vec::new();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0));
    let press = |pos: egui::Pos2, down: bool, modifiers: egui::Modifiers| -> Vec<egui::Event> {
        let mut events = Vec::new();
        if down {
            events.push(egui::Event::PointerMoved(pos));
        }
        // RawInput 没有 modifiers 字段；修饰键只能通过 ModifiersChanged 事件传入。
        events.push(egui::Event::ModifiersChanged(modifiers));
        events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: down,
            modifiers,
        });
        events
    };

    // 每个场景用独立的 Context：共享 Context 时第二次点击会被判成双击而提前 return。
    let click = |modifiers: egui::Modifiers| -> (egui::Rect, Vec<Action>) {
        let ctx = egui::Context::default();
        let link = Block::Paragraph {
            content: crate::ast::parse_inline("[点我](https://e.com)"),
            source: "[点我](https://e.com)".to_string().into(),
        };
        let mut images = ImageCache::new();
        let mut actions: Vec<Action> = Vec::new();
        let mut run = |events: Vec<egui::Event>, actions: &mut Vec<Action>| -> egui::Rect {
            let mut rect = egui::Rect::NOTHING;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        let ctx = ui.ctx().clone();
                        let folded: HashSet<usize> = HashSet::new();
                        let mut env = RenderEnv {
                            theme: &theme,
                            ctx: &ctx,
                            images: &mut images,
                            base_dir: None,
                            outline: &outline,
                            actions,
                            max_width: 700.0,
                            cross_sel: None,
                            folded: &folded,
                            group_tab: 0,
                            code_wrap: false,
                            quote_first: true,
                            quote_last: true,
                        };
                        rect = render_block(ui, 0, &link, &mut env, false).rect;
                    });
                },
            );
            out.textures_delta.clear();
            rect
        };
        let rect = run(vec![], &mut actions);
        let pos = rect.center();
        let _ = run(press(pos, true, modifiers), &mut actions);
        let _ = run(press(pos, false, modifiers), &mut actions);
        (rect, actions)
    };

    // 普通单击：只激活编辑，不打开链接。
    let (rect, actions) = click(egui::Modifiers::default());
    assert!(!rect.is_negative());
    assert!(
        actions.iter().any(|a| matches!(a, Action::Caret(..))),
        "普通单击链接应把光标放进链接: {actions:?}"
    );
    assert!(
        !actions.iter().any(|a| matches!(a, Action::OpenLink(_))),
        "普通单击不应打开链接: {actions:?}"
    );

    // Cmd / Ctrl+单击：打开链接，不再触发编辑光标。
    for modifiers in [
        egui::Modifiers {
            command: true,
            ..Default::default()
        },
        egui::Modifiers {
            ctrl: true,
            ..Default::default()
        },
    ] {
        let (_, actions) = click(modifiers);
        assert!(
            actions
                .iter()
                .any(|a| matches!(a, Action::OpenLink(u) if u == "https://e.com")),
            "{modifiers:?} + 单击应打开链接: {actions:?}"
        );
        assert!(
            !actions.iter().any(|a| matches!(a, Action::Caret(..))),
            "{modifiers:?} + 单击不应同时激活编辑块: {actions:?}"
        );
    }
}

/// 单击普通文字应放置光标（独立 ctx，避免与链接点击连成双击）。
#[test]
fn clicking_text_places_caret() {
    let theme = Theme::get(ThemeKind::Light);
    let outline: Vec<OutlineItem> = Vec::new();
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0));
    let run = |block: &Block,
               events: Vec<egui::Event>,
               images: &mut ImageCache,
               actions: &mut Vec<Action>|
     -> egui::Rect {
        let mut rect = egui::Rect::NOTHING;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let c = ui.ctx().clone();
                    let folded: HashSet<usize> = HashSet::new();
                    let mut env = RenderEnv {
                        theme: &theme,
                        ctx: &c,
                        images,
                        base_dir: None,
                        outline: &outline,
                        actions,
                        max_width: 700.0,
                        cross_sel: None,
                        folded: &folded,
                        group_tab: 0,
                        code_wrap: false,
                        quote_first: true,
                        quote_last: true,
                    };
                    rect = render_block(ui, 0, block, &mut env, false).rect;
                });
            },
        );
        out.textures_delta.clear();
        rect
    };
    let plain = Block::Paragraph {
        content: vec![Inline::Text("普通文字".to_string())],
        source: "普通文字".to_string().into(),
    };
    let mut images = ImageCache::new();
    let mut actions: Vec<Action> = Vec::new();
    let rect = run(&plain, vec![], &mut images, &mut actions);
    let pos = rect.center();
    let _ = run(
        &plain,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
        &mut images,
        &mut actions,
    );
    let _ = run(
        &plain,
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
        &mut images,
        &mut actions,
    );
    assert!(
        actions.iter().any(|a| matches!(a, Action::Caret(..))),
        "点普通文字应放置光标: {actions:?}"
    );
}

/// 点击一行文字右侧的空白（超出 galley 宽度）也应命中该块：
/// 光标应落到该行最后一个字符之后，而不是毫无反应。
#[test]
fn clicking_row_blank_places_caret_at_line_end() {
    let theme = Theme::get(ThemeKind::Light);
    let outline: Vec<OutlineItem> = Vec::new();
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0));
    let run = |block: &Block,
               events: Vec<egui::Event>,
               images: &mut ImageCache,
               actions: &mut Vec<Action>|
     -> egui::Rect {
        let mut rect = egui::Rect::NOTHING;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let ctx = ui.ctx().clone();
                    let folded: HashSet<usize> = HashSet::new();
                    let mut env = RenderEnv {
                        theme: &theme,
                        ctx: &ctx,
                        images,
                        base_dir: None,
                        outline: &outline,
                        actions,
                        max_width: 700.0,
                        cross_sel: None,
                        folded: &folded,
                        group_tab: 0,
                        code_wrap: false,
                        quote_first: true,
                        quote_last: true,
                    };
                    rect = render_block(ui, 0, block, &mut env, false).rect;
                });
            },
        );
        out.textures_delta.clear();
        rect
    };
    let plain = Block::Paragraph {
        content: vec![Inline::Text("短文字".to_string())],
        source: "短文字".to_string().into(),
    };
    let mut images = ImageCache::new();
    let mut actions: Vec<Action> = Vec::new();
    let rect = run(&plain, vec![], &mut images, &mut actions);
    // 点击文字右侧的行内空白：块文字只有三个字（约几十像素），
    // 点击点放在行右缘内、文字 galley 之外。
    let pos = egui::Pos2::new(rect.right() - 20.0, rect.center().y);
    assert!(
        pos.x > rect.min.x + 100.0,
        "点击点必须落在文字 galley 之外的空白区"
    );
    let press = |pos: egui::Pos2, down: bool| -> Vec<egui::Event> {
        let mut events = Vec::new();
        events.push(egui::Event::PointerMoved(pos));
        events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: down,
            modifiers: egui::Modifiers::default(),
        });
        events
    };
    let _ = run(&plain, press(pos, true), &mut images, &mut actions);
    let _ = run(&plain, press(pos, false), &mut images, &mut actions);
    assert!(
        actions.iter().any(|a| matches!(a, Action::Caret(..))),
        "点行尾空白应放置光标到行末: {actions:?}"
    );
}

/// 表格正文与表头都使用表格字号（默认比正文小一档），同时线条和次要文字对比度更清晰。
#[test]
fn table_text_matches_body_size_and_contrast_is_crisper() {
    use crate::ast::Align;
    let theme = Theme::get(ThemeKind::Light);
    let mut images = ImageCache::new();
    let outline: Vec<OutlineItem> = Vec::new();
    let mk = |s: &str| vec![Inline::Text(s.to_string())];
    let block = Block::Table {
        caption: String::new(),
        head: vec![mk("名称"), mk("说明")],
        rows: vec![vec![mk("内容"), mk("状态")]],
        align: vec![Align::Left, Align::Left],
        source: String::new().into(),
    };
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0));
    let mut actions: Vec<Action> = Vec::new();
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let ctx = ui.ctx().clone();
                let folded: HashSet<usize> = HashSet::new();
                let mut env = RenderEnv {
                    theme: &theme,
                    ctx: &ctx,
                    images: &mut images,
                    base_dir: None,
                    outline: &outline,
                    actions: &mut actions,
                    max_width: 800.0,
                    cross_sel: None,
                    folded: &folded,
                    group_tab: 0,
                    code_wrap: false,
                    quote_first: true,
                    quote_last: true,
                };
                let _ = render_block(ui, 0, &block, &mut env, false);
            });
        },
    );
    out.textures_delta.clear();
    let size_of = |text: &str| -> Option<f32> {
        out.shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == text => {
                t.galley.job.sections.first().map(|s| s.format.font_id.size)
            }
            _ => None,
        })
    };
    let want = table_text_size(&theme, &table_display(&ctx));
    assert_eq!(want, 14.0, "正文 16px 时表格默认字号应为 14px");
    assert_eq!(size_of("名称"), Some(want), "表头字号应与表格字号一致");
    assert_eq!(
        size_of("内容"),
        Some(want),
        "表格正文字号应与表格字号一致"
    );
    let pal = table_palette(&theme);
    assert!(
        pal.line.a() > 24,
        "网格线应更清晰，实际 alpha={}",
        pal.line.a()
    );
    assert!(
        pal.line_strong.a() > 42,
        "表头分隔线应更清晰，实际 alpha={}",
        pal.line_strong.a()
    );
    assert!(pal.ink_soft.r() < 0x59, "次要文字应加深以提高对比度");
}

/// 表格字号默认跟随正文普通段落并自动小一档；单独设置后渲染态立即采用新字号。
#[test]
fn table_font_size_defaults_to_paragraph_and_honors_custom_override() {
    use crate::ast::Align;
    let mut theme = Theme::get(ThemeKind::Light);
    theme.paragraph.size = 16.0;
    let mut images = ImageCache::new();
    let outline: Vec<OutlineItem> = Vec::new();
    let mk = |s: &str| vec![Inline::Text(s.to_string())];
    let block = Block::Table {
        caption: String::new(),
        head: vec![mk("名称"), mk("说明")],
        rows: vec![vec![mk("内容"), mk("状态")]],
        align: vec![Align::Left, Align::Left],
        source: String::new().into(),
    };
    for (configured, want) in [(0.0_f32, 14.0_f32), (11.0, 11.0)] {
        let ctx = egui::Context::default();
        set_table_display(
            &ctx,
            TableDisplayConfig {
                font_size: configured,
                ..Default::default()
            },
        );
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0));
        let mut actions: Vec<Action> = Vec::new();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let ctx = ui.ctx().clone();
                    let folded: HashSet<usize> = HashSet::new();
                    let mut env = RenderEnv {
                        theme: &theme,
                        ctx: &ctx,
                        images: &mut images,
                        base_dir: None,
                        outline: &outline,
                        actions: &mut actions,
                        max_width: 800.0,
                        cross_sel: None,
                        folded: &folded,
                        group_tab: 0,
                        code_wrap: false,
                        quote_first: true,
                        quote_last: true,
                    };
                    let _ = render_block(ui, 0, &block, &mut env, false);
                });
            },
        );
        out.textures_delta.clear();
        let size_of = |text: &str| -> Option<f32> {
            out.shapes.iter().find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    t.galley.job.sections.first().map(|s| s.format.font_id.size)
                }
                _ => None,
            })
        };
        assert_eq!(
            size_of("名称"),
            Some(want),
            "配置字号 {configured} 时表头字号应为 {want}"
        );
        assert_eq!(
            size_of("内容"),
            Some(want),
            "配置字号 {configured} 时表格正文字号应为 {want}"
        );
    }
}

fn long_table_block(rows: usize) -> Block {
    use crate::ast::Align;
    let mk = |s: String| vec![Inline::Text(s)];
    Block::Table {
        caption: String::new(),
        head: vec![mk("编号".to_string()), mk("名称".to_string())],
        rows: (0..rows)
            .map(|i| vec![mk(format!("R{i}")), mk(format!("行{i}"))])
            .collect(),
        align: vec![Align::Left, Align::Left],
        source: String::new().into(),
    }
}

fn table_shape_text_pos(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<f32> {
    shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text().contains(needle) => {
            Some(t.pos.y + t.galley.rect.center().y)
        }
        _ => None,
    })
}

fn table_shape_text_center(
    shapes: &[egui::epaint::ClippedShape],
    needle: &str,
) -> Option<egui::Pos2> {
    shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text().contains(needle) => {
            Some(t.pos + t.galley.rect.center().to_vec2())
        }
        _ => None,
    })
}

fn draw_table_collect(
    ctx: &egui::Context,
    theme: &Theme,
    block: &Block,
    screen: egui::Rect,
    events: Vec<egui::Event>,
    scroll: Option<f32>,
) -> (Vec<egui::epaint::ClippedShape>, Vec<Action>) {
    draw_table_collect_inner(ctx, theme, block, screen, events, scroll, false)
}

fn draw_table_collect_folded(
    ctx: &egui::Context,
    theme: &Theme,
    block: &Block,
    screen: egui::Rect,
    events: Vec<egui::Event>,
    scroll: Option<f32>,
) -> (Vec<egui::epaint::ClippedShape>, Vec<Action>) {
    draw_table_collect_inner(ctx, theme, block, screen, events, scroll, true)
}

fn draw_table_collect_inner(
    ctx: &egui::Context,
    theme: &Theme,
    block: &Block,
    screen: egui::Rect,
    events: Vec<egui::Event>,
    scroll: Option<f32>,
    folded_flag: bool,
) -> (Vec<egui::epaint::ClippedShape>, Vec<Action>) {
    let mut images = ImageCache::new();
    let mut actions: Vec<Action> = Vec::new();
    let outline: Vec<OutlineItem> = Vec::new();
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        },
        |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let ctx = ui.ctx().clone();
                let folded: HashSet<usize> = if folded_flag {
                    [0usize].into_iter().collect()
                } else {
                    HashSet::new()
                };
                let mut draw = |ui: &mut egui::Ui| {
                    let mut env = RenderEnv {
                        theme,
                        ctx: &ctx,
                        images: &mut images,
                        base_dir: None,
                        outline: &outline,
                        actions: &mut actions,
                        max_width: 800.0,
                        cross_sel: None,
                        folded: &folded,
                        group_tab: 0,
                        code_wrap: false,
                        quote_first: true,
                        quote_last: true,
                    };
                    let _ = render_block(ui, 0, block, &mut env, false);
                };
                if let Some(offset) = scroll {
                    egui::ScrollArea::vertical()
                        .id_salt("table_scroll_test")
                        .vertical_scroll_offset(offset)
                        .show(ui, |ui| {
                            ui.add_space(180.0);
                            draw(ui);
                        });
                } else {
                    draw(ui);
                }
            });
        },
    );
    out.textures_delta.clear();
    (out.shapes, actions)
}

fn draw_table_once(
    ctx: &egui::Context,
    theme: &Theme,
    block: &Block,
    screen: egui::Rect,
    events: Vec<egui::Event>,
    scroll: Option<f32>,
) -> Vec<egui::epaint::ClippedShape> {
    draw_table_collect(ctx, theme, block, screen, events, scroll).0
}

/// 表格默认展开全部数据行；右上角折叠按钮切换折叠态，折叠时保留前 10 行
/// 并在底部给展开入口，点击发出 `FoldToggle`（与代码块同一套交互）。
#[test]
fn long_table_fold_button_collapses_to_ten_rows_and_footer_expands() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    set_table_display(&ctx, TableDisplayConfig::default());
    let block = long_table_block(15);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 700.0));

    // 默认展开：全部数据行可见，右上角按钮叫「折叠」。
    let (shapes, _) = draw_table_collect(&ctx, &theme, &block, screen, vec![], None);
    assert!(
        table_shape_text_center(&shapes, "行14").is_some(),
        "默认展开态应显示全部 15 行"
    );
    let fold_btn = table_shape_text_center(&shapes, "折叠").expect("右上角应有折叠按钮");

    let press = |pos| {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
        ]
    };
    let release = |pos| {
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        }]
    };
    let _ = draw_table_collect(&ctx, &theme, &block, screen, press(fold_btn), None);
    let (_, actions) = draw_table_collect(&ctx, &theme, &block, screen, release(fold_btn), None);
    assert!(
        actions.iter().any(|a| matches!(a, Action::FoldToggle(0))),
        "点击右上角折叠按钮应发出 FoldToggle：{actions:?}"
    );

    // 折叠态（由 EditorState.folded 提供）：只保留前 10 行预览 + 底部展开栏。
    let shapes = draw_table_collect_folded(&ctx, &theme, &block, screen, vec![], None).0;
    assert!(
        table_shape_text_center(&shapes, "已折叠 5 行").is_some(),
        "折叠态底部应有折叠提示"
    );
    assert!(
        table_shape_text_center(&shapes, "行14").is_none(),
        "折叠态不应渲染第 11 行以后的数据"
    );
    assert!(
        table_shape_text_center(&shapes, "行9").is_some(),
        "折叠态应保留前 10 行预览"
    );
    let footer = table_shape_text_center(&shapes, "已折叠 5 行").unwrap();
    let _ = draw_table_collect_folded(&ctx, &theme, &block, screen, press(footer), None);
    let (_, actions) =
        draw_table_collect_folded(&ctx, &theme, &block, screen, release(footer), None);
    assert!(
        actions.iter().any(|a| matches!(a, Action::FoldToggle(0))),
        "点击底部折叠栏应发出 FoldToggle：{actions:?}"
    );

    // 关闭折叠预览：折叠后收起全部数据行，只留表头与摘要栏。
    let mut display = TableDisplayConfig::default();
    display.partial_display = false;
    set_table_display(&ctx, display);
    let shapes = draw_table_collect_folded(&ctx, &theme, &block, screen, vec![], None).0;
    assert!(
        table_shape_text_center(&shapes, "行0").is_none(),
        "关闭预览后折叠态不应显示数据行"
    );
    assert!(
        table_shape_text_center(&shapes, "已折叠 15 行").is_some(),
        "关闭预览后摘要素要显示已折叠 15 行"
    );
}

/// 表头滚出视口上沿时，开启「冻结表头」会在可视区顶部重画一条表头。
#[test]
fn frozen_header_sticks_to_viewport_top_when_scrolled() {
    let theme = Theme::get(ThemeKind::Light);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 300.0));
    let block = long_table_block(12);

    let mut display = TableDisplayConfig::default();
    display.partial_display = false;
    display.freeze_header = true;
    let ctx = egui::Context::default();
    set_table_display(&ctx, display);
    let shapes = draw_table_once(&ctx, &theme, &block, screen, vec![], Some(280.0));
    let sticky_y = table_shape_text_pos(&shapes, "编号");
    assert!(
        sticky_y.is_some_and(|y| y > 0.0 && y < 80.0),
        "冻结表头应贴在视口顶部, 实际 {sticky_y:?}"
    );

    display.freeze_header = false;
    let ctx = egui::Context::default();
    set_table_display(&ctx, display);
    let shapes = draw_table_once(&ctx, &theme, &block, screen, vec![], Some(280.0));
    let header_y = table_shape_text_pos(&shapes, "编号");
    assert!(
        header_y.is_none_or(|y| y < 0.0 || y > 80.0),
        "关闭冻结后不应在视口顶部重画表头, 实际 {header_y:?}"
    );
}

/// 智能列宽：内容明显更长的列应分到更多宽度；关闭后各列等宽。
#[test]
fn smart_column_width_gives_long_column_more_room() {
    use crate::ast::Align;
    let theme = Theme::get(ThemeKind::Light);
    let mk = |s: &str| vec![Inline::Text(s.to_string())];
    let block = Block::Table {
        caption: String::new(),
        head: vec![mk("A"), mk("很长的内容说明标题列")],
        rows: vec![vec![mk("1"), mk("这是一段明显更长的单元格内容")]],
        align: vec![Align::Left, Align::Left],
        source: String::new().into(),
    };
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 300.0));
    let pos_of = |smart: bool| -> f32 {
        let ctx = egui::Context::default();
        let mut display = TableDisplayConfig::default();
        display.smart_width = smart;
        display.partial_display = false;
        set_table_display(&ctx, display);
        let shapes = draw_table_once(&ctx, &theme, &block, screen, vec![], None);
        // 表头第二列文字起点（左对齐）即第二列的 x 起点 + 13。
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text().contains("很长的内容") => {
                    Some(t.pos.x)
                }
                _ => None,
            })
            .expect("应渲染第二列表头")
    };
    let smart_x = pos_of(true);
    let equal_x = pos_of(false);
    assert!(
        smart_x < equal_x - 40.0,
        "智能列宽应把第一列压窄、第二列起点提前: smart={smart_x} equal={equal_x}"
    );
}

/// 拖拽表格列分隔线：左右拖应实时改变相邻两列宽度，松手后上报 `TableColumnWidths`。
#[test]
fn dragging_table_column_separator_resizes_and_commits() {
    use crate::ast::Align;
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let mut display = TableDisplayConfig::default();
    display.smart_width = false;
    display.partial_display = false;
    set_table_display(&ctx, display);
    set_table_bar_visible(&ctx, false);
    let mk = |s: &str| vec![Inline::Text(s.to_string())];
    let block = Block::Table {
        caption: String::new(),
        head: vec![mk("A"), mk("B")],
        rows: vec![vec![mk("1"), mk("2")]],
        align: vec![Align::Center, Align::Center],
        source: String::new().into(),
    };
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 300.0));
    let (shapes, _) = draw_table_collect(&ctx, &theme, &block, screen, vec![], None);
    // 找表头两个等宽单元格填充矩形，第一列右缘就是列分隔线。
    let mut header_rects: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if r.fill != egui::Color32::TRANSPARENT
                    && r.rect.width() > 250.0
                    && r.rect.width() < 600.0 // 排除整表外框（紧凑后也会落进高度区间）
                    && r.rect.height() > 20.0
                    && r.rect.height() < 60.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    let top = header_rects
        .iter()
        .map(|r| r.top())
        .fold(f32::INFINITY, f32::min);
    header_rects.retain(|r| (r.top() - top).abs() < 1.0);
    header_rects.sort_by(|a, b| a.left().total_cmp(&b.left()));
    assert_eq!(header_rects.len(), 2, "应找到表头两列矩形");
    let boundary = header_rects[0].right();
    let y = header_rects[0].center().y;
    let pos = egui::Pos2::new(boundary, y);
    let moved = egui::Pos2::new(boundary + 90.0, y);
    let btn = |p: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let mut actions = Vec::new();
    let mut run = |events: Vec<egui::Event>| {
        let (_, a) = draw_table_collect(&ctx, &theme, &block, screen, events, None);
        actions.extend(a);
    };
    // 先悬停一帧，让指针进入手柄命中带。
    run(vec![egui::Event::PointerMoved(pos)]);
    assert!(
        table_col_resize_busy(&ctx, 0),
        "悬停在列分隔线上时应进入可拖拽状态"
    );
    run(vec![btn(pos, true)]);
    run(vec![egui::Event::PointerMoved(egui::Pos2::new(
        boundary + 40.0,
        y,
    ))]);
    run(vec![egui::Event::PointerMoved(moved)]);
    run(vec![btn(moved, false), egui::Event::PointerMoved(moved)]);
    let committed = actions.iter().find_map(|a| match a {
        Action::TableColumnWidths(0, widths) => Some(widths.clone()),
        _ => None,
    });
    let widths = committed.unwrap_or_else(|| panic!("松手后应上报列宽：{actions:?}"));
    assert_eq!(widths.len(), 2);
    assert!(
        widths[0] > widths[1] + 60.0,
        "向右拖分隔线后第一列应明显变宽：{widths:?}"
    );
    let sum: f32 = widths.iter().sum();
    assert!((sum - 784.0).abs() < 2.0, "两列总宽应保持铺满：{widths:?}");
}

/// 表格单元格内右键应上报 TableContextMenu（块下标、表头含行的行号、列号、屏幕坐标）。
#[test]
fn right_click_in_cell_reports_table_context_menu_target() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let mut display = TableDisplayConfig::default();
    display.partial_display = false;
    set_table_display(&ctx, display);
    let block = long_table_block(3);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 500.0));
    let shapes = draw_table_once(&ctx, &theme, &block, screen, vec![], None);
    let cell = table_shape_text_center(&shapes, "R1").expect("应渲染第二行第一列");
    let mv = vec![egui::Event::PointerMoved(cell)];
    let button = |pressed: bool| {
        vec![egui::Event::PointerButton {
            pos: cell,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]
    };
    let _ = draw_table_collect(&ctx, &theme, &block, screen, mv, None);
    let _ = draw_table_collect(&ctx, &theme, &block, screen, button(true), None);
    let (_, actions) = draw_table_collect(&ctx, &theme, &block, screen, button(false), None);
    assert!(
        actions.iter().any(|a| matches!(
            a,
            Action::TableContextMenu(0, 2, 0, pos) if (*pos - cell).length() < 2.0
        )),
        "右键第二行第一列应上报 TableContextMenu(0, 2, 0, pos)，实际：{actions:?}"
    );
}

/// 表格外框 / 工具条必须与正文网格同宽：父 Ui 比 `env.max_width` 宽时，
/// 外框不能再被工具条撑到父宽度，否则正文右侧会多出一段空白。
#[test]
fn table_frame_and_grid_share_the_same_width() {
    use crate::ast::Align;
    let theme = Theme::get(ThemeKind::Light);
    let mk = |s: &str| vec![Inline::Text(s.to_string())];
    let block = Block::Table {
        caption: String::new(),
        head: vec![mk("列1"), vec![], mk("列3")],
        rows: vec![vec![], vec![], vec![]],
        align: vec![Align::Left, Align::Left, Align::Left],
        source: String::new().into(),
    };
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 500.0));
    let _ = draw_table_once(&ctx, &theme, &block, screen, vec![], None);
    let shapes = draw_table_once(&ctx, &theme, &block, screen, vec![], None);
    let mut card: Option<egui::Rect> = None;
    let mut header_right = 0.0f32;
    for cs in &shapes {
        if let egui::Shape::Rect(r) = &cs.shape {
            let rect = r.rect;
            if rect.height() > 100.0 && rect.width() > 100.0 && rect.width() < screen.width() {
                card = Some(card.map_or(rect, |c| c.union(rect)));
            }
            if (rect.height() - 28.0).abs() < 0.5 && (rect.top() - 52.0).abs() < 0.5 {
                header_right = header_right.max(rect.right());
            }
        }
    }
    let card = card.expect("应画出表格外框");
    assert!(
        (card.right() - header_right).abs() < 0.5,
        "外框右侧 {:.1} 应与表头网格右侧 {:.1} 对齐",
        card.right(),
        header_right
    );
    assert!(
        (card.right() - 808.0).abs() < 1.0,
        "外框应约束在 max_width 内，实际右缘 {:.1}",
        card.right()
    );
}

/// 某一行里有单元格换行时，同行较短单元格的底色矩形、列分隔线都要撑到
/// 整个行高（回归：末行只有一格换行时，竖线提前断在矮单元格底边、下方留白）。
#[test]
fn wrapped_table_row_stretches_short_cells_and_grid_lines() {
    use crate::ast::Align;
    let theme = Theme::get(ThemeKind::Light);
    let mk = |s: &str| vec![Inline::Text(s.to_string())];
    let block = Block::Table {
        caption: String::new(),
        head: vec![mk("元素"), mk("初始化前"), mk("初始化后")],
        rows: vec![vec![
            mk("数据库列表"),
            mk("无"),
            mk("出现 postgres、template1、<你的用户名> 三个库这是一段很长的文字会换行"),
        ]],
        align: vec![Align::Left, Align::Left, Align::Left],
        source: String::new().into(),
    };
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(440.0, 500.0));
    let _ = draw_table_once(&ctx, &theme, &block, screen, vec![], None);
    let shapes = draw_table_once(&ctx, &theme, &block, screen, vec![], None);

    let cells: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if r.rect.width() > 30.0
                    && r.rect.height() > 10.0
                    && r.rect.top() > 45.0
                    && r.fill.a() > 0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    let last_top = cells.iter().map(|r| r.top()).fold(f32::MIN, f32::max);
    let last_row: Vec<egui::Rect> = cells
        .into_iter()
        .filter(|r| (r.top() - last_top).abs() < 0.5)
        .collect();
    assert!(last_row.len() >= 3, "应画出末行三格底色，实际 {last_row:?}");
    let row_bottom = last_row.iter().map(|r| r.bottom()).fold(f32::MIN, f32::max);
    assert!(
        row_bottom - last_top > 30.0,
        "末行应被长单元格撑成多行高度，实际 {row_bottom} - {last_top}"
    );
    for r in &last_row {
        assert!(
            (r.bottom() - row_bottom).abs() < 0.5,
            "同行较短单元格底色底边应与换行单元格齐平：{last_row:?}"
        );
    }
    let vlines: Vec<(f32, f32)> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::LineSegment { points, .. }
                if (points[0].x - points[1].x).abs() < 0.5
                    && (points[1].y - points[0].y).abs() > 20.0 =>
            {
                Some((points[0].y.min(points[1].y), points[0].y.max(points[1].y)))
            }
            _ => None,
        })
        .collect();
    assert!(vlines.len() >= 2, "应画出至少两条列分隔线，实际 {vlines:?}");
    for (_, bottom) in vlines {
        assert!(
            (bottom - row_bottom).abs() < 0.5,
            "列分隔线应贯穿到最后一行底边 {row_bottom:.1}，实际止于 {bottom:.1}"
        );
    }
}

/// 单行单元格保持紧凑：上下内边距各 4px，默认 16pt 正文下单行约 28px
/// （旧版 16px 内边距时为 36px），避免表格行高过高显得松垮。
#[test]
fn single_line_table_rows_are_compact() {
    use crate::ast::Align;
    let theme = Theme::get(ThemeKind::Light);
    let mk = |s: &str| vec![Inline::Text(s.to_string())];
    let block = Block::Table {
        caption: String::new(),
        head: vec![mk("现象"), mk("根因"), mk("解法")],
        rows: vec![
            vec![mk("公式显示成源码"), mk("未加载引擎"), mk("内嵌 KaTeX")],
            vec![
                mk("代码块背景消失"),
                mk("禁用背景图形"),
                mk("加 print-color-adjust"),
            ],
        ],
        align: vec![Align::Left, Align::Left, Align::Left],
        source: String::new().into(),
    };
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 500.0));
    let _ = draw_table_once(&ctx, &theme, &block, screen, vec![], None);
    let shapes = draw_table_once(&ctx, &theme, &block, screen, vec![], None);
    fn flatten(shape: &egui::Shape, out: &mut Vec<egui::Shape>) {
        match shape {
            egui::Shape::Vec(v) => {
                for s in v {
                    flatten(s, out);
                }
            }
            other => out.push(other.clone()),
        }
    }
    let mut flat = Vec::new();
    for cs in &shapes {
        flatten(&cs.shape, &mut flat);
    }
    let cells: Vec<f32> = flat
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Rect(r)
                if r.rect.width() > 30.0
                    && r.rect.top() >= 50.0
                    && r.rect.height() >= 20.0
                    && r.rect.height() <= 34.0
                    && r.fill.a() > 0 =>
            {
                Some(r.rect.height())
            }
            _ => None,
        })
        .collect();
    assert!(cells.len() >= 9, "应画出表头与两行共 9 格，实际 {cells:?}");
    assert!(
        cells.iter().all(|h| (*h - 28.0).abs() < 1.0),
        "单行单元格高度应紧凑到 ~28px，实际 {cells:?}"
    );
}

/// 列数超过 5 列且开启「多列横向滚动」时，表格底部会绘制可拖动的横向滚动条；
/// 5 列及以下、或关闭该设置时不出现。
#[test]
fn table_over_five_columns_shows_horizontal_scrollbar() {
    use crate::ast::Align;
    let theme = Theme::get(ThemeKind::Light);
    let mk = |s: &str| vec![Inline::Text(s.to_string())];
    let has_scrollbar = |cols: usize, enabled: bool| -> bool {
        let head: Vec<_> = (0..cols).map(|i| mk(&format!("列{i}"))).collect();
        let row: Vec<_> = (0..cols).map(|i| mk(&format!("值{i}"))).collect();
        let block = Block::Table {
            caption: String::new(),
            head,
            rows: vec![row],
            align: vec![Align::Left; cols],
            source: String::new().into(),
        };
        let ctx = egui::Context::default();
        set_table_display(
            &ctx,
            TableDisplayConfig {
                hscroll_over_five: enabled,
                ..Default::default()
            },
        );
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 500.0));
        let _ = draw_table_once(&ctx, &theme, &block, screen, vec![], None);
        let shapes = draw_table_once(&ctx, &theme, &block, screen, vec![], None);
        // 滑块是表格底部一条薄短圆角矩形（占位 8px，滑块约 4px 高，带主题色）。
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Rect(r) => {
                r.rect.height() > 1.0
                    && r.rect.height() <= 6.0
                    && r.rect.width() > 100.0
                    && r.rect.top() > 70.0
                    && r.fill.a() > 24
            }
            _ => false,
        })
    };
    assert!(!has_scrollbar(5, true), "5 列不应出现横向滚动条");
    assert!(!has_scrollbar(6, false), "关闭多列横向滚动后 6 列不应出现滚动条");
    assert!(has_scrollbar(6, true), "开启后 6 列应显示横向滚动条");
}

/// 六列表格的横向滚动条可拖动：向右拖动滑块后列内容应向左滚动。
#[test]
fn dragging_table_horizontal_scrollbar_scrolls_columns() {
    use crate::ast::Align;
    let theme = Theme::get(ThemeKind::Light);
    let mk = |s: &str| vec![Inline::Text(s.to_string())];
    let cols = 6usize;
    let head: Vec<_> = (0..cols).map(|i| mk(&format!("列{i}"))).collect();
    let row: Vec<_> = (0..cols).map(|i| mk(&format!("值{i}"))).collect();
    let block = Block::Table {
        caption: String::new(),
        head,
        rows: vec![row],
        align: vec![Align::Left; cols],
        source: String::new().into(),
    };
    let ctx = egui::Context::default();
    set_table_display(
        &ctx,
        TableDisplayConfig {
            hscroll_over_five: true,
            ..Default::default()
        },
    );
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 500.0));
    let _ = draw_table_collect(&ctx, &theme, &block, screen, vec![], None);
    let shapes = draw_table_collect(&ctx, &theme, &block, screen, vec![], None).0;
    let col_x = |shapes: &[egui::epaint::ClippedShape]| -> f32 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == "列1" => Some(t.pos.x),
                _ => None,
            })
            .expect("应渲染出第二列表头")
    };
    let x_before = col_x(&shapes);
    let handle = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if r.rect.height() > 1.0
                    && r.rect.height() <= 6.0
                    && r.rect.width() > 100.0
                    && r.rect.top() > 70.0
                    && r.fill.a() > 24 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("六列表格应画出横向滚动条滑块");
    let start = handle.center();
    let end = start + egui::vec2(80.0, 0.0);
    let btn = |p: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = draw_table_collect(
        &ctx,
        &theme,
        &block,
        screen,
        vec![egui::Event::PointerMoved(start)],
        None,
    );
    let _ = draw_table_collect(&ctx, &theme, &block, screen, vec![btn(start, true)], None);
    for step in 1..=4 {
        let p = start + (end - start) * (step as f32 / 4.0);
        let _ = draw_table_collect(
            &ctx,
            &theme,
            &block,
            screen,
            vec![egui::Event::PointerMoved(p)],
            None,
        );
    }
    let _ = draw_table_collect(
        &ctx,
        &theme,
        &block,
        screen,
        vec![btn(end, false), egui::Event::PointerMoved(end)],
        None,
    );
    let shapes = draw_table_collect(&ctx, &theme, &block, screen, vec![], None).0;
    let x_after = col_x(&shapes);
    assert!(
        x_after < x_before - 30.0,
        "向右拖动滚动条后表格内容应向左滚动：before={x_before} after={x_after}"
    );
}
