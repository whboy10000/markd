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
        egui::Shape::Text(t)
            if t.galley.text().starts_with("1-如何") && t.pos.y < TITLEBAR_HEIGHT =>
        {
            Some(t.galley.text().to_string())
        }
        _ => None,
    });
    assert_eq!(
        title.as_deref(),
        Some(long),
        "标签应保留完整标题并靠裁剪/渐变收尾，不加省略号"
    );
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
    assert!(step < TAB_CHIP_WIDTH, "标签应比固定宽度更窄，实测 {step}");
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
    app.config.show_sidebar = true; // 上次会话残留的文件目录侧栏也必须收起。
    app.side_tab = SideTab::Files;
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
    assert!(
        !app.config.show_sidebar,
        "拖入 md 后应彻底收起左侧文件目录侧栏"
    );
    assert_eq!(
        app.tabs.len(),
        tabs_before + 1,
        "拖入的 md 应作为新标签打开"
    );
    assert!(!app.home, "拖入文件后应离开主界面");
    let _ = std::fs::remove_file(&path);
}

/// 通过 `open_file` 打开非 .md/.markdown 文件：不打开、不新开标签，给出统一提示。
#[test]
fn opening_non_markdown_file_is_rejected_with_tip() {
    let path = std::env::temp_dir().join(format!("markd-open-txt-{}.txt", std::process::id()));
    std::fs::write(&path, "plain text").expect("临时文件应可写");
    let mut app = test_app();
    app.home = false;
    let tabs_before = app.tabs.len();
    let doc_before = app.doc.source();
    app.open_file(path.clone());
    assert_eq!(
        app.tabs.len(),
        tabs_before,
        "不应为非 Markdown 文件新开标签"
    );
    assert_eq!(app.doc.source(), doc_before, "当前文档不应被替换");
    assert!(
        app.status.contains("仅支持 .md 和 .markdown"),
        "状态栏应给出提示：{}",
        app.status
    );
    assert!(
        app.pending_notice
            .as_deref()
            .is_some_and(|m| m.contains("仅支持 .md 和 .markdown")),
        "应排队轻提示浮层"
    );

    // 下一帧把排队提示转成 toast 浮层。
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.toast.is_some(), "应弹出轻提示");
    let _ = std::fs::remove_file(&path);
}

/// `.markdown` 扩展名与 `.md` 一样允许打开。
#[test]
fn opening_markdown_extension_file_is_allowed() {
    let path = std::env::temp_dir().join(format!(
        "markd-open-markdown-{}.markdown",
        std::process::id()
    ));
    std::fs::write(&path, "# 标题\n\n正文").expect("临时文件应可写");
    let mut app = test_app();
    app.home = true;
    app.open_file(path.clone());
    assert!(!app.home, "打开 .markdown 应进入编辑视图");
    assert!(app.status.is_empty() || !app.status.contains("仅支持"));
    assert!(
        app.tabs
            .iter()
            .any(|t| t.path.as_deref() == Some(path.as_path()))
    );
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
    let center_in = |shapes: &[egui::epaint::ClippedShape], text: &str| -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == text && t.pos.y > TITLEBAR_HEIGHT => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("侧栏应渲染「{text}」"))
    };
    let click_sidebar_text =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            let _ = run_real_frame_ext(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            let _ = run_real_frame_ext(ctx, app, frame, vec![pointer_button(p, true)]);
            let _ = run_real_frame_ext(ctx, app, frame, vec![pointer_button(p, false)]);
            run_real_frame_ext(ctx, app, frame, vec![]).0
        };
    let scroll_sidebar = |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame| {
        let mut shapes = Vec::new();
        for _ in 0..12 {
            let (next, _) = run_real_frame_ext(
                ctx,
                app,
                frame,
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
        shapes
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
        "团队空间",
        "常用",
        "最近",
        "星标",
        "共享",
        // 折叠分组头：位置/云盘默认展开，本地折叠（在导航滚动区底部，滚动后可看到）。
        "位置",
        "云盘",
    ] {
        assert!(has_in(&shapes, text), "主界面应渲染「{text}」");
    }
    // 底部汇总提示栏已移除：最近页不再显示数量汇总和操作提示。
    assert!(
        !shapes.iter().any(|cs| matches!(
            &cs.shape,
            egui::Shape::Text(t)
                if t.galley.text().contains("篇 · 星标")
                    || t.galley.text() == "点文件名打开 · ☆ 收藏 · ＋ 标签 归档"
        )),
        "主界面底部不应再显示汇总提示栏"
    );
    // 默认状态对齐 sidebar.html：位置/云盘展开，本地折叠；标签与云文件子项默认收起。
    for text in ["云文件", "知识群", "我的设备", "标签", "回收站"] {
        assert!(has_in(&shapes, text), "默认展开的云盘分组应渲染「{text}」");
    }
    for text in [
        "Markd 云盘",
        "云服务器",
        "光压网盘",
        "桌面",
        "文稿",
        "红色",
        "橙色",
    ] {
        assert!(
            !has_in(&shapes, text),
            "默认收起的分组/标签子项「{text}」不应渲染"
        );
    }

    // 点「云盘」分组头折叠：子项隐藏，其它分组保持不变。
    let p = center_in(&shapes, "云盘");
    click_sidebar_text(&ctx, &mut app, &mut frame, p);
    assert_eq!(
        app.home_nav_groups,
        [true, false, false],
        "点击「云盘」分组头应折叠云盘分组"
    );
    let shapes = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]).0;
    for text in ["云文件", "知识群", "我的设备", "标签", "回收站"] {
        assert!(!has_in(&shapes, text), "折叠云盘后不应渲染「{text}」");
    }

    // 再点「云盘」重新展开，滚动检查后续导航项与本地分组。
    let p = center_in(&shapes, "云盘");
    click_sidebar_text(&ctx, &mut app, &mut frame, p);
    assert_eq!(app.home_nav_groups, [true, true, false]);
    let shapes = scroll_sidebar(&ctx, &mut app, &mut frame);
    for text in ["云文件", "知识群", "我的设备", "标签", "回收站", "本地"] {
        assert!(has_in(&shapes, text), "展开后应渲染导航项「{text}」");
    }

    // 点「标签」展开二级标签列表：默认彩色标签出现。
    let p = center_in(&shapes, "标签");
    click_sidebar_text(&ctx, &mut app, &mut frame, p);
    assert!(app.home_tags_expanded, "点击「标签」应展开默认标签列表");
    let shapes = scroll_sidebar(&ctx, &mut app, &mut frame);
    for text in ["红色", "橙色", "黄色", "绿色", "蓝色", "灰色"] {
        assert!(has_in(&shapes, text), "展开标签后应渲染默认标签「{text}」");
    }

    // 点「本地」分组头展开：桌面/文稿出现。
    let p = center_in(&shapes, "本地");
    click_sidebar_text(&ctx, &mut app, &mut frame, p);
    assert_eq!(
        app.home_nav_groups,
        [true, true, true],
        "点击「本地」分组头应展开本地分组"
    );
    let shapes = scroll_sidebar(&ctx, &mut app, &mut frame);
    for text in ["桌面", "文稿"] {
        assert!(has_in(&shapes, text), "展开本地后应渲染「{text}」");
    }
    for text in ["个人中心", "选项"] {
        assert!(!has_in(&shapes, text), "侧栏底部不应再显示「{text}」");
    }
    for text in ["开始", "推荐", "空白文档", "插入"] {
        assert!(!has_in(&shapes, text), "主界面不应渲染「{text}」");
    }
}

/// 文件行悬停时整行铺 #F5F5F5 圆角底色；最近与星标页共用同一套行样式。
#[test]
fn home_file_row_hover_bg_is_f5f5f5() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let doc = format!("{}/Cargo.toml", env!("CARGO_MANIFEST_DIR"));
    app.config.recent = vec![doc.clone()];
    app.config.starred = vec![doc];
    let mut frame = eframe::Frame::_new_kittest();
    let want = egui::Color32::from_rgb(245, 245, 245);
    for nav in [0usize, 1] {
        app.home_nav = nav;
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let pos = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == "Cargo.toml" && t.pos.y > TITLEBAR_HEIGHT =>
                {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .expect("文件行应显示文件名");
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(pos)],
        );
        let (shapes, _) = run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(pos)],
        );
        assert!(
            shapes.iter().any(|cs| matches!(
                &cs.shape,
                egui::Shape::Rect(r)
                    if r.fill == want
                        && r.rect.contains(pos)
                        && r.rect.width() >= 500.0
                        && r.rect.height() >= 28.0
            )),
            "第 {nav} 页文件行悬停时应铺 #F5F5F5 整行底色"
        );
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
    run_real_frame_ext(&ctx, &mut app, &mut frame, vec![pointer_button(plus, true)]);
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
    assert!(
        text_pos(&shapes, "工作").is_some(),
        "新建的标签应显示在标签列表"
    );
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

/// 底部状态栏把字数 / 字符数 / 行数收成一个「统计」按钮；点击后在上方滑出小窗显示三项。
#[test]
fn statusbar_stats_is_one_button_with_upward_popup() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("第一段有若干文字\n\n第二段也有文字", None);
    app.stats_cache = app.doc.stats();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    let bottom_text = |shapes: &[egui::epaint::ClippedShape], text: &str| -> Option<egui::Pos2> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == text && t.pos.y > 700.0 => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .last()
    };
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let btn = bottom_text(&shapes, "统计").expect("状态栏应显示「统计」按钮");
    for hidden in ["字数", "字符数", "行数"] {
        assert!(
            bottom_text(&shapes, hidden).is_none(),
            "未点击时状态栏不应直接摊开「{hidden}」"
        );
    }
    assert!(
        !shapes.iter().any(|cs| matches!(
            &cs.shape,
            egui::Shape::Text(t) if t.galley.text().contains("字 ·")
        )),
        "旧的三项拼接统计不应再直接显示在状态栏"
    );

    click_at(&ctx, &mut app, &mut frame, btn);
    for _ in 0..24 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.status_stats.open, "点击「统计」按钮应打开上弹小窗");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let expected = [
        ("字数", status_stats::fmt_stat_num(app.stats_cache.words)),
        ("字符数", status_stats::fmt_stat_num(app.stats_cache.chars)),
        ("行数", status_stats::fmt_stat_num(app.stats_cache.lines)),
    ];
    for (label, value) in expected {
        let label_pos =
            bottom_text(&shapes, label).unwrap_or_else(|| panic!("统计小窗应显示「{label}」"));
        assert!(
            label_pos.y < btn.y,
            "统计小窗应出现在按钮上方：label.y={:.1}, button.y={:.1}",
            label_pos.y,
            btn.y
        );
        assert!(
            shapes.iter().any(|cs| matches!(
                &cs.shape,
                egui::Shape::Text(t) if t.galley.text() == value.as_str()
            )),
            "统计小窗应显示数值「{value}」"
        );
    }

    click_at(&ctx, &mut app, &mut frame, btn);
    assert!(!app.status_stats.open, "再次点击「统计」按钮应收起小窗");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for hidden in ["字数", "字符数", "行数"] {
        assert!(
            bottom_text(&shapes, hidden).is_none(),
            "收起后不应再显示「{hidden}」"
        );
    }
}

