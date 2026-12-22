use super::*;
use super::harness::*;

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
    assert!(
        app.bookmark_tip_until.is_none(),
        "4.5s 后浮卡应自动消失"
    );
}
