use super::harness::*;
use super::*;

/// 自动保存判定：开关 / 有修改 / 已落盘 三个条件缺一不可。
#[test]
fn autosave_requires_enabled_dirty_and_path() {
    assert!(should_autosave(true, true, true));
    assert!(!should_autosave(false, true, true));
    assert!(!should_autosave(true, false, true), "没改过不该写盘");
    assert!(
        !should_autosave(true, true, false),
        "未命名文档没有路径，不该自动写盘"
    );
}

/// 间隔判定：未到点不存、到点存；间隔下限 5 秒；时钟回拨不触发。
#[test]
fn autosave_interval_gate() {
    assert!(!autosave_due(19, 0, 20));
    assert!(autosave_due(20, 0, 20));
    assert!(autosave_due(1000, 20, 20));
    // 配置被改成 0 也至少等 5 秒，否则等于每帧写盘
    assert!(!autosave_due(4, 0, 0));
    assert!(autosave_due(5, 0, 0));
    assert!(!autosave_due(5, 100, 20), "时钟回拨时不该误触发");
}

/// 退出拦截：只有「有未保存修改 + 真的在关闭 + 未选择不保存」才弹确认框。
#[test]
fn exit_confirm_gate() {
    assert!(needs_exit_confirm(false, true, 1));
    assert!(
        !needs_exit_confirm(true, true, 1),
        "已选过「不保存」应直接放行"
    );
    assert!(!needs_exit_confirm(false, false, 1), "没点关闭不该弹窗");
    assert!(!needs_exit_confirm(false, true, 0), "没有未保存修改不弹窗");
}

/// 退出批量保存：已命名的脏标签原地写回，未命名的写到刚选的路径；
/// 没有修改的标签不碰磁盘；写完后脏标记清掉。
#[test]
fn write_dirty_tabs_writes_only_dirty_ones() {
    let dir = std::env::temp_dir().join(format!("markd-exit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let a = dir.join("a.md");
    let b = dir.join("b.md");
    let c = dir.join("untouched.md");
    let mut tabs = vec![
        dirty_tab("旧 A", "新 A", Some(a.clone())),
        dirty_tab("旧 B", "新 B", None),
        clean_tab("干净", c.clone()),
    ];
    let paths = vec![Some(a.clone()), Some(b.clone()), Some(c.clone())];
    let written = write_dirty_tabs(&mut tabs, &paths).unwrap();
    assert_eq!(written, vec![a.clone(), b.clone()]);
    assert_eq!(std::fs::read_to_string(&a).unwrap(), "新 A");
    assert_eq!(std::fs::read_to_string(&b).unwrap(), "新 B");
    assert!(!c.exists(), "没改过的标签不该被写盘");
    assert!(!tabs[0].state.as_ref().unwrap().doc.dirty);
    assert!(!tabs[1].state.as_ref().unwrap().doc.dirty);
    assert_eq!(tabs[1].path, Some(b), "未命名标签保存后应记住路径");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 没拿到路径（用户取消）的标签保持脏状态，下一次还得提示保存。
#[test]
fn write_dirty_tabs_skips_tabs_without_path() {
    let mut tabs = vec![dirty_tab("旧 B", "新 B", None)];
    let written = write_dirty_tabs(&mut tabs, &[None]).unwrap();
    assert!(written.is_empty());
    assert!(
        tabs[0].state.as_ref().unwrap().doc.dirty,
        "没有路径时不该清掉脏标记"
    );
}

/// 连续新建的未命名标签，默认名按「新建标签页一/二/三」递增，
/// 关掉旧的再建也不复用序号（避免两个标签同名）。
#[test]
fn untitled_tabs_get_increasing_default_names() {
    let mut app = test_app();
    assert!(app.tabs.is_empty());
    app.new_document();
    assert_eq!(app.tab_display_label(0), "新建标签页一");
    app.new_document();
    assert_eq!(app.tab_display_label(0), "新建标签页一");
    assert_eq!(app.tab_display_label(1), "新建标签页二");
    app.close_tab(1);
    app.new_document();
    assert_eq!(
        app.tab_display_label(1),
        "新建标签页三",
        "序号不应复用已关闭的标签"
    );
}

/// 活动标签要和下方页面「一体化」（Chrome 式新标签页）：胶囊用内容区底色
/// （theme.bg）填充并向下延伸到标题栏底缘，而不是一块悬空的灰色药丸。
#[test]
fn active_tab_chip_merges_with_content_below() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document(); // 开一个「新建标签页一」，标签条随即出现。
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);

    let label = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "新建标签页一" => Some(t.pos.x),
            _ => None,
        })
        .expect("标题栏应有「新建标签页一」标签");

    // 同一列上必须有一块 theme.bg 矩形填充，且底缘一直铺到标题栏底部。
    let has_bg_strip = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Rect(r) => {
            r.fill == app.theme.bg
                && r.rect.min.x <= label
                && r.rect.max.x >= label
                && r.rect.min.y < 20.0
                && r.rect.max.y >= TITLEBAR_HEIGHT - 0.5
        }
        _ => false,
    });
    assert!(
        has_bg_strip,
        "活动标签应有延伸到标题栏底缘的 theme.bg 填充（一体化画法）"
    );

    // Chrome 式底角过渡：主体顶角圆、底边平直贴住标题栏底缘（sw/se = 0），
    // 底部两侧另用外鼓的凹弧补片延伸出标签宽度，与下方同色功能栏连成一体。
    let chip = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) => (r.fill == app.theme.bg
                && r.rect.min.x <= label
                && r.rect.max.x >= label
                && r.rect.min.y < 20.0
                && r.rect.max.y >= TITLEBAR_HEIGHT - 0.5)
                .then_some(r.rect),
            _ => None,
        })
        .expect("活动标签主体应贴到标题栏底缘");
    let has_top_rounded = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Rect(r) => {
            r.fill == app.theme.bg
                && r.rect == chip
                && r.corner_radius.nw > 0
                && r.corner_radius.ne > 0
        }
        _ => false,
    });
    assert!(has_top_rounded, "活动标签顶角应为圆角");
    let fillets: Vec<&egui::epaint::PathShape> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Path(p)
                if p.fill == app.theme.bg
                    && p.points
                        .iter()
                        .any(|pt| (pt.y - TITLEBAR_HEIGHT).abs() < 0.5)
                    && p.points
                        .iter()
                        .any(|pt| pt.x < chip.left() - 1.0 || pt.x > chip.right() + 1.0) =>
            {
                Some(p)
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        fillets.len(),
        2,
        "活动标签底部左右应各有一块外鼓圆角过渡补片，与下方功能栏无缝相接"
    );
    assert!(
        fillets
            .iter()
            .any(|p| p.points.iter().any(|pt| pt.x < chip.left() - 1.0))
    );
    assert!(
        fillets
            .iter()
            .any(|p| p.points.iter().any(|pt| pt.x > chip.right() + 1.0))
    );
}

