use super::harness::*;
use super::*;

/// 长文档（内容高于视口）：拖到视口之外要能自动滚动并一路选到底部块。
#[test]
fn drag_beyond_viewport_autoscrolls_to_bottom_block() {
    let mut src = String::new();
    for i in 0..40 {
        src.push_str(&format!(
            "第 {i} 段文字内容，带 `code_{i}` 的行内代码也一并排进去。\n\n"
        ));
    }
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(&src, None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_of_key(&shapes, "code_0", EDITOR_TOP, 0);
    // 终点在视口外：按下后先滚一帧再落到视口底缘之外，靠越界自动滚动延伸。
    let below = egui::pos2(start.x + 40.0, 1400.0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(start, true)],
    );
    for k in 1..=20 {
        let p = egui::pos2(
            start.x + 40.0,
            start.y + (below.y - start.y) * k as f32 / 20.0,
        );
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(p)],
        );
    }
    // 停在视口之外持续滚动，直到内容不再移动（最多 120 帧）
    let mut last_sel_end = app.editor.cross_sel.map_or(0, |s| s.2);
    let mut still = 0;
    for _ in 0..120 {
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(below)],
        );
        let end = app.editor.cross_sel.map_or(0, |s| s.2.max(s.0));
        if end == last_sel_end {
            still += 1;
            if still >= 6 {
                break;
            }
        } else {
            still = 0;
            last_sel_end = end;
        }
    }
    let last = app.doc.blocks.len() - 1;
    // 松手前指针仍在视口外：按最后一次落点松手
    let p = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(below);
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, false)]);
    let sel = app.editor.cross_sel.unwrap_or((0, 0, 0, 0));
    assert!(
        sel.0.min(sel.2) == 0 && sel.0.max(sel.2) >= last - 2,
        "拖到视口外应自动滚动并选到文档末尾附近，实际选区 {sel:?}（末块 {last}）"
    );
    let got = sweep_expect(&app.doc, app.editor.cross_sel);
    assert!(
        got.contains("第 30 段") || got.contains("第 39 段"),
        "选区应包含视口外的段落文字，实际长度 {}",
        got.chars().count()
    );
}

/// 跟随系统：系统深浅档一变，配色立刻跟着换；关掉跟随后系统档不再插手。
#[test]
fn theme_follow_system_tracks_the_os_theme() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.config.theme = ThemeKind::Light;
    app.config.theme_follow_system = true;
    app.rebuild_theme();
    assert_eq!(app.theme.kind, ThemeKind::Light, "没收到系统档时按浅色兜底");

    run_frame_os_theme(&ctx, &mut app, &mut frame, Some(egui::Theme::Dark));
    assert_eq!(app.theme.kind, ThemeKind::Dark, "系统转深色应立刻换配色");
    run_frame_os_theme(&ctx, &mut app, &mut frame, Some(egui::Theme::Light));
    assert_eq!(app.theme.kind, ThemeKind::Light, "系统转回浅色也要跟着换");

    app.config.theme_follow_system = false;
    app.rebuild_theme();
    run_frame_os_theme(&ctx, &mut app, &mut frame, Some(egui::Theme::Dark));
    assert_eq!(
        app.theme.kind,
        ThemeKind::Light,
        "不跟随时系统档不该插手手动选择"
    );
}

/// 源码模式行高跟随「源码模式行距」设置：字号 × 倍数。
/// 写死成物理尺寸会让源码模式字号远小于正文，行距设置也一同失效。
#[test]
fn source_mode_row_height_follows_line_height_setting() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("甲\n乙\n丙\n丁", None);
    app.home = false;
    app.execute(Command::ToggleSource, &ctx);
    assert!(app.config.source_mode, "夹具应已切到源码模式");

    for setting in [1.0, 2.0] {
        app.config.line_height = setting;
        app.apply_config(&ctx);
        let got = source_row_height(&ctx, &mut app, &mut frame);
        let want = app.theme.mono * setting;
        assert!(
            (got - want).abs() < 1.5,
            "行距设置 {setting} 下源码行高 {got:.2}pt 应为字号 × 倍数（{want:.2}pt）"
        );
    }
}

/// 标题栏锁定约 1 cm 高，且主界面按钮要在这一行里垂直居中——
/// 不能因为加高就把内容顶到上缘，跟 macOS 红绿灯错开。
#[test]
fn titlebar_is_one_centimeter_tall_and_centered() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let bar = shapes.first().expect("至少要画出标题栏背景");
    assert!(
        (bar.clip_rect.height() - TITLEBAR_HEIGHT).abs() < 0.01,
        "标题栏高度应是 {TITLEBAR_HEIGHT} 逻辑点（约 1 cm），实际 {}",
        bar.clip_rect.height()
    );
    let title = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "主界面" => Some(t),
            _ => None,
        })
        .expect("标题栏上的主界面按钮");
    let title_mid = title.pos.y + title.galley.rect.height() / 2.0;
    assert!(
        (title_mid - TITLEBAR_HEIGHT / 2.0).abs() < 2.0,
        "主界面按钮文字应在标题栏垂直居中，实际文字中点 {title_mid}"
    );
}

/// 标题栏「主界面」按钮和活动标签必须是同高、上下对齐的两块盒子。
#[test]
fn titlebar_home_button_matches_active_tab_height() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let boxes: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if r.rect.top() < TITLEBAR_HEIGHT
                    && r.rect.height() > 30.0
                    && r.rect.width() < 400.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    let home = boxes
        .iter()
        .find(|r| (r.width() - HOME_BUTTON_WIDTH).abs() < 0.5)
        .expect("标题栏应有主界面按钮盒子");
    let tab = boxes
        .iter()
        .find(|r| (r.width() - TAB_CHIP_WIDTH).abs() < 0.5)
        .expect("标题栏应有活动标签盒子");
    assert!(
        (home.height() - tab.height()).abs() < 0.01,
        "两个盒子高度应一致：主界面 {home:?}，标签 {tab:?}"
    );
    assert!(
        (home.top() - tab.top()).abs() < 0.01 && (home.bottom() - tab.bottom()).abs() < 0.01,
        "两个盒子上下缘应对齐：主界面 {home:?}，标签 {tab:?}"
    );
    let gap = tab.left() - home.right();
    assert!(
        (4.0..=14.0).contains(&gap),
        "主界面与第一个标签之间应留一小段缝（原 26pt 太远）：{gap:.2}pt"
    );
}