/// 状态栏最右用消息通知铃铛取代文件编码：点击后在按钮上方弹出最近消息，
/// 新消息带未读红点，打开即已读，清空后显示空状态，Esc 关闭。
#[test]
fn statusbar_bell_replaces_encoding_and_opens_recent_messages() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("正文", None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        !shapes.iter().any(|cs| matches!(
            &cs.shape,
            egui::Shape::Text(t)
                if t.pos.y > 700.0
                    && (t.galley.text() == "UTF-8" || t.galley.text() == "UTF-8 BOM")
        )),
        "底部状态栏不应再显示文件编码文字"
    );
    let bell = ctx
        .read_response(egui::Id::unique(crate::app::status_notify::BUTTON_ID))
        .expect("状态栏最右应有消息通知铃铛按钮")
        .rect;
    assert!(bell.center().y > 700.0, "铃铛应位于底部状态栏内");

    // 应用内通知（如后续的版本更新消息）都走 notify 记录到最近消息。
    app.notify(&ctx, "发现新版本 2026.12.30".to_string());
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.status_notify.unread(), 1, "新消息应累计未读数");
    assert!(!app.status_notify.open, "未点击前弹窗不应打开");

    click_at(&ctx, &mut app, &mut frame, bell.center());
    for _ in 0..12 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.status_notify.open, "点击铃铛应打开最近消息弹窗");
    assert_eq!(app.status_notify.unread(), 0, "打开弹窗应清空未读数");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let popup_pos = |text: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == text => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y < bell.top() - 8.0).then_some(p)
            }
            _ => None,
        })
    };
    assert!(popup_pos("消息").is_some(), "弹窗应有「消息」标题");
    assert!(popup_pos("1 条").is_some(), "弹窗应显示消息条数");
    assert!(
        popup_pos("发现新版本 2026.12.30").is_some(),
        "弹窗应显示最近一条消息，实际弹出文字={:?}",
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.pos.y < bell.top() - 8.0 => {
                    Some(t.galley.text().to_owned())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    );

    // 清空后弹窗保持打开并显示空状态。
    let clear = popup_pos("清空").expect("弹窗应有「清空」按钮");
    click_at(&ctx, &mut app, &mut frame, clear);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        shapes.iter().any(|cs| matches!(
            &cs.shape,
            egui::Shape::Text(t) if t.galley.text() == "暂无消息"
        )),
        "清空后应显示空状态"
    );

    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    assert!(!app.status_notify.open, "Esc 应关闭消息弹窗");
}

/// 侧栏导航：点「云文件」只把高亮挪过去，不离开主界面、不打开任何文档。
#[test]
fn home_nav_click_only_moves_highlight() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    // 「云文件」现在位于默认折叠的「云盘」分组内，先展开再找这一行。
    app.home_nav_groups[1] = true;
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
    assert_eq!(
        app.home_nav,
        crate::app::home::HOME_NAV_CLOUD,
        "点击「云文件」后高亮应挪过去"
    );
    assert!(app.home, "点占位导航不应离开主界面");
}

/// 主界面「位置」分组里的 MarkdAI 按钮：点击打开 MarkdAI 内置标签页（同一时刻只一个），
/// 再次点击复用已有标签；与文档标签来回切换互不影响，关闭后正常回落。
#[test]
fn home_markd_ai_entry_opens_builtin_tab() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let find_text = |shapes: &[egui::epaint::ClippedShape], text: &str| {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == text => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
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

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let entry = find_text(&shapes, "MarkdAI").expect("「位置」分组下应有 MarkdAI 按钮");
    click(&ctx, &mut app, &mut frame, entry);
    assert!(!app.home, "点击 MarkdAI 后应离开主界面进入标签页");
    assert!(app.markd_ai_page_active(), "前台应是 MarkdAI 页面");
    assert_eq!(app.tabs.len(), 1, "应新开一个 MarkdAI 标签页");
    assert_eq!(app.tab_display_label(0), "MarkdAI");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        find_text(&shapes, "Markd 自有智能体").is_some(),
        "MarkdAI 页应渲染自有智能体页面标题"
    );
    assert!(
        find_text(&shapes, "模型配置").is_some(),
        "MarkdAI 页应提供模型配置入口"
    );
    assert!(
        find_text(&shapes, "最近文档").is_none(),
        "MarkdAI 页不应显示首页内容"
    );

    // 回到主界面再点一次：复用同一个 MarkdAI 标签页，不重复新建。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let home_pos = find_text(&shapes, "主界面").expect("标题栏应有主界面按钮");
    click(&ctx, &mut app, &mut frame, home_pos);
    assert!(app.home, "点标题栏「主界面」应回到首页");
    assert_eq!(app.home_nav, 0, "点击 MarkdAI 不应改动首页选中项");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let entry = find_text(&shapes, "MarkdAI").expect("回到首页后仍应有 MarkdAI 按钮");
    click(&ctx, &mut app, &mut frame, entry);
    assert!(app.markd_ai_page_active(), "再次点击应切回 MarkdAI 页面");
    assert_eq!(app.tabs.len(), 1, "重复点击应复用已有 MarkdAI 标签页");

    // 与文档标签来回切换：内置页面不暂存文档状态，切回文档仍正常。
    app.new_document();
    assert_eq!(app.tabs.len(), 2, "新建文档应追加一个文档标签");
    assert!(!app.markd_ai_page_active());
    app.switch_tab(0);
    assert!(
        app.markd_ai_page_active(),
        "切回 MarkdAI 标签应回到 MarkdAI 页"
    );
    app.close_tab_now(0);
    assert!(
        !app.home && !app.markd_ai_page_active(),
        "还有文档标签时关闭 MarkdAI 应回落到文档"
    );
    app.close_tab_now(0);
    assert!(app.home, "关掉最后一个标签后应回到主界面");
}

/// MarkdAI 标签页自身不挂文档：打开后新建 / 保存另一个文档，MarkdAI 读写的目标
/// 必须是最近活动的那个文档标签（而不是标签页里的空占位文档）。
#[test]
fn markd_ai_binds_last_saved_document_for_read_and_insert() {
    use markd_ui_acp::{HostAccess, WriteTarget};

    let mut app = test_app();
    app.new_document();
    let path = std::env::temp_dir().join(format!(
        "markd-ai-target-read-write-{}.md",
        std::process::id()
    ));
    app.doc = Document::new("# 冒泡排序\n\n原始正文", Some(path.clone()));
    app.tabs[app.active].path = Some(path.clone());
    let doc_uid = app.tabs[app.active].uid;

    app.open_markd_ai_tab();
    assert!(app.markd_ai_page_active());
    assert_eq!(app.markd_ai_target_tab_uid(), Some(doc_uid));

    let (uid, mut state, was_active) = app.take_markd_ai_target_state();
    assert_eq!(uid, Some(doc_uid));
    assert!(!was_active, "MarkdAI 活跃时目标文档暂存在它自己的标签页里");
    assert_eq!(state.doc.source(), "# 冒泡排序\n\n原始正文");
    {
        let mut host = acp::MarkdHost {
            doc: &mut state.doc,
            editor: &mut state.editor,
            outline: &mut state.outline,
            stats: &mut state.stats,
            fallback_dir: std::env::temp_dir(),
            workspace_root: std::env::temp_dir(),
            workspace_index: None,
            wrote_current: false,
            backup: None,
        };
        assert!(
            host.current_context_file().is_some(),
            "MarkdAI 应能发现已保存的目标文档"
        );
        let snapshot = host.document_snapshot();
        assert!(snapshot.total_chars > 0, "MarkdAI 应能读到目标文档正文");
        assert_eq!(
            snapshot.outline.first().map(|h| h.title.as_str()),
            Some("冒泡排序")
        );
        host.write_markdown(WriteTarget::Append, "## 插入结果\n\n已插入")
            .expect("目标文档已保存，追加写入应成功");
    }
    app.put_markd_ai_target_state(uid, state, was_active);

    let doc_idx = app.tabs.iter().position(|t| t.uid == doc_uid).unwrap();
    app.switch_tab(doc_idx);
    assert!(
        app.doc.source().contains("## 插入结果"),
        "切回文档标签后应看到 MarkdAI 写入的内容：{}",
        app.doc.source()
    );
    assert_eq!(app.doc.path.as_deref(), Some(path.as_path()));
}

/// 从 MarkdAI 新建并保存新文档再切回 MarkdAI：目标应跟随最近活动的文档标签，
/// 且真实渲染一帧后目标文档的暂存状态必须原样放回（不能被取走丢失）。
#[test]
fn markd_ai_follows_recent_document_and_restores_state_after_frame() {
    let mut app = test_app();
    app.new_document();
    let path_a = std::env::temp_dir().join(format!("markd-ai-target-a-{}.md", std::process::id()));
    app.doc = Document::new("# 文档 A", Some(path_a.clone()));
    app.tabs[app.active].path = Some(path_a);
    let uid_a = app.tabs[app.active].uid;

    app.open_markd_ai_tab();
    assert_eq!(app.markd_ai_target_tab_uid(), Some(uid_a));

    // 在 MarkdAI 页上新建标签页并写入 / 保存文档 B。
    app.new_document();
    let uid_b = app.tabs[app.active].uid;
    assert_ne!(uid_b, uid_a);
    let path_b = std::env::temp_dir().join(format!("markd-ai-target-b-{}.md", std::process::id()));
    app.doc = Document::new("# 冒泡排序\n\n待插入位置", Some(path_b.clone()));
    app.tabs[app.active].path = Some(path_b);

    let ai_idx = app
        .tabs
        .iter()
        .position(|t| t.kind == TabKind::MarkdAi)
        .unwrap();
    app.switch_tab(ai_idx);
    assert!(app.markd_ai_page_active());
    assert_eq!(
        app.markd_ai_target_tab_uid(),
        Some(uid_b),
        "目标应是最近活动的已保存文档 B，而不是更早的 A"
    );

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);

    let b_idx = app.tabs.iter().position(|t| t.uid == uid_b).unwrap();
    let state = app.tabs[b_idx]
        .state
        .as_ref()
        .expect("MarkdAI 页渲染结束后目标文档状态应放回标签页");
    assert_eq!(state.doc.source(), "# 冒泡排序\n\n待插入位置");

    let (uid, state, was_active) = app.take_markd_ai_target_state();
    assert_eq!(uid, Some(uid_b));
    assert!(!was_active);
    assert_eq!(state.doc.source(), "# 冒泡排序\n\n待插入位置");
    app.put_markd_ai_target_state(uid, state, was_active);
}

