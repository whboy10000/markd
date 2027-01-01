//! Pandoc 导出 PDF 的排版引擎检测、引导弹窗与绝对路径传递测试。

use super::harness::*;
use super::*;
use std::path::PathBuf;

fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

fn widget_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
    shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text() == label => {
            Some(t.pos + t.galley.rect.center().to_vec2())
        }
        _ => None,
    })
}

fn click(ctx: &egui::Context, app: &mut MarkdApp, p: egui::Pos2) {
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_frame_with_windows(ctx, app, ev);
    }
    run_frame_with_windows(ctx, app, vec![]);
}

#[test]
fn pdf_engine_guide_shows_three_options_and_later_cancels() {
    let ctx = egui::Context::default();
    markd_core_font::fonts::install(&ctx);
    let mut app = test_app();
    run_real_frame(&ctx, &mut app, &mut eframe::Frame::_new_kittest(), vec![]);
    app.pdf_engine_dialog = PdfEngineInstallDialog {
        open: true,
        pending_target: Some(PathBuf::from("/tmp/报告.pdf")),
        ..Default::default()
    };
    app.status = "导出 PDF 需要排版引擎 Typst，请先安装或指定引擎".to_string();

    // egui 窗口首帧先定尺寸，第二帧才有稳定内容。
    run_frame_with_windows(&ctx, &mut app, vec![]);
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let labels = texts(&shapes);
    for expected in [
        "当前系统未检测到可用的排版引擎",
        "一键安装 Typst",
        "手动安装",
        "暂不安装",
    ] {
        assert!(
            labels.iter().any(|t| t == expected),
            "引导弹窗缺少「{expected}」：{labels:?}"
        );
    }

    let p = widget_pos(&shapes, "暂不安装").expect("应有「暂不安装」按钮");
    click(&ctx, &mut app, p);
    assert!(!app.pdf_engine_dialog.open, "「暂不安装」应关窗");
    assert!(
        app.pdf_engine_dialog.pending_target.is_none(),
        "取消后应清掉挂起的导出目标"
    );
    assert_eq!(app.status, "已取消 PDF 导出");
}

#[test]
fn manual_install_option_reveals_guide_and_picker() {
    let ctx = egui::Context::default();
    markd_core_font::fonts::install(&ctx);
    let mut app = test_app();
    run_real_frame(&ctx, &mut app, &mut eframe::Frame::_new_kittest(), vec![]);
    app.pdf_engine_dialog = PdfEngineInstallDialog {
        open: true,
        pending_target: Some(PathBuf::from("/tmp/报告.pdf")),
        ..Default::default()
    };

    run_frame_with_windows(&ctx, &mut app, vec![]);
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let p = widget_pos(&shapes, "手动安装").expect("应有手动安装按钮");
    click(&ctx, &mut app, p);
    assert!(app.pdf_engine_dialog.show_manual, "应展开手动安装面板");

    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let labels = texts(&shapes);
    assert!(
        labels.iter().any(|t| t.contains("手动安装")),
        "应显示手动安装说明：{labels:?}"
    );
    assert!(
        labels.iter().any(|t| t == "选择本地引擎…"),
        "应保留手动选择本地可执行文件入口"
    );
}

#[cfg(unix)]
#[test]
fn export_pdf_passes_configured_engine_absolute_path() {
    use std::os::unix::fs::PermissionsExt;

    let dir = std::env::temp_dir().join(format!("markd-pdf-engine-ui-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let typst = dir.join("typst");
    std::fs::write(&typst, "#!/bin/sh\necho 'typst 0.15.1-test'\n").unwrap();
    std::fs::set_permissions(&typst, std::fs::Permissions::from_mode(0o755)).unwrap();

    let args_log = dir.join("pandoc-args.txt");
    let pandoc = dir.join("pandoc");
    std::fs::write(
        &pandoc,
        format!(
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo 'pandoc 3.14'; exit 0; fi\nprintf '%s\\n' \"$@\" > \"{}\"\nfor a in \"$@\"; do\n  if [ \"$a\" = \"-o\" ]; then shift; out=\"$1\"; break; fi\n  shift\ndone\nprintf '%%PDF-1.4\\n' > \"$out\"\n",
            args_log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&pandoc, std::fs::Permissions::from_mode(0o755)).unwrap();

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.config.pdf_engine_path = typst.to_string_lossy().to_string();
    app.config.pandoc_path = pandoc.to_string_lossy().to_string();

    let target = dir.join("out.pdf");
    app.export_with_pandoc(
        &ctx,
        *crate::pandoc::format_by_id("pdf").unwrap(),
        target.clone(),
    );
    assert!(!app.pdf_engine_dialog.open, "已检测到引擎时不应弹安装引导");

    let mut done = None;
    for _ in 0..100 {
        if let Some(result) = app.pandoc.poll(&ctx) {
            done = Some(result);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        matches!(done, Some(Ok(_))),
        "后台转换应完成，实际状态：{}",
        app.status
    );
    let args = std::fs::read_to_string(&args_log).unwrap();
    assert!(
        args.lines()
            .any(|line| line == format!("--pdf-engine={}", typst.display())),
        "应把引擎绝对路径显式传给 pandoc，实际参数：{args}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