/// 标题栏只剩「主界面」入口：点它回首页，但不关闭已有文档。
#[test]
fn titlebar_main_view_button_returns_home() {
    fn button_pos(shapes: &[egui::epaint::ClippedShape], text: &str) -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == text && t.pos.y < TITLEBAR_HEIGHT => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("标题栏上应有「{text}」按钮"))
    }
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();

    app.new_document();
    assert!(!app.home && app.tabs.len() == 1);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = button_pos(&shapes, "主界面");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.home, "点标题栏「主界面」应进入首页");
    assert_eq!(app.tabs.len(), 1, "回首页不应关掉已有标签");
}

/// 文档打开且大纲侧栏展开时切回主界面：大纲必须跟着隐藏，不能留在主界面左侧。
#[test]
fn sidebar_outline_hides_when_switching_to_home() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("# 第一章标题\n\n正文\n\n## 第二章标题\n\n正文", None);
    app.outline = app.doc.outline();
    app.home = false;
    app.config.show_sidebar = true;
    app.side_tab = SideTab::Outline;
    app.config.show_outline = true;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        shapes.iter().any(|cs| matches!(
            &cs.shape,
            egui::Shape::Text(t) if t.galley.text() == "第一章标题"
        )),
        "切回主界面前，大纲应处于显示状态"
    );

    let home_pos = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "主界面" && t.pos.y < TITLEBAR_HEIGHT => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("标题栏应有「主界面」按钮");
    for ev in [
        vec![egui::Event::PointerMoved(home_pos)],
        vec![pointer_button(home_pos, true)],
        vec![pointer_button(home_pos, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.home, "应已切回主界面");
    assert!(
        !shapes.iter().any(|cs| matches!(
            &cs.shape,
            egui::Shape::Text(t) if t.galley.text() == "第一章标题"
        )),
        "主界面不应继续显示文档大纲"
    );
}

/// 主界面按钮仍是 3 cm 定宽，标签条末尾的 + 是 40 pt 小方块；文档名不占标题栏。
#[test]
fn titlebar_main_view_width_and_plus_button() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        !shapes.iter().any(|cs| matches!(
            &cs.shape,
            egui::Shape::Text(t) if t.galley.text() == "Markd" && t.pos.y < TITLEBAR_HEIGHT
        )),
        "文档名不应占据「主界面」左侧"
    );
    let center = |text: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == text && t.pos.y < TITLEBAR_HEIGHT => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let home = center("主界面").expect("标题栏应有「主界面」按钮");
    let plus = center("+").expect("标题栏应有「+ 新建」按钮");
    let spacing = ctx.style_of(egui::Theme::Dark).spacing.item_spacing.x;
    let expected =
        HOME_BUTTON_WIDTH / 2.0 + TITLEBAR_HOME_GAP + spacing + NEW_TAB_BUTTON_WIDTH / 2.0;
    assert!(
        (plus.x - home.x - expected).abs() < 2.0,
        "主界面/新建按钮宽度不符：文字中心间距 {}，按 3 cm / 40 pt 应为 {expected}",
        plus.x - home.x
    );
}

/// 恢复的标签条：+ 新建 → 出现「新建标签页一/二」标签；点标签切换、点 × 关闭。
#[test]
fn titlebar_tab_strip_creates_switches_and_closes() {
    fn center(shapes: &[egui::epaint::ClippedShape], text: &str, nth: usize) -> egui::Pos2 {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == text && t.pos.y < TITLEBAR_HEIGHT => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .nth(nth)
            .unwrap_or_else(|| panic!("标题栏上应有第 {nth} 个「{text}」"))
    }
    fn click_at(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_real_frame(ctx, app, frame, ev);
        }
        for _ in 0..2 {
            run_real_frame(ctx, app, frame, vec![]);
        }
    }
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();

    // 首页态点 +：新建标签并离开首页。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let plus = center(&shapes, "+", 0);
    click_at(&ctx, &mut app, &mut frame, plus);
    assert!(!app.home && app.tabs.len() == 1, "+ 应新建标签并离开首页");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let _ = center(&shapes, "新建标签页一", 0);
    let _ = center(&shapes, "×", 0);

    // 再建一个，默认名应递增为「新建标签页二」，点回第一个标签切换。
    app.new_document();
    assert_eq!(app.active, 1);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let _ = center(&shapes, "新建标签页二", 0);
    let first = center(&shapes, "新建标签页一", 0);
    click_at(&ctx, &mut app, &mut frame, first);
    assert_eq!(app.active, 0, "点第一个标签应切回第一个文档");

    // 激活标签上的 × 只关当前标签。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let close = center(&shapes, "×", 0);
    click_at(&ctx, &mut app, &mut frame, close);
    assert_eq!(app.tabs.len(), 1, "× 应只关闭激活标签");
    assert_eq!(app.active, 0);
}

