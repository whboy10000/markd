use super::harness::*;
use super::*;

fn temp_backup_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("markd-backup-ui-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn backup_due_respects_interval_and_zero_disables_timer() {
    assert!(!backup_due(10_000, 0, 0), "0 分钟表示关闭定时备份");
    assert!(!backup_due(299, 0, 5), "不足 5 分钟不应触发备份");
    assert!(backup_due(300, 0, 5), "满 5 分钟应触发备份");
    assert!(
        !backup_due(130 * 60, 0, 180),
        "180 分钟间隔不能按旧的 120 分钟上限提前触发"
    );
    assert!(backup_due(180 * 60, 0, 180), "满 180 分钟应触发");
    assert!(
        !backup_due(719 * 60 - 1, 0, 999),
        "超过 719 分钟按 719 分钟封顶"
    );
    assert!(backup_due(719 * 60, 0, 999), "封顶 719 分钟后应触发备份");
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

fn all_texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

fn occurrences(shapes: &[egui::epaint::ClippedShape], name: &str) -> usize {
    shapes
        .iter()
        .filter(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text() == name))
        .count()
}

fn first_caret_center(shapes: &[egui::epaint::ClippedShape]) -> Option<egui::Pos2> {
    shapes.iter().rev().find_map(|cs| match &cs.shape {
        egui::Shape::Path(path)
            if path.points.len() == 3 && path.fill.a() > 0 && path.stroke.width == 0.0 =>
        {
            let sum = path
                .points
                .iter()
                .fold(egui::Pos2::ZERO, |a, p| a + p.to_vec2());
            Some(egui::pos2(sum.x / 3.0, sum.y / 3.0))
        }
        _ => None,
    })
}

/// 备份中心窗口：按原型显示顶栏、左栏本地备份文档与折叠历史、右栏占位卡片。
#[test]
fn backup_center_shows_documents_and_collapsible_history() {
    let dir = temp_backup_dir("center-view");
    let backup_root = dir.join("backup-root");
    let file = dir.join("doc.md");
    let mut app = test_app();
    app.home = false;
    app.backup.enable_with_root(&backup_root).unwrap();
    app.doc = Document::new("第一版正文\n", Some(file.clone()));
    app.save_to(file.clone());
    app.doc.set_source("第二版正文\n");
    app.save_to(file.clone());
    app.backup.open_for_doc(&app.doc);

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts = all_texts(&shapes);
    for expected in [
        "备份中心",
        "本地备份",
        "本地备份设置",
        "全选",
        "大小",
        "备份时间",
        "doc.md",
        "深色|浅色",
    ] {
        assert!(
            expected == "深色|浅色"
                && (texts.iter().any(|t| t == "深色") || texts.iter().any(|t| t == "浅色"))
                || texts.iter().any(|t| t == expected),
            "备份中心应显示「{expected}」，实际文本：{texts:?}"
        );
    }
    assert_eq!(
        occurrences(&shapes, "doc.md"),
        3,
        "父行 + 两条历史版本默认展开，应显示 3 行文件名：{texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|t| t == "1 KB" || t.ends_with(" B") || t.ends_with(" KB")),
        "历史版本行应显示大小：{texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.len() == 5 && t.contains(':')),
        "历史版本行应显示 HH:MM 时间：{texts:?}"
    );

    // 点击第一份文档的折叠箭头，历史子行应收起，只保留父行。
    let caret = first_caret_center(&shapes).expect("应绘制折叠箭头");
    click_at(&ctx, &mut app, &mut frame, caret);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(occurrences(&shapes, "doc.md"), 1, "点击箭头后应只显示父行");
    assert!(!app.backup.center.collapsed.is_empty());

    // 搜索过滤：关键字不匹配时显示空态提示。
    app.backup.center.search = "不存在的文档".to_string();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        all_texts(&shapes)
            .iter()
            .any(|t| t == "没有符合条件的备份文档"),
        "搜索无结果时应显示原型空态文案"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// 点击历史版本子行：只把旧内容恢复到编辑器缓冲区并关闭备份中心，不覆盖磁盘。
#[test]
fn backup_center_click_history_restores_buffer_without_rewriting_disk() {
    let dir = temp_backup_dir("center-restore");
    let backup_root = dir.join("backup-root");
    let file = dir.join("doc.md");
    let mut app = test_app();
    app.home = false;
    app.backup.enable_with_root(&backup_root).unwrap();
    app.doc = Document::new("旧版本正文\n", Some(file.clone()));
    let v1 = app.doc.source();
    app.save_to(file.clone());
    app.doc.set_source("最新版本正文\n");
    let v2 = app.doc.source();
    app.save_to(file.clone());
    app.backup.open_for_doc(&app.doc);

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 最靠下的一条子行是最旧版本 #1。
    let old_row = all_text_center(&shapes, "doc.md").expect("应能定位旧版本历史子行");
    click_at(&ctx, &mut app, &mut frame, old_row);
    assert_eq!(app.doc.source(), v1, "点击历史版本应恢复旧内容到缓冲区");
    assert!(app.doc.dirty, "恢复后应标记未保存");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        v2,
        "恢复不能直接覆盖磁盘文件"
    );
    assert!(!app.backup.open, "恢复后应关闭备份中心窗口");

    let _ = std::fs::remove_dir_all(&dir);
}

