//! 表格插入轻弹窗与表格标题编辑测试。
use super::super::harness::*;
use super::super::*;

#[test]
fn table_insert_picker_sits_above_caret_and_grid_click_inserts_selected_size() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let mut src = String::new();
    for i in 0..12 {
        src.push_str(&format!("第{i}段文字\n\n"));
    }
    app.home = false;
    app.doc = Document::new(&src, None);
    app.editor.active = 10;
    app.editor.focus_req = Some(10);
    app.editor.last_cursor = 3;
    for _ in 0..6 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let caret = app
        .editor
        .caret_anchor
        .expect("编辑态聚焦后应记录光标屏幕矩形");

    app.open_table_dialog();
    for _ in 0..3 {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let popup = app.table_picker_rect.expect("插入表格轻弹窗应有卡片矩形");
    assert!(
        popup.width() < 300.0 && popup.height() < 400.0,
        "插入表格应是紧凑小弹窗，实际 {popup:?}"
    );
    assert!(
        popup.bottom() <= caret.top() - 4.0,
        "轻弹窗应悬停在光标上方：popup={popup:?}, caret={caret:?}"
    );
    assert!(
        (popup.center().x - caret.center().x).abs() < 140.0,
        "轻弹窗应横向贴近光标：popup={popup:?}, caret={caret:?}"
    );

    // 网格位置：弹窗内边距 12 + 头部 26 + 间距 8 + 标题框 30 + 间距 8。
    let grid_left = popup.left() + 12.0;
    let grid_top = popup.top() + 12.0 + 26.0 + 8.0 + 30.0 + 8.0;
    let stride = 17.0 + 4.0;
    // 悬停第 5 行第 4 列（行列从 1 开始）并点击：应插入 5 行（含表头）× 4 列。
    let cell = egui::pos2(
        grid_left + 3.0 * stride + 8.5,
        grid_top + 4.0 * stride + 8.5,
    );
    click_at(&ctx, &mut app, &mut frame, cell);
    assert!(!app.table_dialog, "点击网格后弹窗应关闭");
    let out = app.doc.source();
    let table_lines: Vec<&str> = out
        .lines()
        .filter(|l| l.trim_start().starts_with('|'))
        .collect();
    assert_eq!(table_lines.len(), 6, "应生成表头 + 5 行数据：{out}");
    assert_eq!(
        table_lines[0].matches("标题").count(),
        4,
        "表头应有 4 列：{out}"
    );
}
#[test]
fn table_insert_picker_is_compact_and_enter_inserts_default_table() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("前文", None);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    app.open_table_dialog();
    let mut shapes = Vec::new();
    for _ in 0..3 {
        let (s, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = s;
    }
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    for want in ["插入表格", "行", "列", "4 行 × 3 列", "插入"] {
        assert!(
            labels.iter().any(|s| s == want),
            "插入表格轻弹窗缺少「{want}」：{labels:?}"
        );
    }
    for old in [
        "选择行数与列数；标题可选，留空则只插入纯表格，不生成标题或占位文字。",
        "取消",
        "确定",
    ] {
        assert!(
            !labels.iter().any(|s| s == old),
            "新轻弹窗不应再出现旧弹窗文案「{old}」"
        );
    }
    let popup = app.table_picker_rect.expect("轻弹窗应有卡片矩形");
    assert!(popup.width() < 300.0, "轻弹窗应保持紧凑宽度：{popup:?}");

    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![enter]);
    assert!(!app.table_dialog, "Enter 后弹窗应关闭");
    let src = app.doc.source();
    let table_lines: Vec<&str> = src
        .lines()
        .filter(|l| l.trim_start().starts_with('|'))
        .collect();
    assert_eq!(table_lines.len(), 5, "默认应生成表头 + 3 行数据：{src}");
    assert_eq!(
        table_lines[0].matches("标题").count(),
        3,
        "表头应有 3 列：{src}"
    );
    assert!(
        table_lines[1].replace(' ', "").contains("---"),
        "第二行应为分隔行：{src}"
    );
}
#[test]
fn table_caption_insert_edit_remove_roundtrip() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("前文", None);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    // 1) 留空插入：不生成标题行。
    app.open_table_dialog();
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![enter.clone()]);
    let src = app.doc.source();
    assert!(!src.contains(": "), "留空不应插入标题：{src}");

    // 2) 填写标题插入。
    app.open_table_dialog();
    app.table_caption_text = "  核心 交付  ".to_string();
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![enter.clone()]);
    let idx = app
        .doc
        .blocks
        .iter()
        .rposition(|b| matches!(b, crate::ast::Block::Table { .. }))
        .expect("应有一张表格");
    assert!(
        matches!(&app.doc.blocks[idx], crate::ast::Block::Table { caption, .. } if caption == "核心 交付"),
        "{:?}",
        app.doc.blocks[idx]
    );
    assert!(
        app.doc.source().contains(": 核心 交付\n"),
        "{}",
        app.doc.source()
    );

    // 3) 通过标题弹窗改名。
    app.table_caption_dialog = Some(crate::app::dialogs::table_dialog::TableCaptionDialogState {
        idx,
        text: "更新后的标题".to_string(),
        focus: true,
    });
    let (shapes, _) = {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![enter.clone()])
    };
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        labels.iter().any(|s| s == "编辑表格标题"),
        "应显示编辑标题弹窗：{labels:?}"
    );
    assert!(
        matches!(&app.doc.blocks[idx], crate::ast::Block::Table { caption, .. } if caption == "更新后的标题"),
        "{:?}",
        app.doc.blocks[idx]
    );

    // 4) 通过标题弹窗清空并确定：移除标题。
    app.table_caption_dialog = Some(crate::app::dialogs::table_dialog::TableCaptionDialogState {
        idx,
        text: String::new(),
        focus: true,
    });
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![enter]);
    assert!(app.table_caption_dialog.is_none(), "确定为空后弹窗应关闭");
    assert!(
        matches!(&app.doc.blocks[idx], crate::ast::Block::Table { caption, .. } if caption.is_empty()),
        "{:?}",
        app.doc.blocks[idx]
    );
    assert!(!app.doc.source().contains(": 更新后的标题"));
}