/// 长标题标签不画省略号，而是把完整文字裁进标签并用右侧渐变弱化。
#[test]
fn titlebar_long_tab_title_fades_at_right_edge() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    let long = "1-如何搭建自己的模型工具与流程实践指南-长标题测试文本继续延伸";
    app.tabs[0].path = Some(std::path::PathBuf::from(format!("/tmp/{long}.md")));
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let title = shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text().starts_with("1-如何") && t.pos.y < TITLEBAR_HEIGHT => {
            Some(t.galley.text().to_string())
        }
        _ => None,
    });
    assert_eq!(title.as_deref(), Some(long), "标签应保留完整标题并靠裁剪/渐变收尾，不加省略号");
    let has_fade = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Mesh(m) => {
            m.vertices.len() >= 4
                && m.vertices.iter().any(|v| v.color.a() == 0)
                && m.vertices.iter().any(|v| v.color == app.theme.bg)
                && m.vertices.iter().all(|v| v.pos.y <= TITLEBAR_HEIGHT + 1.0)
        }
        _ => false,
    });
    assert!(has_fade, "长标题右缘应画一层渐变弱化");
}

/// 标签之间的间隔要紧凑（浏览器式），不是 egui 默认的 8pt：
/// 两个同宽标签的文字中心间距应恰为 TAB_CHIP_WIDTH + TAB_CHIP_GAP。
#[test]
fn titlebar_tabs_use_a_tight_gap() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.new_document(); // 「新建标签页一」「新建标签页二」两个标签。
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);

    let centers: Vec<f32> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text().starts_with("新建标签页") && t.pos.y < TITLEBAR_HEIGHT =>
            {
                Some((t.pos + t.galley.rect.center().to_vec2()).x)
            }
            _ => None,
        })
        .collect();
    assert_eq!(centers.len(), 2, "应有两个标签文字");
    let measured = (centers[1] - centers[0]).abs();
    let expected = TAB_CHIP_WIDTH + TAB_CHIP_GAP;
    assert!(
        (measured - expected).abs() < 1.5,
        "标签中心间距 {measured} 应约等于 标签宽 {TAB_CHIP_WIDTH} + 间隔 {TAB_CHIP_GAP} = {expected}"
    );
}

/// 标签页多到放不下时，所有标签等宽收缩、全部显示，而不是把后面的标签折成「…」。
#[test]
fn titlebar_tabs_shrink_evenly_instead_of_hiding_with_ellipsis() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    for _ in 0..8 {
        app.new_document();
    }
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext_with_width(&ctx, &mut app, &mut frame, vec![], 1280.0);
    let xs: Vec<f32> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text().starts_with("新建标签页") && t.pos.y < TITLEBAR_HEIGHT =>
            {
                Some(t.pos.x)
            }
            _ => None,
        })
        .collect();
    assert_eq!(xs.len(), 8, "8 个标签都应显示出来");
    assert!(
        !shapes.iter().any(|cs| matches!(
            &cs.shape,
            egui::Shape::Text(t) if t.galley.text() == "…" && t.pos.y < TITLEBAR_HEIGHT
        )),
        "标签页很多时应等宽收缩，而不是出现省略号"
    );
    let steps: Vec<f32> = xs.windows(2).map(|w| w[1] - w[0]).collect();
    let step = steps[0];
    assert!(
        step < TAB_CHIP_WIDTH,
        "标签应比固定宽度更窄，实测 {step}"
    );
    assert!(
        step - TAB_CHIP_GAP >= TAB_CHIP_MIN_WIDTH - 0.1,
        "收缩后也不能低于最小可用宽度，实测标签宽 {}",
        step - TAB_CHIP_GAP
    );
    for (k, s) in steps.iter().enumerate() {
        assert!(
            (*s - step).abs() < 0.5,
            "第 {k} 段标签间距 {s} 应与其它标签一样等宽（基准 {step}）",
        );
    }
}

/// 拖入的 .md 文件应用即时渲染模式（Hybrid View）打开，而不是继承全局的源码模式。
#[test]
fn dropping_md_file_switches_off_source_mode() {
    use eframe::App as _;
    use std::sync::Arc;

    #[derive(Debug)]
    struct TestDroppedFile(std::path::PathBuf);
    impl egui::DroppedFile for TestDroppedFile {
        fn path(&self) -> &std::path::Path {
            &self.0
        }
        fn bytes(&self) -> Result<Vec<u8>, String> {
            std::fs::read(&self.0).map_err(|e| e.to_string())
        }
    }

    // 准备一个真实的 .md 文件。
    let path = std::env::temp_dir().join(format!("markd-drop-{}.md", std::process::id()));
    std::fs::write(&path, "# 拖入的文档\n\n正文").expect("临时文件应可写");

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.config.source_mode = true; // 用户此前正处在源码模式。
    let tabs_before = app.tabs.len();

    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 800.0),
        )),
        dropped_files: vec![Arc::new(TestDroppedFile(path.clone())) as _],
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |root| {
        let mut root = egui::Ui::new(
            root.ctx().clone(),
            egui::Id::unique("markd_test_root"),
            egui::UiBuilder::new(),
        );
        app.ui(&mut root, &mut frame);
    });
    out.textures_delta.clear();

    assert!(!app.config.source_mode, "拖入 md 后应回到即时渲染模式");
    assert_eq!(
        app.tabs.len(),
        tabs_before + 1,
        "拖入的 md 应作为新标签打开"
    );
    assert!(!app.home, "拖入文件后应离开主界面");
    let _ = std::fs::remove_file(&path);
}

