//! 云盘页面拖入 Markdown 文件的三选一流程回归。

use super::harness::*;
use super::*;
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

fn temp_md(tag: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!(
        "markd-cloud-drop-{tag}-{}.md",
        std::process::id()
    ));
    std::fs::write(&path, "# 拖入云盘的文章\n\n正文内容").expect("临时 Markdown 应可写");
    path
}

fn open_cloud_page(app: &mut MarkdApp) {
    app.home = true;
    app.home_nav = crate::app::home::HOME_NAV_CLOUD;
    app.home_cloud_sub = crate::app::home::HOME_CLOUD_SUB_MARKD;
}

fn drop_file(ctx: &egui::Context, app: &mut MarkdApp, path: std::path::PathBuf) {
    use eframe::App as _;
    let mut frame = eframe::Frame::_new_kittest();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 800.0),
        )),
        dropped_files: vec![Arc::new(TestDroppedFile(path)) as _],
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |root| {
        let mut root = egui::Ui::new(
            root.ctx().clone(),
            egui::Id::unique("markd_cloud_drop_test_root"),
            egui::UiBuilder::new(),
        );
        app.ui(&mut root, &mut frame);
    });
    out.textures_delta.clear();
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

#[test]
fn dropping_markdown_on_cloud_page_offers_three_choices_and_opens_without_upload() {
    let path = temp_md("open");
    let ctx = egui::Context::default();
    let mut app = test_app();
    open_cloud_page(&mut app);
    let tabs_before = app.tabs.len();

    drop_file(&ctx, &mut app, path.clone());
    let dialog = app.cloud_drop_choice.as_ref().expect("云盘页拖入应弹出选择框");
    assert_eq!(dialog.paths, vec![path.clone()]);
    assert_eq!(app.tabs.len(), tabs_before, "选择前不应直接打开标签页");

    let _ = run_frame_with_windows(&ctx, &mut app, vec![]);
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    assert!(text_center(&shapes, "打开文件").is_some(), "应有打开选项");
    assert!(text_center(&shapes, "上传到云文档").is_some(), "应有仅上传选项");
    assert!(text_center(&shapes, "上传并打开").is_some(), "应有上传并打开选项");

    let open = text_center(&shapes, "打开文件").expect("打开选项应可点击");
    click(&ctx, &mut app, open);
    assert!(app.cloud_drop_choice.is_none(), "选择后弹窗应关闭");
    assert_eq!(app.tabs.len(), tabs_before + 1, "应作为新标签打开本地文件");
    assert!(!app.home, "打开文档后应离开首页云盘页");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn cloud_drop_choice_escape_cancels_without_opening() {
    let path = temp_md("cancel");
    let ctx = egui::Context::default();
    let mut app = test_app();
    open_cloud_page(&mut app);
    let tabs_before = app.tabs.len();
    app.cloud_drop_choice = Some(
        crate::app::dialogs::cloud_drop_choice::CloudDropDialog {
            paths: vec![path.clone()],
        },
    );
    let _ = run_frame_with_windows(&ctx, &mut app, vec![]);
    let _ = run_frame_with_windows(
        &ctx,
        &mut app,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert!(app.cloud_drop_choice.is_none(), "Esc 应关闭选择框");
    assert_eq!(app.tabs.len(), tabs_before, "取消不应打开标签页");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn upload_only_choice_does_not_open_and_upload_open_opens_then_starts_upload() {
    let path = temp_md("upload");
    let ctx = egui::Context::default();
    let mut app = test_app();
    open_cloud_page(&mut app);
    let tabs_before = app.tabs.len();

    app.cloud_drop_choice = Some(
        crate::app::dialogs::cloud_drop_choice::CloudDropDialog {
            paths: vec![path.clone()],
        },
    );
    let _ = run_frame_with_windows(&ctx, &mut app, vec![]);
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let upload_only = text_center(&shapes, "上传到云文档").expect("应有仅上传选项");
    click(&ctx, &mut app, upload_only);
    assert!(app.cloud_drop_choice.is_none());
    assert_eq!(app.tabs.len(), tabs_before, "仅上传不应打开编辑器标签");
    assert!(
        app.toast.is_some(),
        "未登录时点击仅上传应给出明确提示，而不是静默失败"
    );

    // 再次模拟拖入并选择「上传并打开」。
    app.home = true;
    app.home_nav = crate::app::home::HOME_NAV_CLOUD;
    app.home_cloud_sub = crate::app::home::HOME_CLOUD_SUB_MARKD;
    app.cloud_drop_choice = Some(
        crate::app::dialogs::cloud_drop_choice::CloudDropDialog {
            paths: vec![path.clone()],
        },
    );
    let _ = run_frame_with_windows(&ctx, &mut app, vec![]);
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let upload_open = text_center(&shapes, "上传并打开").expect("应有上传并打开选项");
    click(&ctx, &mut app, upload_open);
    assert!(app.cloud_drop_choice.is_none());
    assert_eq!(app.tabs.len(), tabs_before + 1, "上传并打开应打开本地标签页");
    assert!(!app.home, "打开文档后应离开首页");
    assert!(
        app.pending_notice
            .as_deref()
            .is_some_and(|n| n.contains("登录") || n.contains("就绪")),
        "未登录时仍应打开文档，同时提示上传未开始的原因"
    );
    let _ = std::fs::remove_file(&path);
}