/// 目标文档恰好是当前活动文档时（离开 MarkdAI 后取消流式写入），取出 / 放回
/// 应完整保留 self.doc / editor / outline / stats。
#[test]
fn markd_ai_target_state_detaches_and_restores_active_document() {
    let mut app = test_app();
    app.new_document();
    let path =
        std::env::temp_dir().join(format!("markd-ai-target-active-{}.md", std::process::id()));
    app.doc = Document::new("# 当前文档\n\n正文", Some(path));
    let uid = app.tabs[app.active].uid;

    let (taken_uid, state, was_active) = app.take_markd_ai_target_state();
    assert_eq!(taken_uid, Some(uid));
    assert!(was_active, "目标就是当前活动文档时应从 self.doc 字段取出");
    assert!(app.doc.source().is_empty(), "取出后活动字段暂时是空占位");
    app.put_markd_ai_target_state(taken_uid, state, was_active);
    assert_eq!(app.doc.source(), "# 当前文档\n\n正文");
}

/// 多文档宿主：按标题 / 文件名 / id 切换目标，写入只落到目标文档；
/// 对已打开文档路径的 fs 读写直接走内存文档。
#[test]
fn markd_ai_host_selects_document_and_writes_only_target() {
    use markd_ui_acp::{HostAccess, WriteTarget};

    let dir = std::env::temp_dir().join(format!("markd-ai-multi-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path_a = dir.join("alpha.md");
    let path_b = dir.join("beta.md");
    let mk = |uid: u64, title: &str, path: &std::path::Path, src: &str| acp::MarkdAiDocument {
        uid,
        title: title.to_string(),
        doc: Document::new(src, Some(path.to_path_buf())),
        editor: crate::editor::EditorState::default(),
        outline: Vec::new(),
        stats: crate::document::Stats::default(),
        last_active: false,
    };
    let mut docs = vec![
        mk(1, "Alpha 笔记", &path_a, "# Alpha\n\nA 正文"),
        mk(2, "Beta 笔记", &path_b, "# Beta\n\nB 正文"),
    ];
    let mut override_uid = None;
    {
        let mut host = acp::MarkdAiHost {
            docs: &mut docs,
            current: Some(0),
            selected_override: &mut override_uid,
            fallback_dir: dir.clone(),
            workspace_root: dir.clone(),
            workspace_index: None,
            wrote_current: false,
            wrote_title: None,
            backup: None,
        };
        assert_eq!(host.open_documents().len(), 2);
        assert_eq!(host.current_document_id(), Some(1));

        let info = host.select_document("beta.md").expect("按文件名应能切到 B");
        assert_eq!(info.id, 2);
        assert_eq!(host.current_document_id(), Some(2));
        assert_eq!(*host.selected_override, Some(2));

        host.write_markdown(WriteTarget::Append, "\n\n## 追加到 B")
            .unwrap();
        let b_source = host.read_file(&path_b).expect("打开文档应走内存读取");
        assert!(b_source.contains("## 追加到 B"), "{b_source}");
        let a_source = host.read_file(&path_a).unwrap();
        assert!(
            !a_source.contains("## 追加到 B"),
            "A 不应被写入：{a_source}"
        );

        // 按 id 切换
        let info = host.select_document("1").expect("按 id 应能切回 A");
        assert_eq!(info.id, 1);
        assert_eq!(*host.selected_override, Some(1));

        // 通过打开文档路径写入：直接更新内存文档
        host.write_file(&path_b, "# Beta 最新\n\n内存更新").unwrap();
        assert_eq!(host.read_file(&path_b).unwrap(), "# Beta 最新\n\n内存更新");
    }
    assert_eq!(docs[0].doc.source(), "# Alpha\n\nA 正文");
    assert_eq!(docs[1].doc.source(), "# Beta 最新\n\n内存更新");
}

/// 发送前按用户指令自动选目标：明确写「写入 beta.md」就切到 beta；
/// 「把 beta 移到 alpha」按目标关键词识别 alpha；同时提到两篇又不指明则报歧义且不改目标。
#[test]
fn markd_ai_host_auto_selects_target_from_prompt_and_rejects_ambiguity() {
    use markd_ui_acp::{HostAccess, WriteTarget};

    let dir = std::env::temp_dir().join(format!("markd-ai-auto-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path_a = dir.join("alpha.md");
    let path_b = dir.join("beta.md");
    let mk = |uid: u64, title: &str, path: &std::path::Path, src: &str| acp::MarkdAiDocument {
        uid,
        title: title.to_string(),
        doc: Document::new(src, Some(path.to_path_buf())),
        editor: crate::editor::EditorState::default(),
        outline: Vec::new(),
        stats: crate::document::Stats::default(),
        last_active: false,
    };
    let mut docs = vec![
        mk(11, "Alpha 笔记", &path_a, "# Alpha"),
        mk(12, "Beta 笔记", &path_b, "# Beta"),
    ];
    let mut override_uid = None;
    {
        let mut host = acp::MarkdAiHost {
            docs: &mut docs,
            current: Some(0),
            selected_override: &mut override_uid,
            fallback_dir: dir.clone(),
            workspace_root: dir.clone(),
            workspace_index: None,
            wrote_current: false,
            wrote_title: None,
            backup: None,
        };
        // 明确写入目标
        let info = host
            .auto_select_document_for_prompt("帮我写个冒泡排序，写入 beta.md")
            .expect("单个明确目标不应报错");
        assert_eq!(info.map(|i| i.id), Some(12));
        assert_eq!(host.current_document_id(), Some(12));
        assert_eq!(*host.selected_override, Some(12));

        // 带目标关键词区分来源与目标：移到 alpha.md
        let info = host
            .auto_select_document_for_prompt("把 beta.md 的内容移到 alpha.md")
            .expect("目标关键词应区分来源与目标");
        assert_eq!(info.map(|i| i.id), Some(11));
        assert_eq!(host.current_document_id(), Some(11));
        assert_eq!(*host.selected_override, Some(11));

        // 同时提到两篇但无目标关键词：报歧义，保持当前目标不变
        let err = host
            .auto_select_document_for_prompt("把 alpha.md 和 beta.md 都整理一下")
            .expect_err("歧义指令应报错");
        assert!(err.contains("多个打开的文档"), "{err}");
        assert!(err.contains("写入目标"), "{err}");
        assert_eq!(host.current_document_id(), Some(11));

        // 未提到任何打开文档：保持当前目标
        let info = host
            .auto_select_document_for_prompt("帮我写一个冒泡排序")
            .expect("未提及文档不应报错");
        assert!(info.is_none());
        assert_eq!(host.current_document_id(), Some(11));

        // 指令里的目标文档写入只落到 alpha
        host.write_markdown(WriteTarget::Append, "\n\n排序代码")
            .unwrap();
    }
    assert!(docs[0].doc.source().contains("排序代码"));
    assert!(!docs[1].doc.source().contains("排序代码"));
}

/// 点击「云文件」后右侧显示 FTP 连接表单，空主机点连接会给出校验提示。
#[test]
fn home_cloud_shows_ftp_connect_form() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home_nav = crate::app::home::HOME_NAV_CLOUD;
    app.home_ftp.clear_host_for_test();
    let text_pos = |shapes: &[egui::epaint::ClippedShape], text: &str| {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == text && t.pos.y > TITLEBAR_HEIGHT => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let has = |shapes: &[egui::epaint::ClippedShape], text: &str| text_pos(shapes, text).is_some();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for text in [
        "连接远程服务器",
        "服务器地址",
        "端口",
        "用户名",
        "密码",
        "初始目录（可选）",
        "连接服务器",
    ] {
        assert!(has(&shapes, text), "云文件页应显示 FTP 表单「{text}」");
    }
    assert!(
        !has(&shapes, "正在开发中，请稍后"),
        "云文件页不应再显示占位提示"
    );
    assert!(!has(&shapes, "最近文档"), "云文件页不应显示最近文档列表");

    // 清空主机框后直接点连接，应提示填写服务器地址而不是真的发起网络连接。
    app.home_ftp.clear_host_for_test();
    let pos = text_pos(&shapes, "连接服务器").expect("应有连接按钮");
    for pressed in [true, false] {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }],
        );
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        has(&shapes, "连接失败：请填写服务器地址") || has(&shapes, "请填写服务器地址"),
        "空主机连接应给出校验提示"
    );
}

/// 已连接状态的云文件页：显示服务器信息、工具栏、路径与远程文件列表。
#[test]
fn home_cloud_connected_browser_lists_remote_files() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home_nav = crate::app::home::HOME_NAV_CLOUD;
    use crate::remote::{EntryKind, FtpEntry};
    app.home_ftp.seed_connected_for_test(
        "/docs",
        vec![
            FtpEntry {
                name: "notes".to_string(),
                kind: EntryKind::Dir,
                size: None,
                modified: Some("2026-12-22 10:30".to_string()),
            },
            FtpEntry {
                name: "hello.txt".to_string(),
                kind: EntryKind::File,
                size: Some(128),
                modified: Some("2026-12-22 09:00".to_string()),
            },
        ],
    );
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
        "alice@ftp.example.com:21",
        "断开连接",
        "上级",
        "根目录",
        "刷新",
        "新建文件夹",
        "上传文件",
        "名称",
        "大小",
        "修改时间",
        "docs",
        "notes",
        "hello.txt",
        "128 B",
    ] {
        assert!(has(text), "已连接的云文件页应显示「{text}」");
    }
    assert!(!has("连接远程服务器"), "已连接时不应再显示登录表单");
}

/// 远程 .md 下载完成（pending_open 就绪）后：自动离开首页、打开文档标签页，
/// 并进入干净的即时渲染编辑视图（收起侧栏、关闭源码模式）。
#[test]
fn ftp_pending_open_opens_document_cleanly() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let ws = std::env::temp_dir().join(format!("markd-ftp-open-app-{}-Markd", std::process::id()));
    let _ = std::fs::remove_dir_all(&ws);
    std::fs::create_dir_all(&ws).unwrap();
    let path = ws.join("远端笔记.MD");
    std::fs::write(&path, "# 远端笔记\n\n云端下载后直接打开。").unwrap();

    app.home = true;
    app.home_nav = crate::app::home::HOME_NAV_CLOUD;
    app.config.workspace = Some(ws.to_string_lossy().to_string());
    app.config.show_sidebar = true;
    app.config.source_mode = true;
    app.home_ftp.queue_pending_open_for_test(path.clone());

    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(!app.home, "打开远程文档后应进入编辑器");
    assert_eq!(
        app.doc.path.as_deref(),
        Some(path.as_path()),
        "应打开下载到工作空间的本地 .md 文件"
    );
    assert_eq!(app.tabs.len(), 1, "应新增一个文档标签页");
    assert!(!app.config.show_sidebar, "远程打开文档时应收起左侧侧栏");
    assert!(!app.config.source_mode, "远程打开文档应使用即时渲染模式");
    assert!(
        app.status.contains("已打开"),
        "状态栏应显示已打开，实际：{}",
        app.status
    );

    let _ = std::fs::remove_dir_all(&ws);
}

