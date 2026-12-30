//! Pandoc 导出配置弹窗与 PDF 排版引擎选择流程的专项测试。

use super::harness::*;
use super::*;
use std::path::PathBuf;

fn widget_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
    shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text() == label => {
            Some(t.pos + t.galley.rect.center().to_vec2())
        }
        _ => None,
    })
}

fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

fn warm(ctx: &egui::Context, app: &mut MarkdApp) -> Vec<egui::epaint::ClippedShape> {
    markd_core_font::fonts::install(ctx);
    let mut shapes = Vec::new();
    for _ in 0..6 {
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

fn click_label(ctx: &egui::Context, app: &mut MarkdApp, label: &str) {
    let shapes = run_frame_with_windows(ctx, app, vec![]);
    let p = widget_pos(&shapes, label)
        .unwrap_or_else(|| panic!("缺少「{label}」：{:?}", texts(&shapes)));
    click(ctx, app, p);
}

fn open_dialog(ctx: &egui::Context) -> MarkdApp {
    let mut app = test_app();
    app.home = false;
    app.doc = crate::document::Document::new(
        "# 年度报告\n\n正文",
        Some(PathBuf::from("/tmp/markd-pandoc-dialog/报告.md")),
    );
    app.config.pandoc_path = "definitely-not-a-real-pandoc-xyz".to_string();
    app.execute(Command::ExportWithPandoc, ctx);
    app
}

#[test]
fn pandoc_dialog_shows_themed_groups_and_options() {
    for theme in [ThemeKind::Dark, ThemeKind::Light] {
        let ctx = egui::Context::default();
        let mut app = open_dialog(&ctx);
        app.config.theme = theme;
        app.rebuild_theme();
        let shapes = warm(&ctx, &mut app);
        let list = texts(&shapes);
        for label in [
            "Pandoc 导出",
            "导出格式",
            "文字处理",
            "演示文稿",
            "网页",
            "电子书",
            "标记语言",
            "学术与排版",
            "数据与 AST",
            "Wiki",
            "保存位置",
            "文件名称",
            "导出属性",
            "生成目录",
            "标题自动编号",
            "折行",
            "自动折行",
            "不折行",
            "保留原样",
            "资源搜索路径（多个用 : 分隔）",
            "额外参数（追加到偏好设置）",
            "导出预览",
            "导出",
            "取消",
        ] {
            assert!(
                list.iter().any(|t| t == label),
                "{theme:?} 主题下缺少「{label}」：{list:?}"
            );
        }
    }
}

#[test]
fn pandoc_dialog_switches_group_and_applies_options() {
    let ctx = egui::Context::default();
    let mut app = open_dialog(&ctx);
    warm(&ctx, &mut app);

    click_label(&ctx, &mut app, "文字处理");
    click_label(&ctx, &mut app, "Microsoft Word (.docx)");
    assert_eq!(app.pandoc_dialog.format_id, "docx");
    assert_eq!(app.pandoc_dialog.group, "documents");

    click_label(&ctx, &mut app, "生成目录");
    click_label(&ctx, &mut app, "标题自动编号");
    click_label(&ctx, &mut app, "不折行");
    assert!(app.pandoc_dialog.options.toc);
    assert!(app.pandoc_dialog.options.number_sections);
    assert_eq!(
        app.pandoc_dialog.options.wrap,
        crate::pandoc::WrapMode::None
    );

    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let list = texts(&shapes);
    assert!(
        list.iter().any(|t| t.contains("目录 · 编号 · 不折行")),
        "预览应反映当前导出属性：{list:?}"
    );
}

#[cfg(unix)]
#[test]
fn pandoc_dialog_confirm_passes_options_to_pandoc() {
    let dir = std::env::temp_dir().join(format!("markd-pandoc-opts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("args.txt");
    let fake = dir.join("pandoc");
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"{}\"\nfor a in \"$@\"; do\n  if [ \"$a\" = \"-o\" ]; then shift; out=\"$1\"; break; fi\n  shift\ndone\nprintf 'ok' > \"$out\"\n",
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let ctx = egui::Context::default();
    let mut app = open_dialog(&ctx);
    app.config.pandoc_path = fake.to_string_lossy().to_string();
    warm(&ctx, &mut app);

    // 默认导出格式为 PDF，未安装排版引擎时会先弹引擎引导窗。
    // 本测试只验证导出参数是否正确传给 pandoc，固定用非 PDF 格式以保持环境无关。
    app.pandoc_dialog.format_id = "html5".to_string();
    app.pandoc_dialog.name = "属性验证".to_string();
    app.pandoc_dialog.dir = dir.to_string_lossy().to_string();
    app.pandoc_dialog.options.toc = true;
    app.pandoc_dialog.options.number_sections = true;
    app.pandoc_dialog.options.wrap = crate::pandoc::WrapMode::None;
    app.pandoc_dialog.options.resource_path = "/tmp/assets".to_string();
    app.pandoc_dialog.extra_args = "--highlight-style=tango".to_string();

    click_label(&ctx, &mut app, "导出");
    assert!(!app.pandoc_dialog.open, "确认后应关闭配置弹窗");

    let mut done = false;
    for _ in 0..100 {
        if app.pandoc.poll(&ctx).is_some() {
            done = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(done, "假 pandoc 应完成：{}", app.status);
    let args = std::fs::read_to_string(&log).unwrap();
    for flag in [
        "--toc",
        "--number-sections",
        "--wrap=none",
        "--resource-path=/tmp/assets",
        "--highlight-style=tango",
    ] {
        assert!(args.lines().any(|l| l == flag), "缺少 {flag}：{args}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pandoc_dialog_pdf_engine_offers_manual_or_skip() {
    let ctx = egui::Context::default();
    let mut app = open_dialog(&ctx);
    warm(&ctx, &mut app);

    click_label(&ctx, &mut app, "文字处理");
    click_label(&ctx, &mut app, "PDF（需外部引擎）");
    // WeasyPrint 在本机未安装，稳定进入「未检测到引擎」分支。
    click_label(&ctx, &mut app, "WeasyPrint");
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let list = texts(&shapes);
    for label in [
        "PDF 排版引擎",
        "一键安装 Typst",
        "手动安装",
        "暂不安装",
        "未检测到 WeasyPrint，选择如何处理：",
    ] {
        assert!(list.iter().any(|t| t == label), "缺少「{label}」：{list:?}");
    }

    app.pandoc_dialog.name = "引擎选择".to_string();
    app.pandoc_dialog.options.toc = true;
    click_label(&ctx, &mut app, "手动安装");
    assert!(app.pdf_engine_dialog.open, "手动安装应打开引擎引导弹窗");
    assert!(app.pdf_engine_dialog.show_manual, "应展开手动安装面板");
    assert_eq!(
        app.pdf_engine_dialog
            .pending_options
            .as_ref()
            .map(|o| o.toc),
        Some(true),
        "挂起导出应保留所选导出属性"
    );

    // 「暂不安装」明确记录用户选择，不弹安装引导。
    let mut app = open_dialog(&ctx);
    warm(&ctx, &mut app);
    click_label(&ctx, &mut app, "文字处理");
    click_label(&ctx, &mut app, "PDF（需外部引擎）");
    click_label(&ctx, &mut app, "WeasyPrint");
    click_label(&ctx, &mut app, "暂不安装");
    assert!(app.pandoc_dialog.skip_engine_install);
    assert!(!app.pdf_engine_dialog.open);
}
