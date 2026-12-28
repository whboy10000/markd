//! 工具页「PDF 导出」配置弹窗：分组、主题、校验、占位符与确认流程测试。

use super::harness::*;
use super::*;
use crate::pdf::{PaperSize, PdfOptions};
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

fn warm(ctx: &egui::Context, app: &mut MarkdApp) -> Vec<egui::epaint::ClippedShape> {
    markd_core_font::fonts::install(ctx);
    let mut shapes = Vec::new();
    for _ in 0..3 {
        shapes = run_frame_with_windows(ctx, app, vec![]);
    }
    shapes
}

fn click(ctx: &egui::Context, app: &mut MarkdApp, p: egui::Pos2) {
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_frame_with_windows(ctx, app, ev);
    }
}

fn open_dialog(ctx: &egui::Context) -> MarkdApp {
    let mut app = test_app();
    app.home = false;
    app.doc = crate::document::Document::new(
        "# 年度报告\n\n正文",
        Some(PathBuf::from("/tmp/markd-pdf-dialog/报告.md")),
    );
    app.config.pdf_browser_path = "definitely-not-a-real-browser-xyz".to_string();
    app.export_pdf(ctx);
    app
}

#[test]
fn pdf_export_dialog_shows_all_groups_and_follows_theme() {
    for theme in [ThemeKind::Dark, ThemeKind::Light] {
        let ctx = egui::Context::default();
        let mut app = open_dialog(&ctx);
        app.config.theme = theme;
        app.rebuild_theme();
        let shapes = warm(&ctx, &mut app);
        let labels = texts(&shapes);

        for expected in [
            "导出 PDF",
            "导出位置",
            "页面",
            "页边距（毫米）",
            "字体与排版",
            "页眉与页脚",
            "开始导出",
            "取消",
            "恢复默认",
            "纸张",
            "方向",
            "缩放",
            "字号",
            "行距",
            "四边同步",
            "包含目录",
            "打印背景",
            "{title}",
            "{date}",
            "{page}",
            "{total}",
        ] {
            assert!(
                labels.iter().any(|t| t == expected),
                "{theme:?} 主题下缺少「{expected}」"
            );
        }
        assert_eq!(
            app.pdf_export_dialog.target, "/tmp/markd-pdf-dialog/报告.pdf",
            "默认路径应与当前文档同名同目录"
        );
        // 页脚默认带页码，弹窗内应显示预览结果。
        assert!(labels.iter().any(|t| t.contains("1 / N")), "应显示页脚预览");
    }
}

#[test]
fn pdf_export_dialog_validates_path_and_cancel_closes() {
    let ctx = egui::Context::default();
    let mut app = open_dialog(&ctx);
    app.pdf_export_dialog.target.clear();
    let shapes = warm(&ctx, &mut app);
    let p = widget_pos(&shapes, "开始导出").expect("应有开始导出按钮");
    click(&ctx, &mut app, p);
    assert!(app.pdf_export_dialog.open, "空路径时弹窗保持打开");
    assert!(
        app.pdf_export_dialog.error.contains("请填写导出路径"),
        "应提示填写路径，实际：{}",
        app.pdf_export_dialog.error
    );
    assert!(!app.pdf.is_busy());

    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let p = widget_pos(&shapes, "取消").expect("应有取消按钮");
    click(&ctx, &mut app, p);
    assert!(!app.pdf_export_dialog.open, "点取消应关闭弹窗");
    assert!(!app.pdf.is_busy());
}

#[test]
fn pdf_export_dialog_confirm_starts_export_with_chosen_options() {
    let ctx = egui::Context::default();
    let mut app = open_dialog(&ctx);
    app.pdf_export_dialog.target = "/tmp/markd-pdf-dialog/自定义.pdf".to_string();
    app.pdf_export_dialog.options.paper = PaperSize::A3;
    app.pdf_export_dialog.options.landscape = true;
    app.pdf_export_dialog.options.margin_top = 28.0;
    app.pdf_export_dialog.options.font_size = 16.0;
    app.pdf_export_dialog.options.header = "{title}".to_string();
    let shapes = warm(&ctx, &mut app);
    let p = widget_pos(&shapes, "开始导出").expect("应有开始导出按钮");
    click(&ctx, &mut app, p);

    assert!(!app.pdf_export_dialog.open, "确认后应关闭配置弹窗");
    assert!(app.pdf.is_busy(), "确认后应启动后台打印任务");
    assert_eq!(app.pdf.file_name(), "自定义.pdf");
    assert!(app.pdf_modal_active(), "导出期间应进入阻塞态");
}

#[test]
fn pdf_export_dialog_placeholder_append_and_reset_defaults() {
    let ctx = egui::Context::default();
    let mut app = open_dialog(&ctx);
    app.pdf_export_dialog.options.footer.clear();
    let shapes = warm(&ctx, &mut app);
    let token = widget_pos(&shapes, "{date}").expect("应有 {date} 变量按钮");
    click(&ctx, &mut app, token);
    assert_eq!(
        app.pdf_export_dialog.options.footer, "{date}",
        "变量应追加到最近聚焦的页脚"
    );

    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let p = widget_pos(&shapes, "恢复默认").expect("应有恢复默认按钮");
    click(&ctx, &mut app, p);
    let defaults = PdfOptions::default();
    assert_eq!(app.pdf_export_dialog.options.footer, defaults.footer);
    assert_eq!(app.pdf_export_dialog.options.paper, defaults.paper);
}