/// 主界面只留新建/打开、搜索和最近文档；工具条、导航项与模板区都不渲染。
#[test]
fn home_view_only_has_actions_search_and_recent_table() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.config.recent = vec![format!("{}/Cargo.toml", env!("CARGO_MANIFEST_DIR"))];
    let mut frame = eframe::Frame::_new_kittest();
    let has_in = |shapes: &[egui::epaint::ClippedShape], text: &str| {
        shapes.iter().any(|cs| {
            matches!(
                &cs.shape,
                egui::Shape::Text(t)
                    if t.galley.text() == text && t.pos.y > TITLEBAR_HEIGHT
            )
        })
    };
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for text in [
        "新建",
        "打开",
        // 顶栏左侧品牌：WPS 位置换成 Markd。
        "Markd",
        "搜索文件、模板…",
        "最近文档",
        "隐藏最近",
        "清空最近",
        "文件名字",
        "文件类型",
        "文件位置",
        "文件创建者",
        "最近编辑时间",
        "本地文件",
        "☆",
        "＋ 标签",
        "Cargo.toml",
        // 侧栏功能栏：保留原有分组并补上参考图里的导航项。
        "工作空间",
        "云文件",
        "团队空间",
        "常用",
        "最近",
        "星标",
        "共享",
        "位置",
        "云盘",
        "我的云文档",
        "知识库",
        "我的设备",
        "标签",
        "红色",
        "橙色",
        "黄色",
        "绿色",
    ] {
        assert!(has_in(&shapes, text), "主界面应渲染「{text}」");
    }
    // 分组增多后底部条目可能需要滚动才能露出。
    let mut shapes = shapes;
    for _ in 0..12 {
        let (next, _) = run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![
                egui::Event::PointerMoved(egui::pos2(80.0, 420.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -300.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Default::default(),
                },
            ],
        );
        shapes = next;
    }
    for text in ["蓝色", "灰色", "本地", "桌面", "回收站", "文稿"] {
        assert!(
            has_in(&shapes, text),
            "滚动后应渲染当前视口外的导航项或默认标签「{text}」"
        );
    }
    for text in ["个人中心", "选项"] {
        assert!(!has_in(&shapes, text), "侧栏底部不应再显示「{text}」");
    }
    for text in ["开始", "推荐", "空白文档", "插入"] {
        assert!(!has_in(&shapes, text), "主界面不应渲染「{text}」");
    }
}

/// 标签页标题行右侧的加号：点击打开「新建标签」小弹窗，创建后标签保留在「所有标签」与侧栏。
#[test]
fn home_tags_plus_opens_new_tag_dialog_and_saves_tag() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home_nav = 9; // 标签
    let mut frame = eframe::Frame::_new_kittest();
    let text_pos = |shapes: &[egui::epaint::ClippedShape], text: &str| {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == text && t.pos.y > TITLEBAR_HEIGHT => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let plus = text_pos(&shapes, "＋").expect("标签页标题行应有新建标签加号");
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(plus, true)],
    );
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(plus, false)],
    );
    assert!(app.new_tag_dialog, "点击加号应打开新建标签弹窗");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(text_pos(&shapes, "新建标签").is_some());
    app.new_tag_input = "工作".to_string();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let create = text_pos(&shapes, "创建").expect("弹窗应有创建按钮");
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(create, true)],
    );
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(create, false)],
    );
    assert!(
        app.config.custom_tags.iter().any(|t| t == "工作"),
        "创建后应保存到自定义标签"
    );
    assert!(!app.new_tag_dialog, "创建后弹窗应关闭");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(text_pos(&shapes, "工作").is_some(), "新建的标签应显示在标签列表");
}

/// 点击顶栏通知按钮后，右侧消息抽屉滑出；点抽屉里的关闭按钮再收回。
#[test]
fn home_notification_opens_message_drawer() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let has_msg = |shapes: &[egui::epaint::ClippedShape]| {
        shapes.iter().any(|cs| {
            matches!(
                &cs.shape,
                egui::Shape::Text(t)
                    if t.galley.text() == "消息" && t.pos.y > TITLEBAR_HEIGHT
            )
        })
    };
    assert!(!has_msg(&shapes), "抽屉未打开时不应渲染「消息」面板");

    app.message_drawer_open = true;
    let mut shapes = shapes;
    for _ in 0..30 {
        let (s, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert!(has_msg(&shapes), "打开后应滑出「消息」抽屉");

    let close = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "×" && t.pos.y > TITLEBAR_HEIGHT => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("抽屉标题栏应有 × 关闭按钮");
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: close,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        }],
    );
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: close,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    assert!(!app.message_drawer_open, "点 × 应关闭消息抽屉");
    let mut shapes = shapes;
    for _ in 0..30 {
        let (s, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    assert!(!has_msg(&shapes), "关闭后抽屉应滑回隐藏");
}

/// 主界面隐藏底部状态栏；新建标签页（打开文档）后才显示。
#[test]
fn statusbar_is_hidden_on_home_and_shown_after_new_tab() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let has = |shapes: &[egui::epaint::ClippedShape], text: &str| {
        shapes.iter().any(|cs| {
            matches!(
                &cs.shape,
                egui::Shape::Text(t)
                    if t.galley.text() == text && t.pos.y > TITLEBAR_HEIGHT
            )
        })
    };
    for text in ["源码", "专注", "打字机"] {
        assert!(!has(&shapes, text), "主界面不应显示底部状态栏「{text}」");
    }
    app.new_document();
    assert!(!app.home);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let bottom_pos = |shapes: &[egui::epaint::ClippedShape], text: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == text && t.pos.y > 700.0 => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    for (i, text) in ["源码", "专注", "打字机"].iter().enumerate() {
        let p = bottom_pos(&shapes, text)
            .unwrap_or_else(|| panic!("新建标签页后应显示底部状态栏「{text}」"));
        assert!(p.x < 260.0, "「{text}」应挪到状态栏左侧，实际 x={:.1}", p.x);
        if i > 0 {
            let prev = bottom_pos(&shapes, ["源码", "专注", "打字机"][i - 1]).unwrap();
            assert!(p.x > prev.x, "左侧模式按钮应依次从左到右排列");
        }
    }
    for text in ["文件", "大纲"] {
        assert!(
            bottom_pos(&shapes, text).is_none(),
            "状态栏不应再显示「{text}」入口"
        );
    }
}

/// 侧栏占位导航：点「云文件」只把高亮挪过去，不离开主界面、不打开任何文档。
/// 后续接上真实业务时，这条测试应改成断言对应页面/动作。
#[test]
fn home_nav_click_only_moves_highlight() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.home_nav, 0, "默认应高亮第一项「最近」");

    let target = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "云文件" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应渲染「云文件」导航行");

    // egui 的 clicked 在松开帧触发：先按下、再松开。
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        }],
    );
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    assert_eq!(app.home_nav, 4, "点击「云文件」后高亮应挪过去");
    assert!(app.home, "点占位导航不应离开主界面");
}