/// 备份中心右上角「本地备份设置」打开原型样式的居中模态；点选关闭备份会更新状态栏。
#[test]
fn backup_center_settings_link_opens_modal_and_switches_off() {
    let dir = temp_backup_dir("center-settings");
    let backup_root = dir.join("backup-root");
    let file = dir.join("doc.md");
    let mut app = test_app();
    app.home = false;
    app.backup.enable_with_root(&backup_root).unwrap();
    app.doc = Document::new("正文\n", Some(file.clone()));
    app.save_to(file.clone());
    app.backup.open_for_doc(&app.doc);

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let link = all_text_center(&shapes, "本地备份设置").expect("备份中心应有本地备份设置入口");
    click_at(&ctx, &mut app, &mut frame, link);
    assert!(
        app.local_backup_settings.open,
        "点击链接应打开本地备份设置模态"
    );

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in [
        "本地备份设置",
        "备份方式",
        "自动备份",
        "定时备份",
        "关闭备份",
        "保存周期",
        "仅保存最近",
        "立即备份",
    ] {
        assert!(
            all_text_center(&shapes, label).is_some(),
            "设置弹窗缺少文字：{label}"
        );
    }
    let title = all_text_center(&shapes, "本地备份设置").expect("设置弹窗标题");
    assert!(
        (title.x - 640.0).abs() <= 12.0,
        "设置弹窗应水平居中：title={title:?}"
    );
    assert!(
        title.y < 400.0 && title.y > 180.0,
        "设置弹窗应垂直居中：title={title:?}"
    );

    let off = all_text_center(&shapes, "关闭备份").expect("关闭备份选项");
    click_at(&ctx, &mut app, &mut frame, off);
    assert_eq!(
        app.config.backup_mode,
        markd_core::workspace::BackupMode::Off,
        "点「关闭备份」应切换到 Off"
    );
    // 关闭模态后再看状态栏胶囊。
    app.local_backup_settings.close();
    app.backup.open = false;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        all_text_center(&shapes, "本地备份关").is_some(),
        "关闭备份后状态栏胶囊应显示「本地备份关」"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn all_text_center(shapes: &[egui::epaint::ClippedShape], name: &str) -> Option<egui::Pos2> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t),
            _ => None,
        })
        .last()
        .map(|t| t.pos + t.galley.rect.center().to_vec2())
}

#[test]
fn statusbar_local_backup_blends_into_bar_and_has_leading_divider() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let pill = all_text_center(&shapes, "本地备份开").expect("状态栏应显示「本地备份开」");

    // 旧版浅色胶囊的绿色底与绿色描边都不应再出现。
    let old_fill = egui::Color32::from_rgb(236, 247, 240);
    let old_stroke = egui::Color32::from_rgba_unmultiplied(22, 163, 74, 55);
    let shaped_pill = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Rect(r) => {
            (r.fill == old_fill || r.stroke.color == old_stroke)
                && r.rect.y_range().contains(pill.y)
        }
        _ => false,
    });
    assert!(
        !shaped_pill,
        "本地备份不应再绘制独立胶囊底色或绿色描边，应与状态栏背景一致"
    );

    // 主题切换与本地备份之间应有一条竖向分隔线。
    let has_divider = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::LineSegment { points, .. } => {
            let vertical = (points[0].x - points[1].x).abs() < 0.5;
            let near_y = points[0].y < pill.y + 14.0 && points[1].y > pill.y - 14.0;
            vertical && near_y && points[0].x > pill.x - 120.0 && points[0].x < pill.x
        }
        _ => false,
    });
    assert!(has_divider, "本地备份文字左侧应有一条小竖线作分隔");
}

#[test]
fn statusbar_local_backup_pill_opens_backup_center() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let pill = all_text_center(&shapes, "本地备份开").expect("状态栏应显示「本地备份开」");
    click_at(&ctx, &mut app, &mut frame, pill);
    assert!(app.backup.open, "点状态栏胶囊应打开备份中心窗口");
    assert!(!app.local_backup_settings.open, "不应直接打开旧设置轻弹窗");

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts = all_texts(&shapes);
    for label in ["备份中心", "本地备份", "本地备份设置", "全选", "备份时间"] {
        assert!(
            texts.iter().any(|t| t == label),
            "备份中心缺少文字：{label}，实际：{texts:?}"
        );
    }
}

