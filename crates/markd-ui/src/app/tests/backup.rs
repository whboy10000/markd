use super::harness::*;
use super::*;

fn temp_backup_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("markd-backup-ui-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn save_records_versions_and_window_lists_previews_without_rewriting_disk() {
    let dir = temp_backup_dir("save-list");
    let backup_root = dir.join("backup-root");
    let file = dir.join("doc.md");
    let mut app = test_app();
    app.backup.enable_with_root(&backup_root).unwrap();

    app.doc = Document::new("v1 初稿\n", Some(file.clone()));
    let v1 = app.doc.source();
    app.save_to(file.clone());
    assert!(
        app.backup.last_error_for_test().is_none(),
        "首次保存应成功备份"
    );

    app.doc.set_source("v2 修改\n");
    let v2 = app.doc.source();
    app.save_to(file.clone());
    assert!(app.backup.last_error_for_test().is_none());
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        v2,
        "保存后磁盘应为最新内容"
    );

    // 命令入口只打开窗口，不额外制造新版本。
    let ctx = egui::Context::default();
    app.execute(Command::Snapshot, &ctx);
    assert!(app.backup.open);
    assert_eq!(
        app.backup.version_numbers_for_test(),
        vec![2, 1],
        "窗口应按时间倒序列出版本"
    );
    assert_eq!(
        app.backup.preview_for_test(),
        Some(v2.as_str()),
        "默认预览最新版本"
    );

    // 选择旧版本只读预览，不改磁盘文件。
    let old = app.backup.select_for_test(1).unwrap();
    assert_eq!(old, v1);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), v2);
    assert_eq!(app.backup.version_numbers_for_test(), vec![2, 1]);

    // 窗口在真实 egui 帧里完整画一遍（列表 + 预览 + 底部动作区），没有点击恢复时不应误触发。
    let theme = app.theme.clone();
    let render_ctx = egui::Context::default();
    let mut out = render_ctx.run_ui(Default::default(), |ctx| {
        assert!(app.backup.show(ctx, &theme).is_none());
    });
    out.textures_delta.clear();
    assert!(app.backup.open, "渲染一帧不应关闭窗口");

    // 重复保存相同内容触发内容哈希去重，不产生新版本。
    app.save_to(file.clone());
    assert_eq!(app.backup.version_numbers_for_test(), vec![2, 1]);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn opening_unsaved_document_shows_empty_state_without_error() {
    let dir = temp_backup_dir("unsaved");
    let mut app = test_app();
    app.backup
        .enable_with_root(&dir.join("backup-root"))
        .unwrap();
    app.doc = Document::new("未保存内容", None);
    app.backup.open_for_doc(&app.doc);
    assert!(app.backup.open);
    assert!(app.backup.version_numbers_for_test().is_empty());
    assert!(app.backup.store_error_for_test().is_none());
    assert!(app.backup.preview_for_test().is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_save_appends_a_version_in_order() {
    let dir = temp_backup_dir("order");
    let backup_root = dir.join("backup-root");
    let file = dir.join("doc.md");
    let mut app = test_app();
    app.backup.enable_with_root(&backup_root).unwrap();
    app.doc = Document::new("第一版", Some(file.clone()));

    for i in 1..=4 {
        app.doc
            .set_source(&format!("第 {i} 版内容，用于验证版本链。"));
        app.save_to(file.clone());
        assert!(
            app.backup.last_error_for_test().is_none(),
            "第 {i} 次保存备份应成功"
        );
    }
    app.backup.open_for_doc(&app.doc);
    assert_eq!(app.backup.version_numbers_for_test(), vec![4, 3, 2, 1]);
    assert_eq!(
        app.backup.preview_for_test(),
        Some("第 4 版内容，用于验证版本链。")
    );
    assert_eq!(
        app.backup.select_for_test(2).as_deref(),
        Some("第 2 版内容，用于验证版本链。")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn restore_only_updates_buffer_and_saving_creates_new_version() {
    let dir = temp_backup_dir("restore");
    let backup_root = dir.join("backup-root");
    let file = dir.join("doc.md");
    let mut app = test_app();
    app.backup.enable_with_root(&backup_root).unwrap();
    app.doc = Document::new("版本一\n", Some(file.clone()));
    app.save_to(file.clone());
    app.doc.set_source("版本二\n");
    app.save_to(file.clone());
    assert!(
        app.backup.version_numbers_for_test().is_empty(),
        "窗口未打开时不缓存旧列表"
    );

    app.backup.open_for_doc(&app.doc);
    assert_eq!(app.backup.version_numbers_for_test(), vec![2, 1]);
    let restored = app.backup.select_for_test(1).unwrap();
    assert_eq!(restored, "版本一\n");

    let ctx = egui::Context::default();
    app.apply_backup_restore(
        &ctx,
        crate::app::dialogs::backup::RestoreRequest {
            version_no: 1,
            content: restored,
        },
    );
    assert_eq!(app.doc.source(), "版本一\n", "恢复应写入编辑器缓冲区");
    assert!(app.doc.dirty, "恢复后应标记为未保存，等待用户确认保存");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "版本二\n",
        "恢复不能直接覆盖磁盘文件"
    );
    assert_eq!(
        app.backup.version_numbers_for_test(),
        vec![2, 1],
        "恢复本身不应新增版本"
    );

    // 用户确认保存后，磁盘更新，同时备份链路追加版本 #3，历史链保留。
    app.save_to(file.clone());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "版本一\n");
    app.backup.open_for_doc(&app.doc);
    assert_eq!(app.backup.version_numbers_for_test(), vec![3, 2, 1]);
    assert_eq!(app.backup.select_for_test(2).as_deref(), Some("版本二\n"));
    let _ = std::fs::remove_dir_all(&dir);
}