/// 点击「工作空间」：目录不存在时自动创建；随后右侧显示其中的文件夹和文件，
/// 文件夹可以点击展开。
#[test]
fn home_workspace_click_creates_dir_and_lists_files() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let ws = std::env::temp_dir().join(format!(
        "markd-home-workspace-{}-Markd",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&ws);
    app.config.workspace = Some(ws.to_string_lossy().to_string());

    let click_shapes = |ctx: &egui::Context,
                        app: &mut MarkdApp,
                        frame: &mut eframe::Frame,
                        text: &str,
                        leftmost: bool| {
        let (shapes, _) = run_real_frame_ext(ctx, app, frame, vec![]);
        let mut hits: Vec<egui::Pos2> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == text && t.pos.y > TITLEBAR_HEIGHT => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .collect();
        assert!(!hits.is_empty(), "应渲染「{text}」");
        hits.sort_by(|a, b| a.x.total_cmp(&b.x));
        let pos = if leftmost { hits[0] } else { *hits.last().unwrap() };
        for pressed in [true, false] {
            run_real_frame_ext(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            );
        }
    };

    // 首次点击：目录缺失 → 自动创建。
    click_shapes(&ctx, &mut app, &mut frame, "工作空间", true);
    assert!(ws.is_dir(), "点击工作空间时应自动创建不存在的目录");

    // 放进文件与子目录后刷新，右侧应列出它们。
    std::fs::write(ws.join("note.md"), "# Note").unwrap();
    std::fs::write(ws.join("pic.png"), b"x").unwrap();
    std::fs::create_dir_all(ws.join("notes")).unwrap();
    std::fs::write(ws.join("notes").join("inside.txt"), "inside").unwrap();
    click_shapes(&ctx, &mut app, &mut frame, "工作空间", true);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let has = |text: &str| {
        shapes.iter().any(|cs| {
            matches!(
                &cs.shape,
                egui::Shape::Text(t) if t.galley.text() == text && t.pos.y > TITLEBAR_HEIGHT
            )
        })
    };
    for text in [
        "工作空间",
        "文件名称",
        "修改日期",
        "文件大小",
        "文件种类",
        "note.md",
        "pic.png",
        "notes",
    ] {
        assert!(has(text), "工作空间右侧应显示「{text}」");
    }
    for text in ["文件夹", "Markdown 文件", "图片"] {
        assert!(has(text), "目录列表应显示文件种类「{text}」");
    }
    assert!(!has("inside.txt"), "未展开的文件夹不应显示子文件");

    // 点击文件夹展开。
    click_shapes(&ctx, &mut app, &mut frame, "notes", false);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(shapes.iter().any(|cs| {
        matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == "inside.txt")
    }), "展开文件夹后应显示子文件");

    let _ = std::fs::remove_dir_all(&ws);
}

/// 点击「共享」时仍显示占位提示；「星标」「标签」已是真实页面，云盘其余项继续占位。
#[test]
fn home_star_and_share_show_placeholder() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let has = |shapes: &[egui::epaint::ClippedShape], text: &str| {
        shapes.iter().any(|cs| {
            matches!(
                &cs.shape,
                egui::Shape::Text(t) if t.galley.text() == text && t.pos.y > TITLEBAR_HEIGHT
            )
        })
    };
    app.home_nav = 2; // 共享
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(has(&shapes, "功能开发中，请稍后"), "共享页应显示占位提示");
    assert!(!has(&shapes, "最近文档"), "占位页不应显示最近文档");
    let doc = format!("{}/Cargo.toml", env!("CARGO_MANIFEST_DIR"));
    app.config.starred = vec![doc.clone()];
    app.config
        .file_tags
        .insert(doc.clone(), vec!["DS".to_string()]);
    for nav in [1usize, 9] {
        app.home_nav = nav;
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let want = if nav == 1 { "星标" } else { "所有标签" };
        assert!(has(&shapes, want), "第 {nav} 项应显示对应页面");
        assert!(has(&shapes, "Cargo.toml"), "星标/标签页应列出已收藏的文件");
        if nav == 9 {
            assert!(has(&shapes, "DS"), "标签页应显示用户添加的标签");
        }
        assert!(!has(&shapes, "最近文档"), "星标/标签页不应显示最近文档");
    }
    for nav in [4usize, 5, 6, 7, 8, 10] {
        // 云文件 / 团队空间 / 云盘分组五项
        app.home_nav = nav;
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        assert!(has(&shapes, "正在开发中，请稍后"), "第 {nav} 项应显示占位提示");
        assert!(!has(&shapes, "最近文档"), "占位页不应显示最近文档");
    }
}

