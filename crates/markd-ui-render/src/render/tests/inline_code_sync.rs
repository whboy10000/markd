//! 编辑态行内代码高亮与渲染态代码片的交叉一致性测试。
//!
//! 两条路径各自独立实现，任何一边漏改都会让「编辑时亮着、渲染后没了」
//! 或「渲染后是芯片、编辑时只剩纯文本」：
//! - 渲染态：`parse` → `Inline::Code` / `Inline::CodeChip` → `build_layout`
//!   → 段落/标题样式 → `inline_code_ranges(galley)` → 圆角底色；
//! - 编辑态：`block.source()` → `inline_code_full_spans_in_source` /
//!   `inline_code_styles_in_source` → 编辑 TextEdit 的 galley → 圆角底色。
//!
//! 这里对同一批源码同时跑完两条路径，逐段钉住代码文本、样式与底色区间一致。

use super::*;
use crate::ast::{Block, Inline, inline_code_full_spans_in_source, inline_code_styles_in_source};
use crate::theme::{Theme, ThemeKind};

/// 覆盖普通反引号、多反引号、转义、HTML 芯片、自定义样式与中文混排。
const CASES: &[&str] = &[
    "`pandoc 输入文件 -o 输出文件`",
    "Pandoc 的基本命令语法非常直观：`pandoc 输入文件 -o 输出文件`",
    "前文 `inline_code` 与 `second` 后文",
    "``a`b`` 和 `` `a` ``",
    "写法 `<br>` 即可",
    r"转义 \`不是代码` 后面 `才是`",
    r"路径结尾反斜杠 `C:\dir\` 后文",
    "没有闭合的 `单个反引号 后文",
    "<code class=\"ic-chip\" data-ic-preset=\"default\">pandoc 输入文件 -o 输出文件</code>",
    "<code class=\"ic-chip\" style=\"--ic-fg:#db2777; --ic-bg:#f4f6fc\">自定义样式</code>",
    "`代码` 与 <code class=\"ic-chip\" data-ic-preset=\"pill\">胶囊</code> 混排",
];

fn ctx_with_fonts() -> std::sync::Arc<egui::Context> {
    let ctx = std::sync::Arc::new(egui::Context::default());
    markd_core_font::fonts::install(&ctx);
    let mut warm = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    warm.textures_delta.clear();
    drop(warm);
    ctx
}

/// 从渲染态行内树里取每段代码的正文与样式。
fn rendered_code_spans(
    inlines: &[Inline],
) -> (Vec<String>, Vec<crate::inline_code::InlineCodeStyle>) {
    let mut texts = Vec::new();
    for inl in inlines {
        match inl {
            Inline::Code(t) => texts.push(t.clone()),
            Inline::CodeChip { text, .. } => texts.push(text.clone()),
            Inline::Strong(v)
            | Inline::Emph(v)
            | Inline::Strike(v)
            | Inline::Highlight(v)
            | Inline::Sup(v)
            | Inline::Sub(v)
            | Inline::Underline { content: v, .. }
            | Inline::Span { content: v, .. }
            | Inline::Link { label: v, .. } => {
                let (sub, _) = rendered_code_spans(v);
                texts.extend(sub);
            }
            _ => {}
        }
    }
    (texts, crate::ast::inline_code_styles(inlines))
}

/// 从编辑态源码区间里取每段代码的正文与样式。
fn edit_code_spans(src: &str) -> (Vec<String>, Vec<crate::inline_code::InlineCodeStyle>) {
    let spans = inline_code_full_spans_in_source(src);
    let chars: Vec<char> = src.chars().collect();
    let texts = spans
        .iter()
        .map(|(_, a, b, _, _)| chars[*a..*b].iter().collect())
        .collect();
    (texts, inline_code_styles_in_source(src))
}

