use super::harness::*;
use super::*;

/// 书签弹窗：有书签、选中项时能完整渲染一帧（不崩、不借用冲突）。
#[test]
fn bookmark_dialog_renders_with_bookmarks_and_selected() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new(
        "第一段<a id=\"markd-bookmark-1\"></a>\n\n第二段<a id=\"markd-bookmark-2\"></a>",
        None,
    );
    app.open_bookmark_dialog(Some("markd-bookmark-2".to_string()));
    let shapes = run_frame_with_windows(&ctx, &mut app, Vec::new());
    assert!(!shapes.is_empty(), "书签弹窗应画出内容");
    assert!(app.bookmark_dialog.open);
}

/// 打开文章后右上角浮卡只出现 4.5s：pending 消耗一次后到点自动清除。
#[test]
fn bookmark_tip_shows_on_open_and_hides_after_timeout() {
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(
        egui::RawInput {
            time: Some(1.0),
            ..Default::default()
        },
        |_root| {},
    );
    out.textures_delta.clear();
    let mut app = test_app();
    app.doc = Document::new("正文<a id=\"markd-bookmark-1\"></a>", None);
    app.bookmark_tip_pending = true;
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0));
    let ctx2 = ctx.clone();
    let mut out = ctx.run_ui(
        egui::RawInput {
            time: Some(2.0),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        },
        |_root| app.bookmark_tip_overlay(&ctx2, rect),
    );
    out.textures_delta.clear();
    assert!(!app.bookmark_tip_pending);
    assert!(app.bookmark_tip_until.is_some());
    let ctx3 = ctx.clone();
    let mut out = ctx.run_ui(
        egui::RawInput {
            time: Some(7.0),
            ..Default::default()
        },
        |_root| app.bookmark_tip_overlay(&ctx3, rect),
    );
    out.textures_delta.clear();
    assert!(app.bookmark_tip_until.is_none(), "4.5s 后浮卡应自动消失");
}

/// 书签浮卡只对「打开的、确实带书签的文档」弹出：
/// 首页新建 / 标签栏新建空白标签不弹，打开普通有内容但无书签的文档不弹，
/// 有书签的文档（含拖入）才弹，空文件不弹，切标签不弹。
#[test]
fn bookmark_tip_only_pops_for_opened_documents_with_bookmarks() {
    let mut app = test_app();
    // 1) 首页新建空白文档：不弹。
    app.home = true;
    app.new_document();
    assert!(
        !app.bookmark_tip_pending,
        "首页新建空白文档不应弹出书签浮卡"
    );
    // 2) 标签栏新建按钮（同样走 new_document）：不弹。
    app.new_document();
    assert!(
        !app.bookmark_tip_pending,
        "标签栏新建空白标签不应弹出书签浮卡"
    );

    // 3) 切标签：不弹。
    app.switch_tab(0);
    assert!(!app.bookmark_tip_pending, "切换标签不应重新弹出书签浮卡");

    let pid = std::process::id();
    let plain = std::env::temp_dir().join(format!("markd-bm-plain-{pid}.md"));
    let bookmarked = std::env::temp_dir().join(format!("markd-bm-bookmarked-{pid}.md"));
    let empty = std::env::temp_dir().join(format!("markd-bm-empty-{pid}.md"));
    std::fs::write(&plain, "# 有内容的文档\n\n正文").unwrap();
    std::fs::write(
        &bookmarked,
        "# 带书签的文档\n\n正文<a id=\"markd-bookmark-1\"></a>",
    )
    .unwrap();
    std::fs::write(&empty, "").unwrap();

    // 4) 打开有内容但没有书签的文档：不弹。
    app.open_file(plain.clone());
    assert!(
        !app.bookmark_tip_pending,
        "普通文章没有书签时不应弹出书签浮卡"
    );
    assert!(!app.home);

    // 5) 打开带书签的文档：弹。
    app.open_file(bookmarked.clone());
    assert!(app.bookmark_tip_pending, "打开带书签的文档应弹出书签浮卡");

    // 6) 打开空文件：不弹。
    app.bookmark_tip_pending = false;
    app.open_file(empty.clone());
    assert!(!app.bookmark_tip_pending, "打开空文件不应弹出书签浮卡");

    let _ = std::fs::remove_file(&plain);
    let _ = std::fs::remove_file(&bookmarked);
    let _ = std::fs::remove_file(&empty);
}