/// 云文件分组：默认展开两个子项，可点击父行折叠/展开；子项分别切到 FTP 与光压网盘页。
#[test]
fn home_cloud_fold_toggles_subitems_and_pages() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home_nav = crate::app::home::HOME_NAV_CLOUD;
    app.home_nav_groups[1] = true;
    app.home_cloud_expanded = true;
    let text_pos = |shapes: &[egui::epaint::ClippedShape], text: &str| {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == text && t.pos.y > TITLEBAR_HEIGHT => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let has = |shapes: &[egui::epaint::ClippedShape], text: &str| text_pos(shapes, text).is_some();
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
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

    // 默认展开：侧栏能看到两个子项，右侧默认是云服务器（FTP）。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.home_cloud_expanded, "云文件分组应处于展开态");
    assert!(has(&shapes, "云服务器"), "展开后应显示「云服务器」子项");
    assert!(has(&shapes, "光压网盘"), "展开后应显示「光压网盘」子项");
    assert!(has(&shapes, "连接远程服务器"), "默认子页应是 FTP 连接页");

    // 点击「光压网盘」：右侧切到光鸭云盘凭证连接页。
    let pos = text_pos(&shapes, "光压网盘").expect("应有光压网盘子项");
    click(&ctx, &mut app, &mut frame, pos);
    assert_eq!(app.home_nav, crate::app::home::HOME_NAV_CLOUD);
    assert_eq!(app.home_cloud_sub, 1, "应切到光压网盘子页");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(has(&shapes, "光压网盘"), "光压网盘页应显示标题");
    assert!(
        has(&shapes, "Client ID"),
        "光压网盘页应显示 Client ID 输入框"
    );
    assert!(
        has(&shapes, "Client Secret"),
        "光压网盘页应显示 Client Secret 输入框"
    );
    assert!(has(&shapes, "连接云盘"), "光压网盘页应显示连接按钮");
    assert!(
        !has(&shapes, "连接远程服务器"),
        "光压网盘页不应显示 FTP 连接页"
    );

    // 点击「云服务器」：切回 FTP 页面。
    let pos = text_pos(&shapes, "云服务器").expect("应有云服务器子项");
    click(&ctx, &mut app, &mut frame, pos);
    assert_eq!(app.home_cloud_sub, 0);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(has(&shapes, "连接远程服务器"), "应切回 FTP 连接页");

    // 点击「云文件」父行：折叠，两个子项隐藏。
    let pos = text_pos(&shapes, "云文件").expect("应有云文件父行");
    click(&ctx, &mut app, &mut frame, pos);
    assert!(!app.home_cloud_expanded, "点击父行应折叠云文件分组");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(!has(&shapes, "云服务器"), "折叠后不应显示「云服务器」子项");
    assert!(!has(&shapes, "光压网盘"), "折叠后不应显示「光压网盘」子项");
    assert!(has(&shapes, "连接远程服务器"), "折叠分组不应切走当前页面");

    // 再点一次：重新展开。
    let pos = text_pos(&shapes, "云文件").expect("应有云文件父行");
    click(&ctx, &mut app, &mut frame, pos);
    assert!(app.home_cloud_expanded, "再次点击应展开云文件分组");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(has(&shapes, "云服务器"));
    assert!(has(&shapes, "光压网盘"));
}

/// 点击「工作空间」：目录不存在时自动创建；随后右侧显示其中的文件夹和文件，
/// 文件夹可以点击展开。
#[test]
fn home_workspace_click_creates_dir_and_lists_files() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let ws =
        std::env::temp_dir().join(format!("markd-home-workspace-{}-Markd", std::process::id()));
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
        let pos = if leftmost {
            hits[0]
        } else {
            *hits.last().unwrap()
        };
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
    assert!(
        shapes.iter().any(|cs| {
            matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == "inside.txt")
        }),
        "展开文件夹后应显示子文件"
    );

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
        if nav == 1 {
            for col in [
                "文件名字",
                "文件类型",
                "文件位置",
                "文件创建者",
                "最近编辑时间",
            ] {
                assert!(has(&shapes, col), "星标页表头应与最近页一致，显示「{col}」");
            }
        }
        if nav == 8 {
            assert!(has(&shapes, "DS"), "标签页应显示用户添加的标签");
        }
        assert!(!has(&shapes, "最近文档"), "星标/标签页不应显示最近文档");
    }
    // 团队空间已迁到独立页面：未登录时展示登录引导（不再落到占位提示）。
    app.home_nav = 4;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        has(&shapes, "登录 Markd 账号后使用团队空间"),
        "团队空间页应展示登录引导或空间内容"
    );
    assert!(
        !has(&shapes, "正在开发中，请稍后"),
        "团队空间不应再是占位页"
    );
    assert!(!has(&shapes, "最近文档"), "团队空间页不应显示最近文档");
    for nav in [7usize, 8, 10] {
        // 云盘分组（云文件已是真实云盘页面，标签页单独测试）
        app.home_nav = nav;
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        assert!(
            has(&shapes, "正在开发中，请稍后"),
            "第 {nav} 项应显示占位提示"
        );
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
        Some(egui::Id::unique(("block_edit", 0u64, 0usize))),
        "点击前应让块 0 持有焦点"
    );

    // 标题栏右侧空白 = 拖动区，只点一下不拖动。
    // 右侧约 62px 已被 VIP / 头像按钮占用（终端按钮已移到状态栏），
    // 所以拖动区要取在它们左边。
    let pos = egui::pos2(WIDTH - 160.0, TITLEBAR_HEIGHT * 0.5);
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
        Some(egui::Id::unique(("block_edit", 0u64, 0usize))),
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
                if c.center.y < TITLEBAR_HEIGHT
                    && c.center.x < 1280.0 - 4.0 - TITLEBAR_RIGHT_RESERVE
                    && (c.radius - 3.0).abs() < 0.5 =>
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

/// 终端开关已从标题栏右上角移到状态栏：位于通知铃铛左侧、同在底部状态栏内，
/// 点击可切换终端展开 / 收起。
#[test]
fn statusbar_terminal_button_sits_left_of_notify_bell() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("正文", None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let terminal = ctx
        .read_response(egui::Id::unique(crate::app::status_terminal::BUTTON_ID))
        .expect("状态栏应有终端开关按钮")
        .rect;
    let bell = ctx
        .read_response(egui::Id::unique(crate::app::status_notify::BUTTON_ID))
        .expect("状态栏应有通知铃铛按钮")
        .rect;
    assert!(
        terminal.center().y > 700.0,
        "终端按钮应位于底部状态栏内，实际 rect={terminal:?}"
    );
    assert!(
        terminal.right() <= bell.left() + 0.5 && terminal.center().x < bell.center().x,
        "终端按钮应紧挨在通知铃铛左侧：terminal={terminal:?} bell={bell:?}"
    );

    // 点击切换终端展开 / 收起。
    for ev in [
        vec![egui::Event::PointerMoved(terminal.center())],
        vec![pointer_button(terminal.center(), true)],
        vec![pointer_button(terminal.center(), false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    assert!(app.terminal.open, "点击状态栏终端按钮应展开终端面板");
    for ev in [
        vec![egui::Event::PointerMoved(terminal.center())],
        vec![pointer_button(terminal.center(), true)],
        vec![pointer_button(terminal.center(), false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    assert!(!app.terminal.open, "再次点击状态栏终端按钮应收起终端面板");
}

/// 标题栏右上角只保留 VIP 标志与占位头像，顺序为 VIP → 头像。
#[test]
fn titlebar_right_keeps_vip_and_avatar_only() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);

    let vip = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "VIP" && t.pos.y < TITLEBAR_HEIGHT => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("标题栏右上角应有 VIP 标志");
    let avatar = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Circle(c)
                if c.center.y < TITLEBAR_HEIGHT
                    && c.radius >= 10.0
                    && c.fill == egui::Color32::from_rgb(0x63, 0x66, 0xF1) =>
            {
                Some(c.center)
            }
            _ => None,
        })
        .expect("标题栏右上角应有占位头像");
    assert!(
        vip.x < avatar.x,
        "右上角控件顺序应从左到右为 VIP → 头像：vip={} avatar={}",
        vip.x,
        avatar.x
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

/// 大纲悬浮滚动条应贴住导航窗格圆角卡片的右缘，不再缩在列表内容右缘（左偏约 9px）。
#[test]
fn outline_scrollbar_hugs_sidebar_card_right_edge() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    let mut text = String::new();
    for i in 0..90 {
        text.push_str(&format!("# 标题 {i}\n\n正文 {i}\n\n"));
    }
    app.doc = Document::new(&text, None);
    app.outline = app.doc.outline();
    app.config.show_sidebar = true;
    app.config.show_outline = true;
    app.side_tab = SideTab::Outline;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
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
    let sidebar = rects
        .iter()
        .find(|r| {
            r.stroke.width > 0.5
                && r.rect.height() > 400.0
                && r.rect.left() < 20.0
                && r.rect.width() < 500.0
                && r.corner_radius.nw >= 10
        })
        .expect("应画出左侧大纲圆角卡片");
    let handle = rects
        .iter()
        .filter(|r| {
            (1.0..=7.5).contains(&r.rect.width())
                && r.rect.height() > 24.0
                && r.rect.left() > sidebar.rect.right() - 40.0
                && r.rect.right() <= sidebar.rect.right() + 1.0
                && r.rect.top() > sidebar.rect.top() + 40.0
                && r.rect.bottom() < sidebar.rect.bottom() - 4.0
        })
        .max_by(|a, b| a.rect.height().total_cmp(&b.rect.height()));
    let handle = handle.expect("应画出左侧大纲滚动条滑块");
    let gap = sidebar.rect.right() - handle.rect.right();
    assert!(
        (0.0..=4.5).contains(&gap),
        "大纲滚动条应紧贴导航窗格卡片右缘（差距 ≤4.5pt），实际 gap={gap}，sidebar={:?} handle={:?}",
        sidebar.rect,
        handle.rect
    );
}

/// 主编辑区容器四角应为 8pt 圆角卡片，与左侧大纲/文件侧栏保持同一套圆角语言。/// 主编辑区容器四角应为 8pt 圆角卡片，与左侧大纲/文件侧栏保持同一套圆角语言。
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
        .find(|r| r.rect.width() > 1000.0 && (r.rect.height() - TOOLBAR_HEIGHT).abs() < 0.5)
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

/// 左侧大纲圆角卡片：左缘贴住窗口左边（左边框即窗口左缘）、上下与工具条/状态栏
/// 及主编辑区卡片齐平（描边咬合成同一条线）、右缘与主编辑区之间只留极小间隙（约 3pt）。
#[test]
fn outline_sidebar_is_rounded_card_with_margin() {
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
        (0.5..=4.5).contains(&gap),
        "大纲卡片与主编辑区之间只留极小间隙（约 3pt），实际 gap={gap}"
    );
    assert!(
        sidebar.rect.left() <= 1.0 && sidebar.corner_radius.nw >= 10,
        "大纲圆角卡片左缘应贴住窗口左边且四角圆润，实际 left={} r={:?}",
        sidebar.rect.left(),
        sidebar.corner_radius
    );
    assert!(
        (sidebar.rect.top() - editor.rect.top()).abs() < 0.01
            && (sidebar.rect.bottom() - editor.rect.bottom()).abs() < 0.01,
        "大纲卡片上/下缘应与主编辑区齐平（与工具条、状态栏描边咬合），sidebar={:?} editor={:?}",
        sidebar.rect,
        editor.rect
    );
}

/// 大纲头部图标点击后：一键折叠全部子标题并进入渐变激活态，再次点击展开全部；
/// 侧栏本身绝不折叠成窄栏，标题「文档大纲」与完整宽度始终保持，外框为圆角卡片。
#[test]
fn outline_collapse_all_button_toggles_headings_not_sidebar() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new(
        "# Alpha\n\n正文\n\n## SubA1\n\n### DeepA\n\n## SubA2\n\n# Beta\n\n## SubB1",
        None,
    );
    app.outline = app.doc.outline();
    app.config.show_sidebar = true;
    app.config.show_outline = true;
    app.side_tab = SideTab::Outline;
    app.config.show_toolbar = true;
    app.outline_folded.clear();
    for _ in 0..45 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    let sidebar_frame = |shapes: &[egui::epaint::ClippedShape]| -> egui::epaint::RectShape {
        shapes
            .iter()
            .rev()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Rect(r)
                    if r.stroke.width > 0.5
                        && r.rect.height() > 300.0
                        && r.rect.width() < 600.0
                        && r.rect.left() < 20.0 =>
                {
                    Some(r.clone())
                }
                _ => None,
            })
            .expect("应找到圆角大纲侧栏外框")
    };
    let title_pos = |shapes: &[egui::epaint::ClippedShape]| -> Option<egui::Pos2> {
        shapes.iter().rev().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "文档大纲" => {
                Some(t.pos + t.galley.rect.size() * 0.5)
            }
            _ => None,
        })
    };
    let (s_right, s_top, s_bot) = {
        let r =
            sidebar_frame(&run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]).0).rect;
        (r.right() - 2.0, r.top() + 44.0, r.bottom() - 44.0)
    };
    let list_has_text = |shapes: &[egui::epaint::ClippedShape], needle: &str| -> bool {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == needle => {
                let r = egui::Rect::from_min_size(t.pos, t.galley.size());
                let c = r.center();
                c.x > 0.0
                    && c.x < s_right
                    && c.y > s_top
                    && c.y < s_bot
                    && cs.clip_rect.contains_rect(r)
            }
            _ => false,
        })
    };

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let sframe = sidebar_frame(&shapes);
    let full_rect = sframe.rect;
    assert!(full_rect.width() > 180.0);
    assert!(
        sframe.corner_radius.nw >= 10 && sframe.corner_radius.ne >= 10,
        "大纲侧栏外框应为圆角盒子，实际 {:?}",
        sframe.corner_radius
    );
    let tpos = title_pos(&shapes).expect("应画出「文档大纲」标题");
    let title_left = tpos.x - title_pos_galley_w(&shapes) * 0.5;
    let icon_c = egui::pos2(title_left - 9.0 - 13.5, tpos.y);
    assert!(list_has_text(&shapes, "SubA1"), "初始子标题应显示");

    let do_click = |app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
        run_real_frame_stable_ext(&ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
        for pressed in [true, false] {
            run_real_frame_stable_ext(
                &ctx,
                app,
                frame,
                vec![egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            );
        }
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(12));
            run_real_frame_stable_ext(&ctx, app, frame, vec![]);
        }
    };

    do_click(&mut app, &mut frame, icon_c);
    assert!(sidebar::all_outline_collapsed(
        &app.outline,
        &app.outline_folded
    ));
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        (sidebar_frame(&shapes).rect.width() - full_rect.width()).abs() < 0.5,
        "折叠大纲标题后，侧栏宽度必须保持不变"
    );
    assert!(title_pos(&shapes).is_some(), "「文档大纲」标题不应消失");
    assert!(list_has_text(&shapes, "Alpha") && list_has_text(&shapes, "Beta"));
    assert!(!list_has_text(&shapes, "SubA1") && !list_has_text(&shapes, "DeepA"));

    app.theme = crate::theme::Theme::get(crate::theme::ThemeKind::Dark);
    do_click(&mut app, &mut frame, icon_c);
    assert!(app.outline_folded.is_empty(), "再次点击应展开全部子标题");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(title_pos(&shapes).is_some());
    assert!(list_has_text(&shapes, "SubA1"), "展开全部后子标题重新显示");
    assert!(
        (sidebar_frame(&shapes).rect.width() - full_rect.width()).abs() < 0.5,
        "展开全部后，侧栏宽度仍保持不变"
    );
}