/// 用户报：文章滚到中段后点一下标题栏，视图会跳回开头。
/// 标题栏的空白拖动区只是窗口操作，不该改变文档的滚动位置或编辑区焦点。
#[test]
#[allow(deprecated)] // Id::new 与编辑器实际用的 Id 口径一致
fn titlebar_click_keeps_scroll_and_focus() {
    const WIDTH: f32 = 1280.0;
    let source = (0..30)
        .map(|i| format!("PARA_{i:02} 内容内容"))
        .collect::<Vec<_>>()
        .join("\n\n");

    /// 当前真正画出来的正文块编号范围（只看可见 y），用来抓「视口跳回开头」。
    fn visible_range(shapes: &[egui::epaint::ClippedShape]) -> (String, String) {
        let mut v: Vec<String> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => {
                    let s = t.galley.text().to_string();
                    if s.starts_with("PARA_") {
                        let p = t.pos + t.galley.rect.center().to_vec2();
                        if p.y > TOOLBOX_AREA_TOP && p.y < 800.0 {
                            Some(s)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .collect();
        v.sort();
        v.dedup();
        (
            v.first().cloned().unwrap_or_default(),
            v.last().cloned().unwrap_or_default(),
        )
    }

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new(&source, None);
    // 打开文档后活动块停在 0（还没点进正文），随后只用滚轮浏览到中段。
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    app.editor.last_cursor = 2;
    for _ in 0..5 {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
    }
    // 滚到文档尾部，让首页不可见。
    for _ in 0..8 {
        run_real_frame_stable_ext_with_width(
            &ctx,
            &mut app,
            &mut frame,
            vec![
                egui::Event::PointerMoved(egui::pos2(WIDTH * 0.5, 400.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -300.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Default::default(),
                },
            ],
            WIDTH,
        );
    }
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
    let before = visible_range(&shapes);
    assert!(
        before.0.starts_with("PARA_1"),
        "夹具应先滚到文档尾部，实际 {before:?}"
    );
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::new(("block_edit", 0u64, 0usize))),
        "点击前应让块 0 持有焦点"
    );

    // 标题栏右侧空白 = 拖动区（终端图标在更右的位置），只点一下不拖动。
    let pos = egui::pos2(WIDTH - 60.0, TITLEBAR_HEIGHT * 0.5);
    for ev in [
        vec![egui::Event::PointerMoved(pos)],
        vec![pointer_button(pos, true)],
        vec![pointer_button(pos, false)],
    ] {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, ev, WIDTH);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
    }
    let (after_shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
    assert_eq!(
        visible_range(&after_shapes).1,
        before.1,
        "点标题栏后视口不应跳回文档开头（点击前 {before:?}）"
    );
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::new(("block_edit", 0u64, 0usize))),
        "点标题栏后光标所在块应继续持有焦点"
    );
}

/// 标签页左侧不再画状态小圆点（用户反馈：新建标签页时那颗蓝点多余）。
///
/// 活动/非活动已经由「从页面里长出来的白底页签」+ 文字颜色区分，多一个点只是
/// 重复表达。去掉后文字左移到页签内边距 12pt，不再给圆点让出那 8pt。
#[test]
fn titlebar_tabs_draw_no_status_dot() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.new_document(); // 一个活动、一个非活动，两种颜色都覆盖到
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);

    let dots: Vec<egui::epaint::CircleShape> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Circle(c)
                if c.center.y < TITLEBAR_HEIGHT && (c.radius - 3.0).abs() < 0.5 =>
            {
                Some(*c)
            }
            _ => None,
        })
        .collect();
    assert!(dots.is_empty(), "标签页不该再画状态小圆点，实际 {dots:?}");

    // 活动标签的页签底色（theme.bg）就是它的矩形：图标从 left + 12 开始，
    // 文字紧跟在 16pt 图标和 6pt 间距之后，即 left + 34。
    let chip = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if r.fill == app.theme.bg
                    && (r.rect.width() - TAB_CHIP_WIDTH).abs() < 1.0
                    && r.rect.top() < TITLEBAR_HEIGHT =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("活动标签应有页签底色");
    // 活动标签的文字（落在该页签矩形内的那一条）：左缘应贴到 left + 34。
    let text = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.pos.y < TITLEBAR_HEIGHT
                    && t.galley.text().starts_with("新建标签页")
                    && t.pos.x > chip.left()
                    && t.pos.x < chip.right() =>
            {
                Some(t.pos)
            }
            _ => None,
        })
        .expect("活动标签应有文字");
    assert!(
        (text.x - (chip.left() + 34.0)).abs() < 1.5,
        "标签文字应从页签左缘 34pt 开始（12 + 16 图标 + 6 间距）：文字 x={} 页签 left={}",
        text.x,
        chip.left()
    );
}


/// 标题栏右上角终端按钮悬停时，盒子底色应变成 #E9E9E9。
#[test]
fn terminal_titlebar_button_hover_bg_is_e9e9e9() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let p = egui::pos2(1280.0 - 8.0 - 11.0, TITLEBAR_HEIGHT * 0.5);
    run_real_frame(&ctx, &mut app, &mut frame, vec![egui::Event::PointerMoved(p)]);
    let (shapes, _) =
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![egui::Event::PointerMoved(p)]);
    let want = egui::Color32::from_rgb(0xE9, 0xE9, 0xE9);
    assert!(
        shapes.iter().any(|cs| matches!(&cs.shape,
            egui::Shape::Rect(r) if r.fill == want
                && r.rect.width() >= 20.0
                && r.rect.height() >= 16.0
                && r.rect.top() < TITLEBAR_HEIGHT)),
        "终端按钮悬停底色应为 #E9E9E9"
    );
}


/// 文章大纲侧栏容器应有圆角与圆角描边，而不是直角矩形。
#[test]
fn outline_sidebar_card_has_rounded_corners() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("# 一章\n## 小节", None);
    app.outline = app.doc.outline();
    app.config.show_sidebar = true;
    app.config.show_outline = true;
    app.side_tab = SideTab::Outline;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn find_card(shape: &egui::Shape) -> bool {
        match shape {
            egui::Shape::Rect(r) => {
                r.rect.width() > 240.0
                    && r.rect.height() > 500.0
                    && r.rect.top() < 400.0
                    && r.corner_radius.nw >= 8
                    && r.corner_radius.ne >= 8
                    && r.corner_radius.sw >= 8
                    && r.corner_radius.se >= 8
            }
            egui::Shape::Vec(v) => v.iter().any(find_card),
            _ => false,
        }
    }
    assert!(
        shapes.iter().any(|cs| find_card(&cs.shape)),
        "大纲面板应是四角带 8pt 圆角的卡片（不得为直角）"
    );
}


