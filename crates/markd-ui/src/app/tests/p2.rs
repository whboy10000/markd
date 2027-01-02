//! P2-C / P2-A 应用层验收测试：发布前检查面板、取消不改源文档、工作区命中定位。

use super::harness::*;
use super::*;
use std::path::PathBuf;

fn isolate_ai(app: &mut MarkdApp, tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "markd-p2-test-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(dir.join("sessions")).unwrap();
    app.markd_ai_acp =
        markd_ui_acp::AcpPanel::with_paths(dir.join("config.json"), dir.join("sessions"));
    dir
}

#[test]
fn p2c_export_precheck_reports_issues_locate_and_cancel_keeps_source() {
    let mut app = test_app();
    let dir = isolate_ai(&mut app, "precheck");
    let file = dir.join("doc.md");
    let source =
        "---\ntitle: 发布测试\n---\n\n# 一级\n\n### 跳级\n\n![图](missing.png)\n\n空链接 [x]()\n";
    std::fs::write(&file, source).unwrap();
    app.doc = Document::new(source, Some(file.clone()));
    app.editor.active = 0;

    app.open_export_precheck_for(crate::app::export_ai::ExportPrecheckKind::Pdf);
    assert!(app.export_precheck.open);
    let report = app.export_precheck.report.clone().unwrap();
    assert!(report.errors() >= 2, "{:?}", report.issues);
    assert!(report.warnings() >= 2, "{:?}", report.issues);
    assert_eq!(app.doc.source(), source, "打开发布前检查不得修改源文档");
    assert!(
        !app.markd_ai_acp.audit_events(20).is_empty(),
        "应记录检查审计"
    );

    // 定位：跳到对应块，仍不改源文档。
    let img = report.issues.iter().find(|i| i.title == "断图").unwrap();
    app.export_precheck_locate(img);
    assert_eq!(app.editor.active, img.block);
    assert_eq!(app.doc.source(), source);

    // 渲染检查窗口不崩溃；窗口打开但未点继续导出时源文档不变。
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |root| {
        let ctx = root.ctx().clone();
        app.show_export_precheck_window(&ctx);
    });
    out.textures_delta.clear();
    assert!(app.export_precheck.open);
    assert_eq!(app.doc.source(), source);

    // 编辑器内容变化后再次绘制会重算报告。
    let old_rev = app.export_precheck.report_rev;
    app.doc
        .set_source("---\ntitle: T\ndate: 2027-01-02\n---\n\n# 正常\n");
    let mut out = ctx.run_ui(egui::RawInput::default(), |root| {
        let ctx = root.ctx().clone();
        app.show_export_precheck_window(&ctx);
    });
    out.textures_delta.clear();
    assert_ne!(app.export_precheck.report_rev, old_rev);
    let fresh = app.export_precheck.report.clone().unwrap();
    assert!(!fresh.issues.iter().any(|i| i.title == "断图"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn p2c_continue_export_flags_and_prompt_flow() {
    let mut app = test_app();
    let dir = isolate_ai(&mut app, "continue");
    app.doc = Document::new(
        "---\ntitle: T\ndate: 2027-01-02\n---\n\n# H\n\n![图](missing.png)\n",
        Some(dir.join("doc.md")),
    );
    app.open_export_precheck_for(crate::app::export_ai::ExportPrecheckKind::Pdf);
    // 模拟检查窗口点「让 AI 修复」：只准备提示词并打开 MarkdAI，不改文档。
    let report = app.export_precheck.report.clone().unwrap();
    let prompt = crate::app::export_ai::build_fix_prompt("T", &report);
    app.export_precheck.ai_requested = true;
    app.markd_ai_auto_prompt = Some(prompt.clone());
    assert!(prompt.contains("propose"));
    assert!(app.doc.source().contains("missing.png"));
    // 模拟点取消：关闭窗口，文档不变，导出对话框不自动打开。
    app.export_precheck.open = false;
    assert!(!app.pdf_export_dialog.open);
    assert_eq!(
        app.doc.source(),
        "---\ntitle: T\ndate: 2027-01-02\n---\n\n# H\n\n![图](missing.png)\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn p2a_workspace_search_hit_opens_document_and_jumps_to_hit() {
    let mut app = test_app();
    let dir = std::env::temp_dir().join(format!(
        "markd-p2-search-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let sub = dir.join("算法");
    std::fs::create_dir_all(&sub).unwrap();
    let file = sub.join("冒泡排序.md");
    let source = "# 冒泡排序\n\n相邻元素两两比较并交换。\n";
    std::fs::write(&file, source).unwrap();
    app.root = Some(dir.clone());
    app.workspace_search.open = true;
    app.workspace_search.root = Some(dir.clone());

    let index = markd_core_index::WorkspaceIndex::new(&dir, Vec::new()).unwrap();
    index.rebuild().unwrap();
    let hits = index.search("冒泡排序", 5, None, None).unwrap();
    assert!(!hits.is_empty());
    let hit = markd_ui_acp::WorkspaceSearchHit {
        path: hits[0].path.clone(),
        title: hits[0].title.clone(),
        heading: hits[0].heading.clone(),
        line: hits[0].line,
        char_start: hits[0].char_start,
        snippet: hits[0].snippet.clone(),
        score: hits[0].score,
        updated_at: hits[0].updated_at.clone(),
    };
    app.open_workspace_search_hit(&hit);
    assert!(!app.workspace_search.open);
    assert_eq!(app.doc.path.as_deref(), Some(file.as_path()));
    assert!(app.doc.source().contains("冒泡排序"));
    let hit_block = app
        .doc
        .blocks
        .iter()
        .position(|b| b.source().contains("冒泡排序"))
        .unwrap();
    assert_eq!(app.editor.active, hit_block, "应跳到命中所在块");
    // 清除索引：目录删除后索引文件不再存在。
    index.clear().unwrap();
    assert!(!index.exists());
    let _ = std::fs::remove_dir_all(&dir);
}