fn title_pos_galley_w(shapes: &[egui::epaint::ClippedShape]) -> f32 {
    shapes
        .iter()
        .rev()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "文档大纲" => Some(t.galley.size().x),
            _ => None,
        })
        .unwrap_or(0.0)
}

/// 没有侧栏时，主编辑区卡片左右边框应直接贴住窗口两侧，不再留外层缝隙。
#[test]
fn editor_card_side_borders_flush_window_edges() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("# 标题\n正文", None);
    app.outline = app.doc.outline();
    app.config.show_sidebar = false;
    app.ai_panel_open = false;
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
            r.stroke.width > 0.5
                && r.rect.width() > 500.0
                && r.rect.height() > 400.0
                && r.rect.top() > 100.0
                && r.corner_radius.nw >= 8
        })
        .expect("应画出主编辑区圆角卡片");
    assert!(
        editor.rect.left().abs() < 0.5,
        "主编辑区左边框应贴住窗口左缘，实际 left={}",
        editor.rect.left()
    );
    assert!(
        (editor.rect.right() - 1280.0).abs() < 0.5,
        "主编辑区右边框应贴住窗口右缘，实际 right={}",
        editor.rect.right()
    );
}

/// 即时渲染模式下正文左缘距离主编辑区左边框应为物理 1.4 cm（行号开关
/// 两种情况都要成立：显示行号时由行号栏给出，关闭行号时也不能退回 5% 版心居中）。
#[test]
fn instant_render_body_starts_1_4cm_from_editor_left_border() {
    for show_line_numbers in [true, false] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let mut frame = eframe::Frame::_new_kittest();
        app.home = false;
        app.doc = Document::new("第一段正文\n\n第二段正文", None);
        app.outline = app.doc.outline();
        app.editor.active = 0;
        app.config.source_mode = false;
        app.config.focus_mode = false;
        app.config.typewriter = false;
        app.config.show_line_numbers = show_line_numbers;
        app.config.show_sidebar = false;
        app.ai_panel_open = false;
        for _ in 0..2 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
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
                r.stroke.width > 0.5
                    && r.rect.width() > 500.0
                    && r.rect.height() > 400.0
                    && r.rect.top() > 100.0
                    && r.corner_radius.nw >= 8
            })
            .expect("应画出主编辑区圆角卡片");
        let body = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text().contains("第二段正文") && t.pos.y > 100.0 =>
                {
                    Some(t.pos.x)
                }
                _ => None,
            })
            .expect("应渲染出第二段正文");
        let want = markd_platform::display::cm_to_pt_for_window(&ctx, 1.4);
        let got = body - editor.rect.left();
        assert!(
            (got - want).abs() <= 1.5,
            "行号={show_line_numbers} 时正文左缘距左边框应为 1.4cm（{want:.1}pt），\
             实际 {got:.1}pt（body={body:.1}, border={:.1}）",
            editor.rect.left()
        );
    }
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
            r.stroke.width > 0.5
                && r.corner_radius.nw == 10
                && (r.rect.height() - 36.0).abs() < 0.5
                && r.rect.left() < star_label.x
                && r.rect.right() > star_label.x
                && (r.rect.top()..=r.rect.bottom()).contains(&star_label.y)
        })
        .expect("选中的导航项应画出 36 高、圆角 10 的渐变背景盒子");
    let card = all
        .iter()
        .find(|r| {
            r.stroke.width > 0.5
                && r.corner_radius.nw == 22
                && r.rect.left() < 30.0
                && r.rect.width() < 500.0
                && r.rect.height() > 200.0
        })
        .expect("主界面左侧应有圆角 22 的浮动卡片边框");
    let gap = card.rect.right() - row.rect.right();
    assert!(
        (10.0..=16.0).contains(&gap),
        "导航背景盒子右缘与卡片边/滚动条之间应留约 12pt 空隙，实际 {gap:.2}"
    );
}