fn shape_has_fill(shapes: &[egui::epaint::ClippedShape], fill: egui::Color32) -> bool {
    shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Rect(r) => r.fill == fill,
        _ => false,
    })
}

fn shape_has_stroke(shapes: &[egui::epaint::ClippedShape], stroke: egui::Color32) -> bool {
    shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Rect(r) => r.stroke.color == stroke,
        _ => false,
    })
}

/// 书签弹窗与卡片背景、强调色跟随主题：浅/深主题与自定义强调色都不出现旧暖橙色。
#[test]
fn bookmark_dialog_uses_theme_surface_and_accent() {
    use crate::theme::{ColorOverrides, Theme, ThemeKind};

    fn dialog_shapes(theme: Theme) -> Vec<egui::epaint::ClippedShape> {
        let ctx = egui::Context::default();
        let mut frame = eframe::Frame::_new_kittest();
        let mut app = test_app();
        app.home = false;
        app.theme = theme;
        app.doc = Document::new(
            "第一段<a id=\"markd-bookmark-1\"></a>\n\n第二段<a id=\"markd-bookmark-2\"></a>",
            None,
        );
        app.open_bookmark_dialog(Some("markd-bookmark-2".to_string()));
        let mut shapes = Vec::new();
        // 跑满 Window 淡入动画（默认约 0.2s），避免半透明预乘色干扰颜色断言。
        for _ in 0..40 {
            shapes = run_real_frame_ext(&ctx, &mut app, &mut frame, Vec::new()).0;
        }
        shapes
            .into_iter()
            .filter(|cs| !matches!(cs.shape, egui::Shape::Noop))
            .collect()
    }

    for kind in [ThemeKind::Light, ThemeKind::Dark] {
        let theme = Theme::get(kind);
        let shapes = dialog_shapes(theme.clone());
        assert!(shape_has_fill(&shapes, theme.bg), "卡片底色应等于 theme.bg");
        assert!(
            shape_has_fill(&shapes, theme.code_bg),
            "当前位置内盒底色应等于 theme.code_bg"
        );
        assert!(
            shape_has_stroke(&shapes, theme.bookmark_color()),
            "选中书签描边应使用书签紫色 theme.bookmark_color()"
        );
        assert!(
            !shape_has_stroke(&shapes, theme.accent),
            "书签弹窗不应退回偏蓝的默认 theme.accent"
        );
        assert!(
            !shape_has_fill(&shapes, egui::Color32::from_rgb(255, 252, 248)),
            "浅色弹窗不应再出现旧奶油底色 #FFFCF8"
        );
    }

    // 即使用户把通用强调色改成别的颜色，书签界面也保持紫色主题，
    // 不再被偏蓝 / 任意 accent 覆盖回旧配色。
    let blue = egui::Color32::from_rgb(37, 99, 235);
    let theme = Theme::get_with_overrides(
        ThemeKind::Light,
        &ColorOverrides {
            accent: Some([blue.r(), blue.g(), blue.b()]),
            ..Default::default()
        },
    );
    let purple = theme.bookmark_color();
    let shapes = dialog_shapes(theme);
    assert!(
        shape_has_stroke(&shapes, purple),
        "书签选中态应保持紫色主题"
    );
    assert!(
        !shape_has_stroke(&shapes, blue),
        "书签弹窗不应被自定义蓝色 accent 覆盖"
    );
}

