//! 锚点插入弹窗与锚点链接写入测试。
use super::super::harness::*;
use super::super::*;

#[test]
fn anchor_command_opens_dialog_with_heading_list() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("# 第一章\n\n正文 <a id=\"pin\"></a>\n\n## 小节 一", None);
    app.home = false;
    app.execute(Command::Anchor, &ctx);
    assert!(app.anchor_dialog.open, "命令应打开锚点弹窗");
    app.load_anchor_targets();
    let slugs: Vec<&str> = app
        .anchor_dialog
        .anchors
        .iter()
        .map(|a| a.slug.as_str())
        .collect();
    assert_eq!(
        slugs,
        vec!["第一章", "pin", "小节-一"],
        "锚点列表：{slugs:?}"
    );
    assert!(
        app.anchor_dialog.anchors[1].explicit,
        "手写 <a id> 要标成显式锚点"
    );
}
#[test]
fn anchor_dialog_inserts_github_style_link() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("# 第一章\n\n正文段落\n\n## 小节 一", None);
    app.home = false;
    // 光标停在正文段落末尾（active=2 是段落，块 1 是空行）。
    app.editor.active = 2;
    app.editor.last_cursor = app.doc.blocks[2].plain().chars().count();
    app.execute(Command::Anchor, &ctx);
    app.load_anchor_targets();
    let i = app
        .anchor_dialog
        .anchors
        .iter()
        .position(|a| a.slug == "小节-一")
        .expect("应列出二级标题");
    app.anchor_dialog.picked = Some(i);
    app.anchor_dialog.text.clear();
    app.confirm_anchor_dialog();
    assert!(
        app.doc.source().contains("[小节 一](#小节-一)"),
        "写入的链接要兼容 GitHub 的标题锚：{}",
        app.doc.source()
    );
    assert!(!app.anchor_dialog.open, "确认后弹窗关闭");
}
#[test]
fn anchor_dialog_custom_id_writes_node_and_link() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("正文段落", None);
    app.home = false;
    app.editor.active = 0;
    app.editor.last_cursor = app.doc.blocks[0].plain().chars().count();
    app.execute(Command::Anchor, &ctx);
    app.load_anchor_targets();
    app.anchor_dialog.custom = "我的锚点".to_string();
    app.anchor_dialog.insert_node = true;
    app.anchor_dialog.text = "跳到那里".to_string();
    app.confirm_anchor_dialog();
    let src = app.doc.source();
    assert!(
        src.contains("<a id=\"我的锚点\"></a>"),
        "应写入锚点节点：{src}"
    );
    assert!(
        src.contains("[跳到那里](#我的锚点)"),
        "应写入跳转链接：{src}"
    );
}
#[test]
fn anchor_dialog_renders_in_a_real_frame() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("# 第一章\n\n正文\n\n## 小节 一\n\n更多", None);
    app.home = false;
    app.execute(Command::Anchor, &ctx);
    app.toolbar_tab = ToolbarTab::Insert;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.anchor_dialog.open, "空转几帧后弹窗仍开着");
    assert!(
        !app.anchor_dialog.anchors.is_empty(),
        "渲染时也要把锚点列表加载好"
    );
    // 点一个标题（模拟用户单击列表项）后确认，链接要按该项生成。
    app.anchor_dialog.picked = Some(0);
    app.anchor_dialog.text.clear();
    app.confirm_anchor_dialog();
    assert!(
        app.doc.source().contains("(#第一章)"),
        "{}",
        app.doc.source()
    );
}
#[test]
fn anchor_dialog_reference_layout_renders_in_light_and_dark() {
    for kind in [ThemeKind::Light, ThemeKind::Dark] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.theme = Theme::get(kind);
        app.doc = Document::new("# 第一章 入门\n\n正文\n\n## 安装步骤\n\n### 子标题", None);
        app.home = false;
        app.execute(Command::Anchor, &ctx);
        app.toolbar_tab = ToolbarTab::Insert;
        let mut frame = eframe::Frame::_new_kittest();
        let mut shapes = Vec::new();
        for _ in 0..4 {
            let (s, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
            shapes = s;
        }
        assert_eq!(app.anchor_dialog.picked, Some(0), "默认选中第一个标题");

        let has_text = |needle: &str| {
            shapes.iter().any(
                |cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text().contains(needle)),
            )
        };
        for needle in [
            "插入锚点",
            "选择标题或自定义位置，生成通用的文档内跳转链接。",
            "目标文档",
            "本文档",
            "筛选标题",
            "目标标题",
            "个",
            "自定义锚点 ID",
            "优先",
            "显示文字",
            "可选",
            "同时写入锚点节点",
            "所选标题已自带锚点 ID，无需重复写入节点。",
            "Markdown 预览",
            "GitHub / Typora / VS Code",
            "导出 Markdown 后，可在支持标题锚点的编辑器中跳转。",
            "插入链接",
            "取消",
            "[第一章 入门](#第一章-入门)",
        ] {
            assert!(has_text(needle), "kind={kind:?} 弹窗应包含文案：{needle}");
        }
        // 列表容器为圆角 14、内容宽 592 的胶囊轨道。
        assert!(
            shapes
                .iter()
                .any(|cs| matches!(&cs.shape, egui::Shape::Rect(r)
                if (r.rect.width() - 592.0).abs() < 1.0 && r.corner_radius.nw == 14)),
            "应有参考页同尺寸（宽 592、圆角 14）的标题列表容器"
        );
        // 列表行标题与目标文档下拉按钮必须是实际主题文字色，不能是白字。
        let exact_text_color = |needle: &str| -> Color32 {
            shapes
                .iter()
                .rev()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) if t.galley.text() == needle => {
                        t.galley.job.sections.first().map(|sec| sec.format.color)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("kind={kind:?} 应画出独立文字 {needle}"))
        };
        let picked_title = exact_text_color("第一章 入门");
        assert_eq!(
            picked_title, app.theme.accent,
            "kind={kind:?} 选中的标题文字应为主题强调色，不能发白：actual={picked_title:?}"
        );
        assert_ne!(picked_title, Color32::WHITE);
        let doc_label = exact_text_color("本文档");
        assert_eq!(
            doc_label, app.theme.text,
            "kind={kind:?} 目标文档按钮文字应为主题正文色，不能发白：actual={doc_label:?}"
        );
        assert_ne!(doc_label, Color32::WHITE);
    }
}
#[test]
fn anchor_dialog_click_row_and_insert_button() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("# 第一章\n\n正文\n\n## 小节 二", None);
    app.home = false;
    app.execute(Command::Anchor, &ctx);
    let mut frame = eframe::Frame::_new_kittest();
    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (s, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let mut click_at = |ctx: &egui::Context,
                        app: &mut MarkdApp,
                        p: egui::Pos2,
                        shapes: &mut Vec<egui::epaint::ClippedShape>| {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            let (s, _) = run_real_frame_ext(ctx, app, &mut frame, ev);
            *shapes = s;
        }
        for _ in 0..2 {
            let (s, _) = run_real_frame_ext(ctx, app, &mut frame, vec![]);
            *shapes = s;
        }
    };
    let text_pos = |shapes: &[egui::epaint::ClippedShape], label: &str| {
        shapes
            .iter()
            .rev()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + t.galley.rect.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("应找到文字 {label}"))
    };

    app.anchor_dialog.custom = "temp".to_string();
    app.anchor_dialog.insert_node = true;
    let row_pos = text_pos(&shapes, "小节 二");
    click_at(&ctx, &mut app, row_pos, &mut shapes);
    let target_idx = app
        .anchor_dialog
        .anchors
        .iter()
        .position(|a| a.slug == "小节-二")
        .unwrap();
    assert_eq!(
        app.anchor_dialog.picked,
        Some(target_idx),
        "点击行后应选中该行"
    );
    assert!(
        app.anchor_dialog.custom.is_empty(),
        "点击标题行应清空自定义 ID"
    );

    let btn_pos = text_pos(&shapes, "插入链接");
    click_at(&ctx, &mut app, btn_pos, &mut shapes);
    assert!(!app.anchor_dialog.open, "点击插入链接后弹窗应关闭");
    assert!(
        app.doc.source().contains("[小节 二](#小节-二)"),
        "应按选中标题插入链接：{}",
        app.doc.source()
    );
}
#[test]
fn anchor_dialog_empty_headings_and_custom_id_preview() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("只有正文段落", None);
    app.home = false;
    app.execute(Command::Anchor, &ctx);
    let mut frame = eframe::Frame::_new_kittest();
    let mut shapes = Vec::new();
    for _ in 0..4 {
        let (s, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let has_text = |shapes: &[egui::epaint::ClippedShape], needle: &str| {
        shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text().contains(needle)))
    };
    assert!(has_text(&shapes, "当前文档还没有标题"));
    assert!(has_text(&shapes, "可在下方直接填写自定义锚点 ID"));
    assert!(has_text(&shapes, "请选择目标标题，或填写自定义锚点 ID"));
    assert_eq!(app.anchor_dialog.picked, None);

    // 输入自定义 ID + 勾选写入节点：确认后同时写入节点与链接。
    app.anchor_dialog.custom = "my-anchor".to_string();
    app.anchor_dialog.insert_node = true;
    app.anchor_dialog.text = "跳到此处".to_string();
    app.confirm_anchor_dialog();
    let src = app.doc.source();
    assert!(
        src.contains(r#"<a id="my-anchor"></a>"#),
        "应写入节点：{src}"
    );
    assert!(src.contains("[跳到此处](#my-anchor)"), "应写入链接：{src}");
}
#[test]
fn anchor_dialog_duplicate_node_not_written_twice() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new(r#"段落 <a id="dup"></a> 结尾"#, None);
    app.home = false;
    app.editor.active = 0;
    app.editor.last_cursor = 0;
    app.execute(Command::Anchor, &ctx);
    app.load_anchor_targets();
    app.anchor_dialog.custom = "dup".to_string();
    app.anchor_dialog.insert_node = true;
    app.confirm_anchor_dialog();
    let src = app.doc.source();
    assert_eq!(
        src.matches(r#"<a id="dup">"#).count(),
        1,
        "锚点节点不应重复：{src}"
    );
}