/// 右下角单个悬浮跳转按钮：尺寸 38×38、贴近编辑区右下角，指针进入右下角感应区出现；
/// 未到结尾时指向「前往结尾」，点击平滑滚到结尾后自动切换为「回到开头」，
/// 再点击平滑回到开头并切回「前往结尾」；指针离开后收起，点击不穿透正文。
#[test]
fn editor_jump_button_switches_between_end_and_start_and_scrolls_smoothly() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut src = String::new();
    for i in 0..400 {
        src.push_str(&format!("- 条目 {i}：用于验证悬浮跳转按钮的正文内容。\n"));
    }
    app.doc = Document::new(&src, None);
    app.outline = app.doc.outline();
    let mut frame = eframe::Frame::_new_kittest();
    let away = egui::pos2(400.0, 400.0);

    // 指针在正文中间时默认不显示按钮。
    for _ in 0..3 {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(away)],
        );
    }
    assert!(
        !app.jump_buttons.visible(),
        "指针不在右下角感应区时不应显示跳转按钮"
    );
    let rect = app.jump_buttons.last_rect;
    let size = super::super::jump_buttons::JUMP_BUTTON_SIZE;
    assert!(
        (rect.width() - size).abs() < 0.5 && (rect.height() - size).abs() < 0.5,
        "按钮应为 {size}×{size}，实际 {:?}",
        rect.size()
    );
    assert!(
        rect.right() > 1230.0 && (800.0 - rect.bottom() - 24.0).abs() < 60.0,
        "跳转按钮应固定在编辑区右下角，实际 {rect:?}"
    );
    assert!(
        !app.jump_buttons.points_to_start(),
        "文章在开头时按钮应指向「前往结尾」"
    );

    // 先把文档滚到中段（指针放在正文中间滚轮）。
    for _ in 0..10 {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![
                egui::Event::PointerMoved(away),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -600.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    assert!(
        app.editor.scroll_offset > 300.0,
        "前提：先滚到文档中后段，实际 {}",
        app.editor.scroll_offset
    );

    // 指针进入右下角感应区（不压在按钮上）→ 显示单个按钮，且中段仍指去结尾。
    let zone = egui::pos2(rect.left() - 30.0, rect.top() - 30.0);
    for _ in 0..3 {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(zone)],
        );
    }
    assert!(
        app.jump_buttons.visible(),
        "指针进入右下角感应区应显示跳转按钮"
    );
    assert!(
        !app.jump_buttons.points_to_start(),
        "文章在中段时按钮应指向「前往结尾」"
    );

    // 悬停按钮本体 → 点击 → 发起平滑前往结尾，且点击不穿透正文。
    let center = rect.center();
    let active_before = app.editor.active;
    for _ in 0..3 {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(center)],
        );
    }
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
    assert!(
        app.editor.scroll_to_bottom_req,
        "点击按钮应发起前往结尾请求"
    );
    assert_eq!(
        app.editor.active, active_before,
        "点击悬浮按钮不应穿透到正文里改变活动块"
    );

    let before = app.editor.scroll_offset;
    let mut mid_seen = false;
    for _ in 0..60 {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(center)],
        );
        let off = app.editor.scroll_offset;
        if off > before + 1.0
            && off + app.editor.scroll_viewport_h < app.editor.scroll_content_h - 2.0
        {
            mid_seen = true;
        }
    }
    assert!(
        mid_seen,
        "前往结尾应走平滑动画，而不是一帧瞬移：before={before}"
    );
    let reached_end = app.editor.scroll_offset + app.editor.scroll_viewport_h
        >= app.editor.scroll_content_h - 2.0;
    assert!(
        reached_end && app.editor.scroll_offset > 100.0,
        "动画结束后应到达文档末尾：offset={} viewport={} content={}",
        app.editor.scroll_offset,
        app.editor.scroll_viewport_h,
        app.editor.scroll_content_h
    );
    assert!(
        app.jump_buttons.points_to_start(),
        "到达结尾后按钮应自动切换为「回到开头」"
    );
    assert!(
        app.jump_buttons.visible(),
        "指针停留在按钮上时切换后应保持可见"
    );
    assert!(
        (app.jump_buttons.last_rect.center() - center).length() < 0.5,
        "切换图标时按钮应留在右下角原位"
    );

    // 再点同一个按钮 → 平滑回到开头，到达后切回「前往结尾」。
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
    assert!(
        app.editor.scroll_to_top_req,
        "到达结尾后点击按钮应发起回到开头请求"
    );
    let before_top = app.editor.scroll_offset;
    let mut mid_top_seen = false;
    for _ in 0..60 {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(center)],
        );
        let off = app.editor.scroll_offset;
        if off > 1.0 && off < before_top - 1.0 {
            mid_top_seen = true;
        }
    }
    assert!(
        mid_top_seen,
        "回到开头应走平滑动画，而不是一帧瞬移：before={before_top}"
    );
    assert!(
        app.editor.scroll_offset < 1.0,
        "动画结束后应回到文档开头，实际 {}",
        app.editor.scroll_offset
    );
    assert!(
        !app.jump_buttons.points_to_start(),
        "回到开头后按钮应自动切换回「前往结尾」"
    );

    // 指针离开按钮与感应区 → 延迟后收起。
    for _ in 0..45 {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(away)],
        );
    }
    assert!(
        !app.jump_buttons.visible(),
        "指针离开右下角后应隐藏跳转按钮"
    );
}

/// 跳转按钮的右键菜单：可以右键直接隐藏、也能切换「默认显示」；设置开关关掉后，
/// 即使指针进入右下角感应区也不再出现，重新打开后恢复。
#[test]
fn editor_jump_buttons_right_click_hides_and_settings_toggle_controls_visibility() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut src = String::new();
    for i in 0..260 {
        src.push_str(&format!("- 条目 {i}：验证悬浮跳转按钮的右键隐藏。\n"));
    }
    app.doc = Document::new(&src, None);
    app.outline = app.doc.outline();
    let mut frame = eframe::Frame::_new_kittest();
    let away = egui::pos2(400.0, 400.0);

    // 指针滚到中段，方便让右下角按钮显示。
    for _ in 0..3 {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(away)],
        );
    }
    for _ in 0..8 {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![
                egui::Event::PointerMoved(away),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -600.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    assert!(app.config.show_jump_button, "默认应显示右下角跳转按钮");
    let rect = app.jump_buttons.last_rect;
    let zone = egui::pos2(rect.left() - 30.0, rect.top() - 30.0);
    for _ in 0..3 {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(zone)],
        );
    }
    assert!(app.jump_buttons.visible());

    // 右键按钮 → 打开菜单（按下帧只登记，松开后打开）。
    let center = rect.center();
    for _ in 0..2 {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(center)],
        );
    }
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(center),
            egui::Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: center,
            button: egui::PointerButton::Secondary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    // 菜单首帧 sizing，下一帧才绘制。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn find_text(shape: &egui::Shape, needle: &str, out: &mut Option<egui::Pos2>) {
        match shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) => {
                *out = Some(t.pos + t.galley.rect.center().to_vec2());
            }
            egui::Shape::Vec(v) => {
                for s in v {
                    find_text(s, needle, out);
                }
            }
            _ => {}
        }
    }
    let mut hide_pos = None;
    for cs in &shapes {
        find_text(&cs.shape, "隐藏跳转按钮", &mut hide_pos);
    }
    let hide_pos = hide_pos.expect("右键菜单应显示「隐藏跳转按钮」");
    for pressed in [true, false] {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![
                egui::Event::PointerMoved(hide_pos),
                pointer_button(hide_pos, pressed),
            ],
        );
    }
    for _ in 0..4 {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(zone)],
        );
    }
    assert!(
        !app.config.show_jump_button,
        "点击「隐藏」应把跳转按钮的默认显示关掉"
    );
    assert!(
        !app.jump_buttons.visible(),
        "隐藏后指针停在右下角感应区也不应再出现"
    );

    // 设置里关掉：进入右下角感应区也不显示；再打开后恢复。
    app.config.show_jump_button = false;
    for _ in 0..3 {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(zone)],
        );
    }
    assert!(!app.jump_buttons.visible(), "设置关闭后右下角按钮不应出现");
    app.config.show_jump_button = true;
    for _ in 0..3 {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(zone)],
        );
    }
    assert!(
        app.jump_buttons.visible(),
        "设置重新打开后右下角按钮应恢复出现"
    );

    // 恢复默认，避免影响本机配置。
    app.config.show_jump_button = true;
    app.config.save();
}

/// 工作空间右键上传：默认目标服务器与目录优先取「之前下载它的来源」，
/// 其次当前已连接的服务器，再其次是其它已保存的服务器。
#[test]
fn workspace_upload_dialog_prefers_origin_server_and_directory() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let ws = std::env::temp_dir().join(format!(
        "markd-ws-upload-origin-{}-Markd",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&ws);
    std::fs::create_dir_all(&ws).unwrap();
    let local = ws.join("提示词.md");
    std::fs::write(&local, "# 提示词\n\n编辑后的内容").unwrap();

    app.home_ftp.clear_host_for_test();
    app.home_ftp
        .seed_connected_endpoint_for_test("127.0.0.1", 2121, "bob", "/bob");
    app.home_ftp
        .set_origin_for_test(&local, "192.168.10.100", 21, "root", "/home/ftpuser");

    app.open_workspace_upload_dialog(&ctx, local.clone());
    let dlg = &app.workspace_upload_dialog;
    assert!(dlg.is_open(), "右键上传应打开弹窗");
    assert_eq!(dlg.local_path(), local.as_path());
    let hosts = dlg.candidate_hosts();
    assert_eq!(hosts.len(), 2, "来源服务器 + 当前连接服务器应各出现一次");
    assert_eq!(hosts[0], "192.168.10.100", "来源服务器应排在第一位");
    assert_eq!(hosts[1], "127.0.0.1", "当前连接服务器排在来源之后");
    assert_eq!(
        dlg.remote_dir(),
        "/home/ftpuser",
        "远程目录应优先回填上次下载它的目录"
    );
    let _ = std::fs::remove_dir_all(&ws);
}

/// 没有下载来源时，右键上传默认使用当前已连接的服务器与当前浏览目录。
#[test]
fn workspace_upload_dialog_falls_back_to_connected_server_cwd() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let ws = std::env::temp_dir().join(format!("markd-ws-upload-cwd-{}-Markd", std::process::id()));
    let _ = std::fs::remove_dir_all(&ws);
    std::fs::create_dir_all(&ws).unwrap();
    let local = ws.join("draft.md");
    std::fs::write(&local, "# Draft").unwrap();

    app.home_ftp.clear_host_for_test();
    app.home_ftp
        .seed_connected_endpoint_for_test("192.168.10.100", 21, "root", "/var/www/html");
    app.open_workspace_upload_dialog(&ctx, local.clone());
    let dlg = &app.workspace_upload_dialog;
    assert_eq!(
        dlg.candidate_hosts().first().map(String::as_str),
        Some("192.168.10.100")
    );
    assert_eq!(dlg.remote_dir(), "/var/www/html");
    let _ = std::fs::remove_dir_all(&ws);
}

/// 上传弹窗真实渲染一帧：展示服务器、目标路径与覆盖提示；当前已连接来源服务器时免密码。
#[test]
fn workspace_upload_dialog_renders_target_preview_without_password_when_connected() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let ws = std::env::temp_dir().join(format!(
        "markd-ws-upload-render-{}-Markd",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&ws);
    std::fs::create_dir_all(&ws).unwrap();
    let local = ws.join("note.md");
    std::fs::write(&local, "# Note").unwrap();

    app.home_ftp.clear_host_for_test();
    app.home_ftp
        .seed_connected_endpoint_for_test("192.168.10.100", 21, "root", "/home/ftpuser");
    app.home_ftp
        .set_origin_for_test(&local, "192.168.10.100", 21, "root", "/home/ftpuser");
    app.config.workspace = Some(ws.to_string_lossy().to_string());
    app.home = true;
    app.home_nav = crate::app::home::HOME_NAV_CLOUD;
    app.open_workspace_upload_dialog(&ctx, local.clone());

    let mut shapes = Vec::new();
    for _ in 0..3 {
        shapes = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]).0;
    }
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    let has = |needle: &str| texts.iter().any(|t| t.contains(needle));
    assert!(has("上传到云服务器"), "应显示上传弹窗标题");
    assert!(has("note.md"), "应显示本地文件名");
    assert!(has("上传到哪台服务器"), "应显示服务器选择");
    assert!(has("上传到哪个目录"), "应显示远程目录输入");
    assert!(has("将上传到"), "应显示目标预览");
    assert!(
        has("/home/ftpuser/note.md"),
        "目标预览应显示原目录下的同名覆盖路径，实际文本：{texts:?}"
    );
    assert!(has("直接覆盖"), "应提示同名文件直接覆盖");
    assert!(
        has("当前已连接这台服务器"),
        "当前连接的正是来源服务器时，不应再要求输入密码"
    );
    let _ = std::fs::remove_dir_all(&ws);
}