#[test]
fn timed_backup_mode_records_versions_and_auto_mode_batches_idle_edits() {
    use markd_core::workspace::BackupMode;
    let dir = temp_backup_dir("modes");
    let backup_root = dir.join("backup-root");
    let file = dir.join("doc.md");
    std::fs::write(&file, "初始\n").unwrap();
    let mut app = test_app();
    app.backup.enable_with_root(&backup_root).unwrap();
    app.doc = Document::new("初始\n", Some(file.clone()));
    app.config.backup_mode = BackupMode::Timed;
    app.config.backup_interval_mins = 610;
    app.last_backup = 0;
    let ctx = egui::Context::default();
    app.auto_backup(&ctx);
    app.backup.open_for_doc(&app.doc);
    assert_eq!(
        app.backup.version_numbers_for_test(),
        vec![1],
        "定时备份到点应向版本库写入版本"
    );

    // 自动备份：文档修改后待静止窗口过去即生成版本。
    app.config.backup_mode = BackupMode::Auto;
    app.doc.set_source("自动备份内容\n");
    app.backup_seen_rev = app.doc.rev;
    app.backup_pending_at = now_secs().saturating_sub(30);
    app.backup_last_auto_at = 0;
    app.auto_backup(&ctx);
    app.backup.open_for_doc(&app.doc);
    assert_eq!(
        app.backup.version_numbers_for_test(),
        vec![2, 1],
        "自动备份应在修改静止后写入新版本"
    );

    // 关闭备份后，自动备份与手动保存都不再写版本；手动立即备份仍可用。
    app.config.backup_mode = BackupMode::Off;
    app.doc.set_source("关闭后的修改\n");
    app.backup_seen_rev = app.doc.rev;
    app.backup_pending_at = now_secs().saturating_sub(30);
    app.auto_backup(&ctx);
    app.save_to(file.clone());
    app.backup.open_for_doc(&app.doc);
    assert_eq!(
        app.backup.version_numbers_for_test(),
        vec![2, 1],
        "关闭备份后自动/保存链路都不应新增版本"
    );
    app.manual_local_backup(&ctx);
    assert_eq!(
        app.backup.version_numbers_for_test(),
        vec![3, 2, 1],
        "手动备份不受「关闭备份」影响"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn local_backup_dialog_timed_interval_and_retention_fields_are_editable() {
    use markd_core::workspace::BackupMode;
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.config.backup_mode = BackupMode::Timed;
    app.config.backup_interval_mins = 610;
    app.config.backup_retention_days = 90;
    app.local_backup_settings.open_with(&app.config);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(all_text_center(&shapes, "时间间隔").is_some());
    assert!(all_text_center(&shapes, "小时").is_some());
    assert!(all_text_center(&shapes, "分钟（小于12小时）").is_some());
    assert!(all_text_center(&shapes, "天（范围7~120）").is_some());
    assert!(
        all_text_center(&shapes, "10").is_some(),
        "定时 610 分钟应拆成 10 小时 10 分钟"
    );
    assert!(
        all_text_center(&shapes, "90").is_some(),
        "保存周期应显示 90 天"
    );
}

/// 回归：在本地备份设置弹窗里真实点击「立即备份」，已保存文档要立刻写入一个新版本并显示反馈。
#[test]
fn local_backup_dialog_immediate_backup_button_creates_version() {
    let dir = temp_backup_dir("immediate-click");
    let backup_root = dir.join("backup-root");
    let file = dir.join("doc.md");
    std::fs::write(&file, "手动备份内容\n").unwrap();
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.backup.enable_with_root(&backup_root).unwrap();
    app.doc = Document::new("手动备份内容\n", Some(file.clone()));
    app.local_backup_settings.open_with(&app.config);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let btn = all_text_center(&shapes, "立即备份").expect("弹窗应有立即备份按钮");
    click_at(&ctx, &mut app, &mut frame, btn);
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    app.backup.open_for_doc(&app.doc);
    assert_eq!(
        app.backup.version_numbers_for_test(),
        vec![1],
        "点击立即备份应生成版本 #1"
    );
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|(msg, _)| msg.contains("已手动备份")),
        "应弹出已手动备份反馈：toast={:?}",
        app.toast
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 「立即备份」在未保存文档上也要有明确反馈（弹窗提示 + 底部轻提示），不能点击后毫无反应。
#[test]
fn local_backup_immediate_backup_on_unsaved_document_gives_feedback() {
    let dir = temp_backup_dir("immediate-unsaved");
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.backup
        .enable_with_root(&dir.join("backup-root"))
        .unwrap();
    app.doc = Document::new("还没保存的正文", None);
    app.local_backup_settings.open_with(&app.config);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let btn = all_text_center(&shapes, "立即备份").expect("弹窗应有立即备份按钮");
    click_at(&ctx, &mut app, &mut frame, btn);
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|(msg, _)| msg.contains("尚未保存")),
        "应弹出未保存提示：toast={:?}",
        app.toast
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 真实点击弹窗里的三种备份方式，逐一核对自动备份 / 定时备份 / 关闭备份的行为。
#[test]
fn local_backup_dialog_three_modes_work_after_ui_clicks() {
    use markd_core::workspace::BackupMode;
    let dir = temp_backup_dir("three-modes-ui");
    let backup_root = dir.join("backup-root");
    let file = dir.join("doc.md");
    std::fs::write(&file, "初始内容\n").unwrap();
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.backup.enable_with_root(&backup_root).unwrap();
    app.doc = Document::new("初始内容\n", Some(file.clone()));
    app.config.backup_mode = BackupMode::Off;
    app.config.backup_interval_mins = 0;
    app.local_backup_settings.open_with(&app.config);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    // 1) 自动备份：点单选项 → 修改文档 → 静止窗口到点后生成版本。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let auto_pos = all_text_center(&shapes, "自动备份").expect("自动备份选项");
    click_at(&ctx, &mut app, &mut frame, auto_pos);
    assert_eq!(
        app.config.backup_mode,
        BackupMode::Auto,
        "点自动备份应切到 Auto"
    );
    app.backup_seen_rev = app.doc.rev;
    app.backup_pending_at = 0;
    app.backup_last_auto_at = 0;
    app.doc.set_source("自动备份内容\n");
    app.auto_backup(&ctx);
    assert!(
        app.backup_pending_at > 0,
        "自动备份应识别到文档修改并记录待备份时间"
    );
    app.backup_pending_at = now_secs().saturating_sub(10);
    app.auto_backup(&ctx);
    app.backup.open_for_doc(&app.doc);
    assert_eq!(
        app.backup.version_numbers_for_test(),
        vec![1],
        "自动备份应在修改静止后写入版本"
    );
    app.backup.open = false; // 关掉版本列表窗口，避免挡住本地备份弹窗的真实点击

    // 2) 定时备份：点单选项 → 0 分钟旧配置自动补成可用默认值 → 到点后生成版本。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let timed_pos = all_text_center(&shapes, "定时备份").expect("定时备份选项");
    click_at(&ctx, &mut app, &mut frame, timed_pos);
    assert_eq!(
        app.config.backup_mode,
        BackupMode::Timed,
        "点定时备份应切到 Timed"
    );
    assert!(
        app.config.backup_interval_mins >= 1,
        "从 0 分钟切到定时备份应补成可用间隔"
    );
    app.config.backup_interval_mins = 180;
    app.doc.set_source("定时备份内容\n");
    app.last_backup = now_secs().saturating_sub(180 * 60 + 1);
    app.auto_backup(&ctx);
    app.backup.open_for_doc(&app.doc);
    assert_eq!(
        app.backup.version_numbers_for_test(),
        vec![2, 1],
        "定时备份到点应向版本库写入版本"
    );
    assert_eq!(
        app.backup.select_for_test(2).as_deref(),
        Some("定时备份内容\n"),
        "新版本 #2 应包含定时备份时的内容"
    );
    app.backup.open = false; // 同上，关掉版本列表窗口再点单选项

    // 3) 关闭备份：自动备份与保存都不再写入，状态栏胶囊显示关闭，手动备份仍可用。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let off_pos = all_text_center(&shapes, "关闭备份").expect("关闭备份选项");
    click_at(&ctx, &mut app, &mut frame, off_pos);
    assert_eq!(
        app.config.backup_mode,
        BackupMode::Off,
        "点关闭备份应切到 Off"
    );
    app.doc.set_source("关闭后的修改\n");
    app.backup_seen_rev = app.doc.rev;
    app.backup_pending_at = now_secs().saturating_sub(30);
    app.auto_backup(&ctx);
    app.save_to(file.clone());
    app.backup.open_for_doc(&app.doc);
    assert_eq!(
        app.backup.version_numbers_for_test(),
        vec![2, 1],
        "关闭备份后自动备份与保存都不应新增版本"
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        all_text_center(&shapes, "本地备份关").is_some(),
        "关闭备份后状态栏胶囊应显示「本地备份关」"
    );
    app.manual_local_backup(&ctx);
    app.backup.open_for_doc(&app.doc);
    assert_eq!(
        app.backup.version_numbers_for_test(),
        vec![3, 2, 1],
        "手动立即备份不受关闭备份影响"
    );
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|(msg, _)| msg.contains("已手动备份")),
        "手动备份成功应弹出轻提示：toast={:?}",
        app.toast
    );
    let _ = std::fs::remove_dir_all(&dir);
}
