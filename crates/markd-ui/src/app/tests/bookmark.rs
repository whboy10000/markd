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