/// 完整交互链路：工作空间文件右键 → 弹出菜单 → 点「上传到云服务器」→ 打开上传弹窗，
/// 并自动选中之前下载它的服务器和目录。
#[test]
fn workspace_row_right_click_opens_upload_dialog_for_download_origin() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let ws = std::env::temp_dir().join(format!(
        "markd-ws-upload-rightclick-{}-Markd",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&ws);
    std::fs::create_dir_all(&ws).unwrap();
    let local = ws.join("note.md");
    std::fs::write(&local, "# Note\n\nbody").unwrap();

    app.home = true;
    app.config.workspace = Some(ws.to_string_lossy().to_string());
    app.home_ftp.clear_host_for_test();
    app.home_ftp
        .seed_connected_endpoint_for_test("192.168.10.100", 21, "root", "/elsewhere");
    app.home_ftp
        .set_origin_for_test(&local, "192.168.10.100", 21, "root", "/home/ftpuser");

    // 通过点击左侧「工作空间」进入工作空间页并加载目录树。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let mut hits: Vec<egui::Pos2> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "工作空间" && t.pos.y > TITLEBAR_HEIGHT => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .collect();
    assert!(!hits.is_empty(), "应渲染左侧「工作空间」入口");
    hits.sort_by(|a, b| a.x.total_cmp(&b.x));
    let nav_pos = hits[0];
    for pressed in [true, false] {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: nav_pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }],
        );
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let file_pos = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "note.md" && t.pos.y > TITLEBAR_HEIGHT => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("工作空间列表应显示 note.md");

    // 在文件名上右键。
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(file_pos)],
    );
    for pressed in [true, false] {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: file_pos,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: Default::default(),
            }],
        );
    }
    assert_eq!(
        app.workspace_ctx_menu.as_ref().map(|(p, _)| p.as_path()),
        Some(local.as_path()),
        "右键文件应记录右键菜单目标"
    );

    // 取菜单里「上传到云服务器」的位置并点击。
    let mut menu_pos: Option<egui::Pos2> = None;
    for _ in 0..3 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        menu_pos = shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "上传到云服务器" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        });
        if menu_pos.is_some() {
            break;
        }
    }
    let menu_pos = menu_pos.expect("右键菜单应显示「上传到云服务器」");
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(menu_pos)],
    );
    for pressed in [true, false] {
        run_real_frame_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerButton {
                pos: menu_pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }],
        );
    }
    assert!(
        app.workspace_upload_dialog.is_open(),
        "点「上传到云服务器」应打开上传弹窗"
    );
    assert_eq!(app.workspace_upload_dialog.local_path(), local.as_path());
    assert_eq!(
        app.workspace_upload_dialog.remote_dir(),
        "/home/ftpuser",
        "弹窗应优先回填下载来源目录"
    );
    assert!(app.workspace_ctx_menu.is_none(), "打开弹窗后右键菜单应收起");
    let _ = std::fs::remove_dir_all(&ws);
}

/// 打开文档（命令行 / 恢复上次文件 / 从首页最近文档）时，上次会话残留的「文件」目录树侧栏必须收起，
/// 不能像调试时那样把整棵文件树（含临时目录）带出来；大纲侧栏打开时保持不动。
#[test]
fn opening_document_hides_leftover_file_tree_sidebar() {
    // 纯配置判定：只有 show_sidebar=true 才需要收起。
    let mut cfg = Config::default();
    cfg.show_sidebar = true;
    assert!(lifecycle::hide_file_tree_sidebar(&mut cfg));
    assert!(!cfg.show_sidebar);
    assert!(!lifecycle::hide_file_tree_sidebar(&mut cfg));

    let path = std::env::temp_dir().join(format!("markd-open-clean-{}.md", std::process::id()));
    std::fs::write(&path, "# 打开的文档\n\n正文").expect("临时文档应可写");

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = true;
    app.config.show_sidebar = true;
    app.side_tab = SideTab::Files;
    app.open_file(path.clone());
    assert!(!app.home);
    assert!(
        !app.config.show_sidebar,
        "打开文档后不应带出左侧文件目录树侧栏"
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let has_left_card = shapes.iter().any(|cs| {
        matches!(
            &cs.shape,
            egui::Shape::Rect(r)
                if r.stroke.width > 0.5
                    && r.rect.left() < 20.0
                    && r.rect.width() < 500.0
                    && r.rect.height() > 300.0
        )
    });
    assert!(!has_left_card, "打开文档后左侧不应渲染文件树侧栏外框");

    // 三态设为「打开」时，打开文档始终展开大纲侧栏。
    let mut app2 = test_app();
    app2.home = true;
    app2.config.outline_mode = OutlineMode::Open;
    app2.config.show_sidebar = false;
    app2.config.show_outline = false;
    app2.side_tab = SideTab::Files;
    app2.open_file(path.clone());
    assert!(
        app2.config.show_sidebar && app2.config.show_outline && app2.side_tab == SideTab::Outline,
        "「导航窗格 → 打开」时，打开文档应展开大纲侧栏"
    );

    let _ = std::fs::remove_file(&path);
}

/// 导航窗格三态：默认「关闭」下新建/打开/拖入都不带出侧栏；
/// 「打开」始终展开大纲；手动点导航窗格会把模式回写为打开/关闭。
#[test]
fn outline_mode_three_states_drive_sidebar_visibility() {
    use crate::workspace::OutlineMode;
    let path = std::env::temp_dir().join(format!("markd-outline-mode-{}.md", std::process::id()));
    std::fs::write(&path, "# 标题\n\n正文").expect("临时文档应可写");

    // 默认「关闭」：新建 + 打开都收起侧栏。
    let mut app = test_app();
    assert_eq!(app.config.outline_mode, OutlineMode::Closed);
    app.config.show_sidebar = true;
    app.config.show_outline = true;
    app.side_tab = SideTab::Files;
    app.new_document();
    assert!(!app.config.show_sidebar && !app.config.show_outline);

    // 设置为「打开」：新建立刻展开大纲，打开文档也保持大纲。
    app.config.outline_mode = OutlineMode::Open;
    app.new_document();
    assert!(app.config.show_sidebar && app.config.show_outline);
    assert_eq!(app.side_tab, SideTab::Outline);

    // 手动点「导航窗格」收起：模式同步回写为「关闭」。
    app.toggle_nav_pane();
    assert!(!app.config.show_sidebar);
    assert_eq!(app.config.outline_mode, OutlineMode::Closed);
    // 再点一次展开：模式回写为「打开」。
    app.toggle_nav_pane();
    assert!(app.config.show_sidebar && app.config.show_outline);
    assert_eq!(app.config.outline_mode, OutlineMode::Open);

    // 设置为「默认」：新建/打开按默认偏好收起。
    app.config.outline_mode = OutlineMode::Auto;
    app.open_file(path.clone());
    assert!(!app.config.show_sidebar && !app.config.show_outline);

    let _ = std::fs::remove_file(&path);
}

/// 从首页点「新建」进入干净编辑视图：不得带出上次会话残留的左侧「文件」目录树，
/// 导航窗格默认不选中，只有用户主动点它才展开大纲。
#[test]
fn new_document_from_home_hides_leftover_file_tree_sidebar() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = true;
    app.config.show_sidebar = true;
    app.config.show_outline = true;
    app.side_tab = SideTab::Files;
    app.new_document();
    assert!(!app.home);
    assert!(
        !app.config.show_sidebar,
        "首页新建文档后不应带出左侧文件目录树侧栏"
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let has_left_card = shapes.iter().any(|cs| {
        matches!(
            &cs.shape,
            egui::Shape::Rect(r)
                if r.stroke.width > 0.5
                    && r.rect.left() < 20.0
                    && r.rect.width() < 500.0
                    && r.rect.height() > 300.0
        )
    });
    assert!(!has_left_card, "首页新建文档后左侧不应渲染侧栏外框");

    // 用户主动点「导航窗格」才展开，且进的是大纲而不是文件列表。
    let (show, tab, outline) =
        crate::app::menu::sidebar_click(app.config.show_sidebar, app.side_tab, SideTab::Outline);
    assert!(show && tab == SideTab::Outline && outline);
}

/// 侧栏大纲拖拽：在真实应用帧里把「章 A」拖到「章 B」下方松手，
/// 整节内容跟着搬家；活动块与大纲折叠状态按章节平移映射。
#[test]
fn outline_drag_reorders_section_in_real_frame_and_maps_editor_state() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let src = "# 章 A\n\nA 正文\n\n# 章 B\n\nB 正文\n\n# 章 C\n\nC 正文";
    app.home = false;
    app.doc = Document::new(src, None);
    app.outline = app.doc.outline();
    app.config.show_sidebar = true;
    app.config.show_outline = true;
    app.side_tab = SideTab::Outline;
    app.config.show_toolbar = true;
    app.outline_folded.clear();
    // 折叠「章 A」（大纲下标 0），验证重排后折叠状态跟着章节走。
    app.outline_folded.insert(0);
    // 活动块设到「A 正文」所在块，验证它随章节搬到新下标。
    let a_body_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| b.source().contains("A 正文"))
        .expect("应找到 A 正文块");
    app.editor.active = a_body_idx;
    for _ in 0..10 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    let find = |shapes: &[egui::epaint::ClippedShape], title: &str| -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == title => {
                    let r = egui::Rect::from_min_size(t.pos, t.galley.size());
                    let c = r.center();
                    (c.x < 340.0).then_some(c)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("侧栏应画出标题「{title}」"))
    };

    // 先展开折叠，保证三行都在；用折叠态示例改拖动：
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let a = find(&shapes, "章 A");
    let c = find(&shapes, "章 C");

    let press = |p: egui::Pos2, pressed: bool| {
        vec![egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }]
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(a)],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, press(a, true));
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(a + egui::vec2(0.0, 12.0))],
    );
    let target = egui::pos2(70.0, c.y + 10.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(target)],
    );
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, press(target, false));
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    let after = app.doc.source();
    let pos = |needle: &str| {
        after
            .find(needle)
            .unwrap_or_else(|| panic!("缺少 {needle}: {after}"))
    };
    assert!(
        pos("# 章 B") < pos("# 章 C") && pos("# 章 C") < pos("# 章 A"),
        "拖动后应变成 B → C → A：{after}"
    );
    assert!(
        pos("# 章 A") < pos("A 正文"),
        "A 正文必须跟章 A 一起搬走：{after}"
    );
    assert_eq!(app.status, "已移动章节");
    assert!(
        app.doc
            .blocks
            .get(app.editor.active)
            .is_some_and(|b| b.source().contains("A 正文")),
        "活动块应映射到被搬走的 A 正文，而不是留在旧下标：active={} {:?}",
        app.editor.active,
        app.doc.blocks.get(app.editor.active)
    );
    assert_eq!(
        app.outline_folded.iter().copied().collect::<Vec<_>>(),
        vec![2],
        "旧章 A 的折叠态应跟到新大纲下标 2"
    );
    // 一步撤销回到原顺序。
    assert!(app.doc.undo());
    assert_eq!(app.doc.source(), src);
}

