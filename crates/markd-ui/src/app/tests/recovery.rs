//! 崩溃恢复草稿的应用层接线测试。

use super::harness::*;
use super::*;

fn tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "markd-ui-recovery-{tag}-{}-{}",
        std::process::id(),
        now_secs()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn auto_recovery_records_untitled_and_clears_on_save() {
    let dir = tmp_dir("save");
    let mut app = test_app();
    app.recovery = markd_core::backup::RecoveryStore::new(dir.clone());
    app.new_document();
    app.doc.record();
    app.doc.edit_block(0, "断电前的未命名内容");
    app.doc.dirty = true;
    app.refresh_stats();

    app.auto_recovery();
    let pending = app.recovery.pending();
    assert_eq!(pending.len(), 1, "未命名文档应被写入恢复草稿");
    assert_eq!(pending[0].path, None);
    assert_eq!(app.doc.path, None, "草稿不能污染 doc.path");
    assert!(app.doc.dirty, "草稿不能清掉 dirty 标记");
    assert_eq!(
        app.recovery.read(&pending[0].key).unwrap().as_deref(),
        Some("断电前的未命名内容")
    );

    let target = dir.join("note.md");
    app.save_to(target.clone());
    assert!(app.recovery.pending().is_empty(), "保存成功后应清掉草稿");
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "断电前的未命名内容"
    );
    assert!(!app.doc.dirty);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn install_recovery_tab_keeps_disk_untouched() {
    let dir = tmp_dir("restore");
    let path = dir.join("note.md");
    std::fs::write(&path, "磁盘原文").unwrap();
    let mut app = test_app();
    app.recovery = markd_core::backup::RecoveryStore::new(dir.clone());
    app.install_recovery_tab(Some(path.clone()), "恢复的新内容".to_string());
    assert_eq!(app.doc.source(), "恢复的新内容");
    assert!(app.doc.dirty, "恢复后应标记未保存，等待用户确认写盘");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "磁盘原文");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn recovery_due_scales_with_doc_size() {
    let mut at = std::collections::HashMap::new();
    at.insert("small".to_string(), 100);
    assert!(!super::lifecycle::recovery_due(102, &at, "small", 1000));
    assert!(super::lifecycle::recovery_due(103, &at, "small", 1000));

    // 大文档（>2MB）节流拉长到 30 秒，避免主线程频繁全量序列化。
    at.insert("big".to_string(), 100);
    assert!(!super::lifecycle::recovery_due(120, &at, "big", 3_000_000));
    assert!(super::lifecycle::recovery_due(130, &at, "big", 3_000_000));

    // 首次编辑（没有历史时间）立刻记草稿。
    assert!(super::lifecycle::recovery_due(
        1_000_000, &at, "new", 3_000_000
    ));
}