/// 主编辑区容器四角应为 8pt 圆角卡片，与左侧大纲/文件侧栏保持同一套圆角语言。
#[test]
fn main_editor_card_has_rounded_corners() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("# 标题\n正文", None);
    app.outline = app.doc.outline();
    app.config.show_sidebar = false;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn find_editor_card(shape: &egui::Shape) -> bool {
        match shape {
            egui::Shape::Rect(r) => {
                r.rect.width() > 500.0
                    && r.rect.height() > 500.0
                    && r.rect.top() < 400.0
                    && r.corner_radius.nw >= 8
                    && r.corner_radius.ne >= 8
                    && r.corner_radius.sw >= 8
                    && r.corner_radius.se >= 8
            }
            egui::Shape::Vec(v) => v.iter().any(find_editor_card),
            _ => false,
        }
    }
    assert!(
        shapes.iter().any(|cs| find_editor_card(&cs.shape)),
        "主编辑区应是四角带 8pt 圆角的卡片（不得为直角）"
    );
}


/// 右侧 AI 助手侧栏也应是 8pt 圆角卡片，而不是直角面板。
#[test]
fn ai_panel_card_has_rounded_corners() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.ai_panel_open = true;
    app.ai_focus = false;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn find_ai_card(shape: &egui::Shape) -> bool {
        match shape {
            egui::Shape::Rect(r) => {
                r.rect.width() > 220.0
                    && r.rect.width() < 500.0
                    && r.rect.height() > 500.0
                    && r.rect.top() < 400.0
                    && r.rect.left() > 600.0
                    && r.corner_radius.nw >= 8
                    && r.corner_radius.ne >= 8
                    && r.corner_radius.sw >= 8
                    && r.corner_radius.se >= 8
            }
            egui::Shape::Vec(v) => v.iter().any(find_ai_card),
            _ => false,
        }
    }
    assert!(
        shapes.iter().any(|cs| find_ai_card(&cs.shape)),
        "AI 助手侧栏应是四角带 8pt 圆角的卡片（不得为直角）"
    );
}


/// 工具条应是圆角卡片，且下缘与主编辑区上缘共用同一条线（无垂直缝隙）。
#[test]
fn toolbar_card_is_rounded_and_shares_edge_with_editor() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("# 标题\n正文", None);
    app.outline = app.doc.outline();
    app.config.show_sidebar = false;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn collect_cards(shape: &egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
        match shape {
            egui::Shape::Rect(r) => out.push(r.clone()),
            egui::Shape::Vec(v) => {
                for s in v {
                    collect_cards(s, out);
                }
            }
            _ => {}
        }
    }
    let mut rects = Vec::new();
    for cs in &shapes {
        collect_cards(&cs.shape, &mut rects);
    }
    let rounded = |r: &egui::epaint::RectShape| {
        r.corner_radius.nw >= 8
            && r.corner_radius.ne >= 8
            && r.corner_radius.sw >= 8
            && r.corner_radius.se >= 8
    };
    let toolbar = rects
        .iter()
        .find(|r| r.rect.width() > 1000.0 && (90.0..=105.0).contains(&r.rect.height()))
        .expect("应画出全宽工具条卡片");
    assert!(rounded(toolbar), "工具条四角应为圆角");
    let editor = rects
        .iter()
        .find(|r| r.rect.width() > 500.0 && r.rect.height() > 400.0 && r.rect.top() > 100.0)
        .expect("应画出主编辑区卡片");
    assert!(rounded(editor), "主编辑区四角应为圆角");
    // 主编辑区卡片上缘比工具条下缘高 1pt，两张卡的 1pt 描边正好落在同一条带上，
    // 共用边线只有一条 1pt 细线，而不是两条描边并排的 2pt 粗线。
    assert!(
        (toolbar.rect.bottom() - editor.rect.top() - 1.0).abs() < 0.01,
        "编辑区上缘描边应与工具条下缘描边完全重叠（高 1pt）：toolbar.bottom={} editor.top={}",
        toolbar.rect.bottom(),
        editor.rect.top()
    );
}


/// 主编辑区卡片下缘应与底部状态栏上缘共用一条线，不出现两条平行线。
#[test]
fn editor_card_shares_bottom_line_with_statusbar() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("# 标题\n正文", None);
    app.outline = app.doc.outline();
    app.config.show_sidebar = false;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn collect_rects(shape: &egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
        match shape {
            egui::Shape::Rect(r) => out.push(r.clone()),
            egui::Shape::Vec(v) => {
                for s in v {
                    collect_rects(s, out);
                }
            }
            _ => {}
        }
    }
    let mut rects = Vec::new();
    for cs in &shapes {
        collect_rects(&cs.shape, &mut rects);
    }
    let editor = rects
        .iter()
        .find(|r| {
            r.rect.width() > 500.0
                && r.rect.height() > 400.0
                && r.stroke.width > 0.5
                && r.corner_radius.nw >= 8
        })
        .expect("应画出主编辑区圆角卡片");
    let status_top = rects
        .iter()
        .filter(|r| r.rect.width() > 1000.0 && r.rect.top() > 700.0 && r.rect.height() < 60.0)
        .map(|r| r.rect.top())
        .fold(f32::INFINITY, f32::min);
    assert!(
        (editor.rect.bottom() - status_top).abs() < 0.01,
        "编辑区下缘应贴住状态栏上缘：editor.bottom={} statusbar.top={status_top}",
        editor.rect.bottom()
    );
}