/// 活动表格草稿/折叠代码块等依赖下标的状态在章节重排后不能错位到别的块。
#[test]
fn outline_section_move_remaps_folded_code_and_table_state() {
    let src = "# A\n\n```rust\nfn a() {}\n```\n\n# B\n\n| x | y |\n| --- | --- |\n| 1 | 2 |\n\n# C\n\n尾巴";
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new(src, None);
    app.outline = app.doc.outline();
    app.outline_folded.insert(0);
    // 找到代码块与表格块下标。
    let code_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Code { .. }))
        .unwrap();
    let table_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Table { .. }))
        .unwrap();
    app.editor.active = code_idx;
    app.editor.folded.insert(code_idx);
    app.editor.code_group_tab.insert(code_idx, 1);
    app.editor.table_draft = Some((table_idx, vec![vec!["x".into()]], vec![]));
    app.editor.table_draft_dirty = true;

    let outline = app.doc.outline();
    let a = outline.iter().find(|it| it.title == "A").unwrap().block;
    let c = outline.iter().find(|it| it.title == "C").unwrap().block;
    app.move_outline_section(crate::sidebar::OutlineMove {
        from_block: c,
        to_block: a,
        after: false,
    });

    let new_src = app.doc.source();
    assert!(new_src.starts_with("# C"), "C 应被移到最前面：{new_src}");
    let new_code = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Code { .. }))
        .unwrap();
    assert_eq!(app.editor.active, new_code, "活动块应跟随代码块的新下标");
    assert!(
        app.editor.folded.contains(&new_code),
        "折叠的代码块下标应跟随平移"
    );
    assert_eq!(app.editor.code_group_tab.get(&new_code), Some(&1));
    assert!(
        app.editor.table_draft.is_none() && !app.editor.table_draft_dirty,
        "表格草稿引用旧下标，重排后必须清掉避免贴到别的块"
    );
    assert!(
        !app.outline_folded.is_empty(),
        "折叠的大纲父项应按标题块重新映射而非整棵展开"
    );
}

/// 超大文档（达到 1000 万字 / 10 MB 阈值）走后台加载：打开后先亮出主题化的
/// 「正在打开文档」进度卡片，进度条推进完才挂标签页进入编辑态。
#[test]
fn large_file_open_shows_progress_overlay_then_opens_tab() {
    use crate::app::document_loading::is_large_document_len;
    assert!(!is_large_document_len(9_999_999));
    assert!(is_large_document_len(10_000_000));

    let path = std::env::temp_dir().join(format!("markd-large-progress-{}.md", std::process::id()));
    // 用少量长段落撑到阈值：块数不多，测试能快速完成解析与首帧排版。
    let unit = format!("{}\n\n", "a".repeat(1999));
    let mut src = String::with_capacity(10_200_000);
    while src.len() < 10_200_000 {
        src.push_str(&unit);
    }
    std::fs::write(&path, &src).expect("大文件应可写");

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = true;
    app.open_file(path.clone());
    assert!(
        app.loading_doc.is_some(),
        "达到阈值的文档应先启动后台加载，而不是同步读盘阻塞界面"
    );
    assert!(app.doc.path.is_none(), "加载完成前不应提前挂入标签页");

    // Area 的首帧是 sizing pass（不绘制），第二帧才真正画出卡片。
    run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    let has_card = texts.iter().any(|t| t.contains("正在打开文档"));
    assert!(
        has_card,
        "加载中应绘制「正在打开文档」进度卡片；loading={} texts={:?}",
        app.loading_doc.is_some(),
        texts
    );
    let has_progress_text = shapes.iter().any(|cs| {
        matches!(
            &cs.shape,
            egui::Shape::Text(t) if t.galley.text().ends_with('%')
        )
    });
    assert!(has_progress_text, "进度卡片应显示百分比进度");

    // 后续只轮询后台任务（不逐帧渲染大文档），等进度平滑走完后一次性验证挂载结果。
    let start = std::time::Instant::now();
    while app.loading_doc.is_some() && start.elapsed() < std::time::Duration::from_secs(40) {
        app.poll_document_load(&ctx);
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
    assert!(
        app.loading_doc.is_none(),
        "大文件应在超时前完成后台加载并收起进度浮层"
    );
    assert_eq!(
        app.doc.path.as_deref(),
        Some(path.as_path()),
        "加载完成后应打开对应标签页"
    );
    assert!(!app.doc.blocks.is_empty(), "加载完成后应挂入解析好的文档块");
    assert!(!app.home, "加载完成后应离开首页进入编辑态");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        !shapes.iter().any(|cs| matches!(
            &cs.shape,
            egui::Shape::Text(t) if t.galley.text().contains("正在打开文档")
        )),
        "打开完成后进度卡片应消失"
    );
    let _ = std::fs::remove_file(&path);
}

/// 标签页盒子与「+ 新建」盒子共用同一底色（浅色 #F3F3F3 = theme.panel），
/// 不能各自用 `border.gamma_multiply` 造成深浅不同步。
#[test]
fn tab_chip_and_plus_box_share_panel_background() {
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    app.new_document();
    app.new_document(); // 让第一个标签成为非活动标签，便于检查其底色
    for _ in 0..4 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, Vec::new());
    }
    let shapes = run_real_frame_ext(&ctx, &mut app, &mut frame, Vec::new()).0;
    let panel = app.theme.panel;
    assert_eq!(panel, egui::Color32::from_rgb(0xF3, 0xF3, 0xF3));

    let bar_rects: Vec<_> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if r.rect.top() < 60.0 && r.rect.height() >= 18.0 && r.rect.height() <= 36.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    // 首页盒子、标签盒、加号盒三个非活动盒子底色都应等于 #F3F3F3。
    let chip_count = bar_rects
        .iter()
        .filter(|r| {
            shapes.iter().any(|cs| match &cs.shape {
                egui::Shape::Rect(s) => s.rect == **r && s.fill == panel,
                _ => false,
            })
        })
        .count();
    assert_eq!(
        chip_count, 3,
        "首页 / 标签页 / 加号盒都应使用 theme.panel(#F3F3F3)：{bar_rects:?}"
    );
}

/// 「打开 Markdown 文件」对话框优先从上次选文件的目录开始，目录失效后才回落到
/// 命令面板路径 / 工作区根目录；选完新文件要记下它所在的目录。
#[test]
fn open_dialog_remembers_last_directory_and_falls_back_when_missing() {
    let mut app = test_app();
    let base = std::env::temp_dir().join(format!(
        "markd-open-dir-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let desktop = base.join("Desktop");
    let palette = base.join("Palette");
    let root = base.join("Root");
    for d in [&desktop, &palette, &root] {
        std::fs::create_dir_all(d).unwrap();
    }

    app.config.last_open_dir = Some(desktop.to_string_lossy().to_string());
    app.palette.dir = palette.to_string_lossy().to_string();
    app.root = Some(root.clone());
    assert_eq!(
        app.open_dialog_start_dir().as_deref(),
        Some(desktop.as_path()),
        "上次打开过桌面文件后，下次打开对话框应直接从桌面开始"
    );

    // 记住新选的目录（例如用户又切到下载目录打开了一个文件）。
    let other = base.join("Downloads");
    std::fs::create_dir_all(&other).unwrap();
    let picked = other.join("note.md");
    std::fs::write(&picked, "# hi").unwrap();
    assert!(app.config.remember_open_dir(&picked));
    assert_eq!(
        app.open_dialog_start_dir().as_deref(),
        Some(other.as_path())
    );

    // 上次目录被删掉时回落到命令面板路径，再回落到工作区根目录。
    std::fs::remove_dir_all(&other).unwrap();
    assert_eq!(
        app.open_dialog_start_dir().as_deref(),
        Some(palette.as_path())
    );
    std::fs::remove_dir_all(&palette).unwrap();
    assert_eq!(app.open_dialog_start_dir(), Some(root));
    app.root = None;
    assert_eq!(app.open_dialog_start_dir(), None);

    let _ = std::fs::remove_dir_all(&base);
}

/// 回归：MarkdAI「模型配置」弹窗里的输入框（API Key 等）必须真的能输入与粘贴。
///
/// 弹窗是 `egui::Window`，而且画在 CentralPanel 闭包内的 `markd_ai_view` 里；
/// 之前 `handle_shortcuts` 在 `markd_ai_page_active()` 分支直接 return，没有像其它
/// 弹窗那样调用 `formula_studio_clipboard_shortcuts`，导致 ⌘/Ctrl+V 收不到
/// `Event::Paste`（主窗口关闭了 eframe 的 `clipboard_shortcuts`）。这里点进 API Key
/// 输入框后真实键入与粘贴，确认草稿确实被改写。
#[test]
fn markd_ai_settings_api_key_accepts_typing_and_paste() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();

    // 进入 MarkdAI 标签页（内置页面）。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let entry = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "MarkdAI" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("首页应有 MarkdAI 入口");
    for ev in [
        vec![egui::Event::PointerMoved(entry)],
        vec![pointer_button(entry, true)],
        vec![pointer_button(entry, false)],
        vec![],
    ] {
        run_real_frame_ext(&ctx, &mut app, &mut frame, ev);
    }
    assert!(app.markd_ai_page_active(), "应进入 MarkdAI 页面");

    // 打开模型配置弹窗（手填空白草稿，避开磁盘上的真实 Key）。
    app.markd_ai_settings_draft = Some((
        markd_acp::markd_ai::MarkdAiSettings::default(),
        String::new(),
    ));
    app.markd_ai_settings_error = None;
    for _ in 0..3 {
        let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    // 弹窗里的 API Key 框（空值时显示 hint “sk-...”）。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn find_shape_text(shape: &egui::Shape, want: &str) -> Option<egui::Pos2> {
        match shape {
            egui::Shape::Text(t) if t.galley.text() == want => {
                Some(t.pos + t.galley.rect.size() * 0.5)
            }
            egui::Shape::Vec(v) => v.iter().find_map(|s| find_shape_text(s, want)),
            _ => None,
        }
    }
    let hint = shapes
        .iter()
        .rev()
        .find_map(|cs| find_shape_text(&cs.shape, "sk-..."))
        .expect("模型配置弹窗应画出 API Key 输入框（hint sk-...）");

    // 点进输入框（按下 / 松开在不同帧），随后真实键入。
    for ev in [
        vec![egui::Event::PointerMoved(hint)],
        vec![pointer_button(hint, true)],
        vec![pointer_button(hint, false)],
        vec![],
    ] {
        run_real_frame_ext(&ctx, &mut app, &mut frame, ev);
    }
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("sk-abc".into())],
    );
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.markd_ai_settings_draft
            .as_ref()
            .expect("弹窗草稿应仍在")
            .1,
        "sk-abc",
        "API Key 输入框应接受键盘输入"
    );

    // 粘贴事件（剪贴板快捷键标准化后补发的就是它）。
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Paste("-pasted".into())],
    );
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.markd_ai_settings_draft
            .as_ref()
            .expect("弹窗草稿应仍在")
            .1,
        "sk-abc-pasted",
        "API Key 输入框应接受粘贴"
    );
}