/// 书签标记右键菜单：「删除书签」点击后从文档移除标签并关闭菜单；
/// 「管理书签」保持原有弹窗入口可用。
#[test]
fn bookmark_context_menu_deletes_bookmark_and_closes() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("前<a id=\"markd-bookmark-1\"></a>后", None);
    let pos = egui::pos2(80.0, 100.0);
    app.bookmark_ctx_menu = Some(("markd-bookmark-1".to_string(), pos));
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));

    let frame = |app: &mut MarkdApp, events: Vec<egui::Event>| {
        let ctx2 = ctx.clone();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |_root| app.bookmark_context_menu(&ctx2),
        );
        out.textures_delta.clear();
    };

    // 第一帧让菜单完成布局与命中注册，再从实际菜单矩形取「删除书签」行中心：
    // 删除项是最后一行（高 30），离菜单底边只剩 6px 内边距。
    frame(&mut app, Vec::new());
    let menu_rect = ctx
        .memory(|m| m.area_rect(egui::Id::unique("bookmark_ctx_menu")))
        .expect("右键菜单应完成布局");
    assert!(app.bookmark_ctx_menu.is_some());
    let delete_center = egui::pos2(menu_rect.center().x, menu_rect.bottom() - 6.0 - 15.0);
    frame(&mut app, vec![egui::Event::PointerMoved(delete_center)]);
    let button = |pressed: bool| {
        vec![egui::Event::PointerButton {
            pos: delete_center,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]
    };
    frame(&mut app, button(true));
    frame(&mut app, button(false));

    assert!(
        !app.doc.blocks[0].source().contains("markd-bookmark-1"),
        "点击删除后文档中不应再有该标签：{}",
        app.doc.blocks[0].source()
    );
    assert_eq!(app.status, "已删除书签");
    assert!(app.bookmark_ctx_menu.is_none(), "删除后菜单应关闭");
}

/// 真实点击编辑区定位光标后再点工具条「书签」：书签落在光标处、原有格式不丢，
/// 紫色书签标记要真的画出来，并弹出可见的「已插入书签」提示。
#[test]
fn toolbar_bookmark_inserts_at_real_caret_and_draws_marker() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("第一段普通文字\n\n第二段", None);
    app.on_changed();
    app.toolbar_tab = ToolbarTab::Insert;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = point_at(&shapes, "第一段普通文字", EDITOR_TOP, 4);
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let bp = toolbar_pos_for_test(&shapes, "书签");
    for ev in [
        vec![egui::Event::PointerMoved(bp)],
        vec![pointer_button(bp, true)],
        vec![pointer_button(bp, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.doc.source(),
        "第一段普<a id=\"markd-bookmark-1\"></a>通文字\n\n第二段",
        "书签应插在真实光标处，且不破坏原段落"
    );
    let bm = app.theme.bookmark_color();
    assert!(
        shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Rect(r) if r.fill == bm)),
        "插入后应画出主题紫色书签标记"
    );
    assert!(
        app.toast.as_ref().is_some_and(|(m, _)| m == "已插入书签"),
        "成功反馈应通过轻提示显示，旧状态栏已删除"
    );
}

/// 当前块是代码块等非文字块时，点「书签」不能毫无反应：
/// 在它后面补一段独立书签、把光标移过去，并画出标记 + 弹出轻提示。
#[test]
fn toolbar_bookmark_from_code_block_adds_visible_bookmark_paragraph() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("```rust\nfn main() {}\n```", None);
    app.on_changed();
    app.editor.active = 0;
    app.toolbar_tab = ToolbarTab::Insert;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let bp = toolbar_pos_for_test(&shapes, "书签");
    for ev in [
        vec![egui::Event::PointerMoved(bp)],
        vec![pointer_button(bp, true)],
        vec![pointer_button(bp, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.doc.blocks.len(), 2, "应在代码块后新增独立书签段");
    assert!(
        app.doc.blocks[0].source().contains("fn main() {}"),
        "代码块不能被改坏"
    );
    assert!(
        app.doc.blocks[1]
            .source()
            .contains("<a id=\"markd-bookmark-1\"></a>"),
        "第二块应是书签段落：{:?}",
        app.doc.blocks[1].source()
    );
    assert_eq!(app.editor.active, 1, "焦点应落到新书签段");
    let bm = app.theme.bookmark_color();
    assert!(
        shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Rect(r) if r.fill == bm)),
        "新书签段应画出主题紫色书签标记"
    );
    assert!(
        app.toast.as_ref().is_some_and(|(m, _)| m == "已插入书签"),
        "应弹出已插入书签提示"
    );
}