/// 按编辑态标记构造 galley，确认圆角底色识别能覆盖这些区间。
fn edit_galley_ranges(ctx: &egui::Context, theme: &Theme, src: &str) -> Vec<(usize, usize)> {
    let spans = inline_code_full_spans_in_source(src);
    let styles = inline_code_styles_in_source(src);
    let chars: Vec<char> = src.chars().collect();
    let mut job = egui::text::LayoutJob::default();
    let mut pos = 0usize;
    for (i, (_, a, b, _, _)) in spans.iter().enumerate() {
        if *a > pos {
            let plain: String = chars[pos..*a].iter().collect();
            job.append(
                &plain,
                0.0,
                egui::TextFormat {
                    font_id: egui::FontId::new(theme.body, egui::FontFamily::Proportional),
                    color: theme.text,
                    ..Default::default()
                },
            );
        }
        let code: String = chars[*a..*b].iter().collect();
        let fmt = markd_ui_code::inline_code::chip_text_format(
            theme,
            theme.body,
            styles
                .get(i)
                .unwrap_or(&crate::inline_code::InlineCodeStyle::Legacy),
        );
        job.append(&code, 0.0, fmt);
        pos = *b;
    }
    if pos < chars.len() {
        let plain: String = chars[pos..].iter().collect();
        job.append(
            &plain,
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::new(theme.body, egui::FontFamily::Proportional),
                color: theme.text,
                ..Default::default()
            },
        );
    }
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    markd_ui_code::inline_code::inline_code_ranges(&galley)
}

#[test]
fn edit_and_render_inline_code_spans_agree() {
    let ctx = ctx_with_fonts();
    for theme_kind in [ThemeKind::Light, ThemeKind::Dark] {
        let theme = Theme::get(theme_kind);
        for src in CASES {
            let blocks = crate::ast::parse(src);
            let Block::Paragraph { content, source } = &blocks[0] else {
                panic!("用例应是段落：{src} -> {:?}", blocks[0]);
            };
            let buf = source.as_str();
            let (rendered_texts, rendered_styles) = rendered_code_spans(content);
            let (edit_texts, edit_styles) = edit_code_spans(buf);
            assert_eq!(
                rendered_texts, edit_texts,
                "{theme_kind:?}「{src}」编辑态与渲染态的代码正文不同"
            );
            assert_eq!(
                rendered_styles, edit_styles,
                "{theme_kind:?}「{src}」编辑态与渲染态的代码片样式不同"
            );

            // 渲染态：套用段落样式之后仍应识别到全部代码片（不能被覆盖字族）。
            let mut job =
                crate::render::build_layout(content, &theme, theme.body, theme.text, false);
            crate::render::apply_paragraph_layout(&mut job, &theme.paragraph, theme.text);
            let galley = ctx.fonts_mut(|f| f.layout_job(job));
            let rendered_ranges = markd_ui_code::inline_code::inline_code_ranges(&galley);
            assert_eq!(
                rendered_ranges.len(),
                rendered_texts.len(),
                "{theme_kind:?}「{src}」渲染态 galley 漏识别代码片：{rendered_ranges:?}"
            );
            let galley_chars: Vec<char> = galley.job.text.chars().collect();
            let galley_texts: Vec<String> = rendered_ranges
                .iter()
                .map(|(a, b)| galley_chars[*a..*b].iter().collect())
                .collect();
            assert_eq!(
                galley_texts, rendered_texts,
                "{theme_kind:?}「{src}」渲染态 galley 的代码区间与行内树不同"
            );

            // 编辑态：编辑缓冲的 galley 也应识别到同样数量的代码片。
            let edit_ranges = edit_galley_ranges(&ctx, &theme, buf);
            assert_eq!(
                edit_ranges.len(),
                edit_texts.len(),
                "{theme_kind:?}「{src}」编辑态 galley 漏识别代码片：{edit_ranges:?}"
            );
        }
    }
}

#[test]
fn heading_and_paragraph_background_shapes_match_code_spans() {
    let ctx = ctx_with_fonts();
    let theme = Theme::get(ThemeKind::Light);
    for src in [
        "## 标题里的 `code` 与 <code class=\"ic-chip\" data-ic-preset=\"pill\">胶囊</code>",
        "正文里的 `pandoc -o out.pdf` 与 `x`",
    ] {
        let blocks = crate::ast::parse(src);
        let mut actions = Vec::new();
        let shapes = crate::render::tests::block::render_simple_code_block_frame(
            &ctx,
            &blocks[0],
            vec![],
            &mut actions,
        );
        fn collect(shapes: &[egui::Shape], out: &mut Vec<egui::Shape>) {
            for s in shapes {
                match s {
                    egui::Shape::Vec(v) => collect(v, out),
                    other => out.push(other.clone()),
                }
            }
        }
        let flat: Vec<egui::Shape> = shapes.iter().map(|cs| cs.shape.clone()).collect();
        let mut all = Vec::new();
        collect(&flat, &mut all);
        let bg_rects = all
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Rect(r)
                    if r.fill == theme.inline_code_bg()
                        || r.fill == theme.inline_code_border().unwrap_or_default() =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(!bg_rects.is_empty(), "「{src}」应画出行内代码底色：{all:?}");
    }
}