/// Front Matter 必须落在文档第一行：它只有在文件开头才会被解析成元数据。
/// 以前它跟别的模板一样走「插在活动块后面」，光标停在正文中间时点按钮，
/// 生成的是两行 `---` 夹一行 yaml 的普通文本（甚至被当成分隔线）。
#[test]
fn front_matter_always_inserts_at_document_start() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("第一段\n\n第二段\n\n第三段", None);
    app.home = false;
    let last = app.doc.blocks.len() - 1;
    app.editor.active = last;
    app.editor.last_cursor = 2;
    let before = app.doc.source().to_string();

    // 新版行为：点击「元数据」先打开编辑弹窗，不立刻改文档。
    app.execute(Command::FrontMatter, &ctx);
    let modal = app.yfm_modal.as_ref().expect("应打开元数据弹窗");
    assert!(!modal.editing, "没有 Front Matter 时应是插入模式");
    assert_eq!(app.doc.source(), before, "提交前文档不应被修改");

    let st = modal.state.clone();
    app.commit_yfm(&ctx, false, &st);
    assert!(
        matches!(app.doc.blocks[0], crate::ast::Block::FrontMatter { .. }),
        "插到文档最前面的必须是 FrontMatter 块，实际 {:?}",
        app.doc.blocks[0]
    );
    assert!(
        app.doc.source().starts_with("---\ntitle: "),
        "Front Matter 必须在文件第一行，实际 {:?}",
        app.doc.source()
    );
    for para in ["第一段", "第二段", "第三段"] {
        assert!(app.doc.source().contains(para), "{para} 应保留");
    }
    assert_eq!(app.editor.active, 0, "提交后视图应落在 Front Matter 卡片");

    // 已有 Front Matter 时再次打开：进入编辑模式，提交不重复插入。
    let inserted = app.doc.source();
    app.execute(Command::FrontMatter, &ctx);
    let modal = app.yfm_modal.as_ref().expect("已有元数据也应打开弹窗");
    assert!(modal.editing);
    let mut st = modal.state.clone();
    st.title = "改过的标题".to_string();
    app.commit_yfm(&ctx, true, &st);
    assert_eq!(
        app.doc
            .blocks
            .iter()
            .filter(|b| matches!(b, crate::ast::Block::FrontMatter { .. }))
            .count(),
        1,
        "已有 Front Matter 时不应再插一段"
    );
    assert!(
        app.doc.source().contains("title: \"改过的标题\""),
        "编辑应写回已有块"
    );
    assert_ne!(app.doc.source(), inserted);
}

/// 关闭有未保存修改的标签页：先弹主题化「是否保存」确认窗，不直接丢弃；
/// 点「不保存」后确认关闭，点「取消」则保留标签。
#[test]
fn closing_dirty_tab_asks_before_discarding() {
    fn text_center(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, p: egui::Pos2) {
        let mk = |pressed: bool| egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![mk(true)],
            vec![mk(false)],
        ] {
            run_frame_with_windows(ctx, app, ev);
        }
        for _ in 0..2 {
            run_frame_with_windows(ctx, app, vec![]);
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.doc.edit_block(0, "写了点内容");
    app.doc.dirty = true;
    app.on_changed();

    // 点关闭：不能直接删标签，应先挂起待确认。
    app.close_tab(0);
    assert_eq!(app.tabs.len(), 1, "有未保存修改时不能直接关闭标签");
    assert_eq!(app.close_tab_confirm, Some(0));

    // 弹窗 Area 首帧用于定尺寸，第二帧后形状稳定。
    run_frame_with_windows(&ctx, &mut app, vec![]);
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    assert!(
        text_center(&shapes, "是否保存修改？").is_some(),
        "应弹出确认标题"
    );
    assert!(text_center(&shapes, "保存").is_some());
    assert!(text_center(&shapes, "不保存").is_some());
    assert!(text_center(&shapes, "取消").is_some());

    // 先点「取消」：标签保留、弹窗收起。
    let cancel = text_center(&shapes, "取消").expect("应有取消按钮");
    click(&ctx, &mut app, cancel);
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.close_tab_confirm, None);

    // 再次点关闭并选择「不保存」：标签关闭并回到首页。
    app.close_tab(0);
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let discard = text_center(&shapes, "不保存").expect("应有不保存按钮");
    click(&ctx, &mut app, discard);
    assert!(app.tabs.is_empty(), "选择不保存后标签应关闭");
    assert_eq!(app.close_tab_confirm, None);
    assert!(app.home);
}