/// 空行插入书签：图标必须与当前行高亮带 / 光标垂直居中，
/// 不能因为整行只有 0.1px 透明书签标签而顶到行首。
#[test]
fn empty_line_bookmark_icon_aligns_with_caret_line() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("", None);
    app.on_changed();
    app.toolbar_tab = ToolbarTab::Insert;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let bp = toolbar_pos_for_test(&shapes, "书签");
    for ev in [
        vec![egui::Event::PointerMoved(bp)],
        vec![pointer_button(bp, true)],
        vec![pointer_button(bp, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..6 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let bm = app.theme.bookmark_color();
    let band = app.theme.line_highlight();
    let icon = shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Rect(r) if r.fill == bm && r.rect.height() <= 24.0 => Some(r.rect),
        _ => None,
    });
    let line = shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Rect(r) if r.fill == band && r.rect.width() > 200.0 => Some(r.rect),
        _ => None,
    });
    assert!(icon.is_some() && line.is_some(), "应画出行书签与当前行底色");
    let icon = icon.unwrap();
    let line = line.unwrap();
    assert!(
        (icon.center().y - line.center().y).abs() <= 3.0,
        "书签图标应与当前行垂直居中：icon={icon:?} line={line:?}"
    );
}

/// 「我的书签」弹窗保持紧凑：头部字号与添加按钮收小，列表条目行高 42px
/// （原 58px），避免每个盒子过高、整窗松垮。
#[test]
fn bookmark_dialog_is_compact_and_readable() {
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new(
        "第一段<a id=\"markd-bookmark-1\"></a>\n\n第二段<a id=\"markd-bookmark-2\"></a>",
        None,
    );
    app.on_changed();
    app.open_bookmark_dialog(Some("markd-bookmark-2".to_string()));
    for _ in 0..8 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, Vec::new());
    }
    let shapes = run_real_frame_ext(&ctx, &mut app, &mut frame, Vec::new()).0;

    let title_size = shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text() == "我的书签" => {
            t.galley.job.sections.first().map(|s| s.format.font_id.size)
        }
        _ => None,
    });
    assert!(
        title_size.is_some_and(|s| s <= 15.5),
        "头部标题应收小，实际字号={title_size:?}"
    );

    let list_width = 440.0 - 28.0; // 窗口宽 440 - 左右各 14 内边距
    let item_heights: Vec<f32> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if (r.rect.width() - list_width).abs() < 1.0
                    && r.rect.height() >= 30.0
                    && r.rect.height() <= 60.0 =>
            {
                Some(r.rect.height())
            }
            _ => None,
        })
        .collect();
    assert!(
        item_heights.iter().any(|h| (*h - 42.0).abs() < 1.0),
        "列表条目应紧凑到 42px，实际={item_heights:?}"
    );
    assert!(
        !item_heights.iter().any(|h| (*h - 58.0).abs() < 1.0),
        "不应再出现旧的 58px 高条目：{item_heights:?}"
    );

    let add_h = shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text() == "＋ 添加书签" => {
            // 按钮 30px 高，文字中心应与按钮中心同高；这里只确认按钮矩形存在
            Some(t.galley.size().y)
        }
        _ => None,
    });
    assert!(add_h.is_some(), "应保留添加书签按钮");
}
