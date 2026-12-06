use super::harness::*;
use super::*;

/// 加粗按钮：源码用标准 Markdown 的 ** 标记（即时渲染态由 inline_job
/// 隐藏标记、显示粗体），不再写 <strong>。
#[test]
fn bold_button_writes_markdown_stars() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("加粗这段文字", None);
    app.editor.last_sel = Some((0, 2, 6)); // 选中「这段文字」
    app.execute(Command::Bold, &ctx);
    assert_eq!(app.doc.source(), "加粗**这段文字**");
}

/// 即时渲染态：inline_job 把 **...** 的内容渲染为粗体、标记隐藏。
#[test]
fn inline_job_renders_stars_as_bold() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let job = crate::render::inline_job("**粗体**", &theme, 16.0, theme.text, 400.0, None, None);
    assert!(
            job.sections.iter().any(|sec| {
                matches!(&sec.format.font_id.family, egui::FontFamily::Name(n) if n.as_ref() == "markd-bold")
            }),
            "双星号内容应以粗体字体渲染: {job:?}"
        );
}