/// 左侧大纲卡片与主编辑区卡片之间的横向间距应收窄为 4pt（原 8pt）。
#[test]
fn sidebar_and_editor_gap_is_compact() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("# 一章\n## 小节", None);
    app.outline = app.doc.outline();
    app.config.show_sidebar = true;
    app.config.show_outline = true;
    app.side_tab = SideTab::Outline;
    app.config.show_toolbar = true;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn collect_rects(shape: &egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
        match shape {
            egui::Shape::Rect(r) => out.push(r.clone()),
            egui::Shape::Vec(v) => {
                for s in v {
                    collect_rects(s, out);
                }
            }
            _ => {}
        }
    }
    let mut rects = Vec::new();
    for cs in &shapes {
        collect_rects(&cs.shape, &mut rects);
    }
    let cards: Vec<_> = rects
        .iter()
        .filter(|r| {
            r.stroke.width > 0.5
                && r.rect.height() > 400.0
                && r.rect.top() > 100.0
                && r.corner_radius.nw >= 8
        })
        .collect();
    let sidebar = cards
        .iter()
        .find(|r| r.rect.left() < 20.0 && r.rect.width() < 500.0)
        .expect("应画出左侧大纲卡片");
    let editor = cards
        .iter()
        .find(|r| r.rect.width() > 500.0)
        .expect("应画出主编辑区卡片");
    let gap = editor.rect.left() - sidebar.rect.right();
    assert!(
        (1.0..=3.0).contains(&gap),
        "大纲与主编辑区卡片间距应进一步收窄到约 2pt，实际 {gap}"
    );
    assert!(
        sidebar.rect.left().abs() < 0.5,
        "大纲卡片左侧边线应与窗口左侧边框重合，实际 left={}",
        sidebar.rect.left()
    );
}

/// 主界面左侧导航项的背景盒子右侧要给悬浮滚动条留出空隙，不能与滚动轮贴在一起。
#[test]
fn home_nav_row_keeps_gap_from_floating_scrollbar() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = true;
    app.home_nav = 1; // 「星标」：选中态会画出圆角背景盒子
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn rects(shape: &egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
        match shape {
            egui::Shape::Rect(r) => out.push(r.clone()),
            egui::Shape::Vec(v) => {
                for s in v {
                    rects(s, out);
                }
            }
            _ => {}
        }
    }
    let mut all = Vec::new();
    for cs in &shapes {
        rects(&cs.shape, &mut all);
    }
    let star_label = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "星标" && t.pos.y > TITLEBAR_HEIGHT => {
                Some(t.pos)
            }
            _ => None,
        })
        .expect("左侧导航应有「星标」项");
    let row = all
        .iter()
        .find(|r| {
            r.stroke.width == 0.0
                && r.corner_radius.nw == 6
                && (r.rect.height() - 30.0).abs() < 0.5
                && r.rect.left() < star_label.x
                && r.rect.right() > star_label.x
                && (r.rect.top()..=r.rect.bottom()).contains(&star_label.y)
        })
        .expect("选中的导航项应画出圆角背景盒子");
    let card = all
        .iter()
        .find(|r| {
            r.stroke.width > 0.5
                && r.corner_radius.nw == 8
                && r.rect.left() < 30.0
                && r.rect.width() < 500.0
                && r.rect.height() > 200.0
        })
        .expect("主界面左侧应有圆角卡片边框");
    let pad = markd_platform::display::cm_to_pt_for_window(&ctx, 0.5);
    let gap = card.rect.right() - pad - row.rect.right();
    assert!(
        (9.0..=14.0).contains(&gap),
        "导航背景盒子右缘与滚动条之间应留约 12pt 空隙，实际 {gap:.2}"
    );
}


/// 主编辑区右下角有「回到顶部」悬浮按钮；点击后请求回到第一行，且不把点击穿透成正文落点。
#[test]
fn editor_back_to_top_button_sits_bottom_right_and_scrolls_home() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut src = String::new();
    for i in 0..400 {
        src.push_str(&format!("- 条目 {i}：用于验证回到顶部按钮的正文内容。\n"));
    }
    app.doc = Document::new(&src, None);
    app.outline = app.doc.outline();
    let mut frame = eframe::Frame::_new_kittest();
    // Area 第一帧只做尺寸测量，第二帧才真正绘制按钮。
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn collect(shape: &egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
        match shape {
            egui::Shape::Rect(r) => out.push(r.clone()),
            egui::Shape::Vec(v) => {
                for s in v {
                    collect(s, out);
                }
            }
            _ => {}
        }
    }
    let mut rects = Vec::new();
    for cs in &shapes {
        collect(&cs.shape, &mut rects);
    }
    let button = rects
        .iter()
        .find(|r| {
            r.stroke.width > 0.5
                && r.corner_radius.nw == 10
                && (r.rect.width() - super::super::paint::BACK_TO_TOP_SIZE).abs() < 0.5
                && (r.rect.height() - super::super::paint::BACK_TO_TOP_SIZE).abs() < 0.5
        })
        .expect("编辑区右下角应画出回到顶部按钮");
    assert!(
        button.rect.right() > 1200.0 && button.rect.bottom() > 700.0,
        "按钮应在主编辑区右下角，实际 {:?}",
        button.rect
    );
    // 先把文档滚到中后段（指针放在正文中间滚轮）。
    let (shapes, _) = run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(egui::pos2(600.0, 400.0))],
    );
    let mut shapes = shapes;
    for _ in 0..8 {
        let (next, _) = run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![
                egui::Event::PointerMoved(egui::pos2(600.0, 400.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -600.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Default::default(),
                },
            ],
        );
        shapes = next;
    }
    assert!(
        app.editor.scroll_offset > 100.0,
        "前提：先滚到文档中后段，实际 {}",
        app.editor.scroll_offset
    );
    let _ = shapes;
    let center = button.rect.center();
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(center)],
    );
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(center, true)],
    );
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(center, false)],
    );
    assert!(app.editor.scroll_to_top_req, "点击按钮应发起回到顶部请求");
    assert_eq!(
        app.editor.active, 0,
        "点击悬浮按钮不应穿透到正文里改变活动块"
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        app.editor.scroll_offset.abs() < 1.0,
        "下一帧滚动偏移应归零，实际 {}",
        app.editor.scroll_offset
    );
    assert!(
        shapes.iter().any(|cs| matches!(
            &cs.shape,
            egui::Shape::Text(t) if t.galley.text().contains("条目 0") && t.pos.y > TITLEBAR_HEIGHT
        )),
        "回到顶部后应重新显示第一行"
    );
}
