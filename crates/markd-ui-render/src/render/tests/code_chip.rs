//! 行内代码片的几何判据。
//!
//! 用户反馈「行内代码和后面的文字不连贯、空格很大」：实测根因是芯片底色
//! 按固定 3px 内边距铺，把源文里那个 4.1px 的空格整个吃掉（芯片边框距相邻
//! 汉字只剩 0.3px），而代码自己的墨迹离边框还有 5.7px——看着就是一个空盒子
//! 贴着正文。竖向又按整行行高铺，标题里 43px 的行高会撑出一个大方框。
//!
//! 这里用真实字体（`fonts::install`）排版，逐条钉住修好后的几何关系。

use super::*;
use crate::ast::Block;
use crate::document::Document;
use crate::theme::Theme;

/// 排版一段含行内代码的文字，返回 (galley, 芯片矩形列表)。
fn chip_layout(
    ctx: &egui::Context,
    theme: &Theme,
    inlines: &[crate::ast::Inline],
    size: f32,
) -> (std::sync::Arc<egui::Galley>, Vec<egui::Rect>) {
    let job = crate::render::build_layout(inlines, theme, size, theme.text, false);
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    let shapes = crate::render::inline_code_bg_shapes(&galley, egui::Pos2::ZERO, theme);
    // 浅色方案还会额外描一圈边（同一个矩形的 Shape::Rect），按底色筛掉重复。
    let bg = theme.inline_code_bg();
    let rects = shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Rect(r) if r.fill == bg => Some(r.rect),
            _ => None,
        })
        .collect();
    (galley, rects)
}

/// 把 Markdown 源码解析成行内节点（只取第一个段落的 content）。
fn inlines_of(src: &str) -> Vec<crate::ast::Inline> {
    let doc = Document::new(src, None);
    let b = doc.blocks.first().expect("首块");
    match b {
        Block::Paragraph { content, .. }
        | Block::Heading { content, .. }
        | Block::Quote { content, .. } => content.clone(),
        Block::List { items, .. } => items
            .first()
            .map(|item| item.content.clone())
            .unwrap_or_default(),
        other => panic!("用例需要文字块，实际 {other:?}"),
    }
}

fn ctx_with_fonts() -> std::sync::Arc<egui::Context> {
    let ctx = std::sync::Arc::new(egui::Context::default());
    markd_core_font::fonts::install(&ctx);
    // 装完字体后第一次 run 会带回字体图集的 TexturesDelta；不 clear 就丢弃，
    // 调试档（CI 的 cargo test --workspace）里 epaint 的 debug_assert 会直接炸。
    let mut warm = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    warm.textures_delta.clear();
    drop(warm);
    ctx
}

/// 源文里有空格时：芯片必须贴着代码自己的单元边界（不吞空格、不放大内边距），
/// 并且与相邻汉字之间留出可见空隙。
#[test]
fn code_chip_hugs_code_and_keeps_visible_gap_from_neighbors() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let ctx = ctx_with_fonts();
    let src = "前文 `inline_code` 后文";
    let g = inlines_of(src);
    let (galley, rects) = chip_layout(&ctx, &theme, &g, theme.body);
    assert_eq!(rects.len(), 1, "应只有一个代码片，实际 {rects:?}");
    let chip = rects[0];

    // 代码单元区间：从 plain 里找到 `inline_code` 在所见文本中的起止字符。
    let plain = crate::ast::inline_plain(&g);
    let needle = "inline_code";
    let before: usize = plain[..plain.find(needle).expect("代码在所见文本里")]
        .chars()
        .count();
    let row = &galley.rows[0];
    let code_len = needle.chars().count();
    let code_glyphs = &row.glyphs[before..before + code_len];
    let code_l = code_glyphs.first().expect("代码字形").pos.x;
    let code_r = code_glyphs.last().expect("代码字形").pos.x
        + code_glyphs.last().expect("代码字形").advance_width;

    // ① 芯片必须完整盖住代码单元，并在文字左右留出清晰的呼吸空间（约 PAD_X）。
    assert!(
        chip.left() <= code_l && chip.right() >= code_r,
        "芯片没有盖住代码单元：芯片 {chip:?}，代码单元 {code_l:.1}..{code_r:.1}"
    );
    let pad = crate::render::PAD_X;
    let left_pad = code_l - chip.left();
    let right_pad = chip.right() - code_r;
    assert!(
        left_pad >= pad - 1.0
            && left_pad <= pad + 1.0
            && right_pad >= pad - 1.0
            && right_pad <= pad + 1.0,
        "芯片内边距应约 {pad:.1}px：左 {left_pad:.1} 右 {right_pad:.1}（代码单元 {code_l:.1}..{code_r:.1}）"
    );

    // ② 与相邻汉字之间必须看得见空隙（旧实现只剩 0.3px，等于贴着正文）。
    let prev = galley.rows[0]
        .glyphs
        .iter()
        .filter(|gl| gl.pos.x + gl.advance_width <= code_l + 0.01 && !gl.chr.is_whitespace())
        .max_by(|a, b| a.pos.x.total_cmp(&b.pos.x))
        .expect("代码左边有汉字");
    let next = galley.rows[0]
        .glyphs
        .iter()
        .filter(|gl| gl.pos.x >= code_r - 0.01 && !gl.chr.is_whitespace())
        .min_by(|a, b| a.pos.x.total_cmp(&b.pos.x))
        .expect("代码右边有汉字");
    let gap_l = chip.left() - (prev.pos.x + prev.advance_width);
    let gap_r = next.pos.x - chip.right();
    assert!(
        gap_l >= 1.0 && gap_r >= 1.0,
        "芯片与相邻汉字之间没有可见空隙：左 {gap_l:.1} 右 {gap_r:.1}"
    );
}

/// 中文习惯常写作 `文字\`code\`文字`（不带空格）。排版时会给芯片前后预留
/// 水平内边距，因此芯片既不会压到相邻汉字笔画，边框和汉字之间也有可见距离。
#[test]
fn code_chip_does_not_overlap_neighbors_when_no_space() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let ctx = ctx_with_fonts();
    let (galley, rects) = chip_layout(&ctx, &theme, &inlines_of("紧凑前文`x`紧凑后文"), theme.body);
    assert_eq!(rects.len(), 1, "应只有一个代码片，实际 {rects:?}");
    let chip = rects[0];
    let plain = crate::ast::inline_plain(&inlines_of("紧凑前文`x`紧凑后文"));
    let before = plain[..plain.find('x').expect("代码在所见文本里")]
        .chars()
        .count();
    // 相邻汉字自己的单元边界（按字形推进宽度算，和产品内的口径一致；
    // pos_from_cursor 有 0.3px 取整差，不能混用）。
    let row = &galley.rows[0];
    let gi = row
        .glyphs
        .iter()
        .position(|g| g.chr == 'x')
        .expect("代码字形");
    let code_l = row.glyphs[gi].pos.x;
    let code_r = row.glyphs[gi].pos.x + row.glyphs[gi].advance_width;
    let prev_right = row.glyphs[gi - 1].pos.x + row.glyphs[gi - 1].advance_width;
    let next_left = row.glyphs[gi + 1].pos.x;
    // 等宽单元与相邻汉字单元本身就有 ~0.5px 的推进宽度取整重叠，
    // 所以判据是：芯片绝不越过相邻单元边界，同时把代码单元（容 0.6px 取整）
    // 盖住——代码字母的墨迹在单元内居中，0.5px 的单元边缘不会切到笔画。
    assert!(
        chip.left() >= prev_right - 0.01 && chip.right() <= next_left + 0.01,
        "无空格时芯片越过相邻字形边界：芯片 [{:.1}, {:.1}]，可用区间 [{prev_right:.1}, {next_left:.1}]",
        chip.left(),
        chip.right()
    );
    assert!(
        chip.left() <= code_l + 0.6 && chip.right() >= code_r - 0.6,
        "避让把代码切掉太多了：芯片 {chip:?}，代码单元 {code_l:.1}..{code_r:.1}"
    );
    // 即便源文里没有空格，排版预留的内边距也应让边框与相邻汉字保持清晰空隙。
    let gap_l = chip.left() - prev_right;
    let gap_r = next_left - chip.right();
    assert!(
        gap_l >= 2.0 && gap_r >= 2.0,
        "无空格时芯片边框仍紧贴相邻汉字：左 {gap_l:.1} 右 {gap_r:.1}"
    );
    let _ = before;
}

/// 芯片竖向必须按「等宽字身框 + 上下各 2px」这条规则算，而不是按整行行高铺。
///
/// 判据只引用同一批字形度量（不用行高做绝对比较）：CI 的 Ubuntu runner 没有
/// 中文字体，标题行高是 35.0 而不是 macOS 的 43.0，任何「明显矮于行高」式的
/// 绝对断言都会把字体差异误判成产品缺陷。
#[test]
fn code_chip_in_heading_hugs_glyph_box_not_row_height() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let ctx = ctx_with_fonts();
    let size = theme.heading_size(1);
    let (galley, rects) = chip_layout(&ctx, &theme, &inlines_of("# 标题里带 `code` 的标题"), size);
    let chip = *rects.first().expect("标题里的代码片");
    let pad_y = crate::render::PAD_Y;
    let row_h = galley.rows[0].row.size.y;
    // 等宽字形自己的字身框高度（上伸 + 下延）。
    let mono = galley.rows[0]
        .glyphs
        .iter()
        .find(|gl| gl.chr == 'c')
        .expect("代码字形");
    let box_h = mono.font_height;
    assert!(
        (chip.height() - (box_h + 2.0 * pad_y)).abs() <= 0.1,
        "芯片高度不符合「字身框 + 上下各 {}px」规则：芯片 {:.1}，字身框 {:.1}，期望 {:.1}",
        pad_y,
        chip.height(),
        box_h,
        box_h + 2.0 * pad_y
    );
    // 参照：按整行行高铺的旧算法（行高减 2px）在两个平台上都不等于上面的规则值，
    // 所以这条断言足以区分新旧实现，同时不依赖具体字体。
    let old_row_based = row_h - 2.0;
    assert!(
        (old_row_based - (box_h + 2.0 * pad_y)).abs() > 0.5,
        "用例失去区分力：行高 {row_h:.1} 与字身框 {box_h:.1} 算出的高度几乎相同"
    );
    // 芯片也不能矮到切掉笔画（上伸 + 下延都要在里面）。
    assert!(
        chip.height() >= box_h,
        "芯片比字形字身框还矮，会切掉笔画：芯片 {:.1}，字身框 {box_h:.1}",
        chip.height()
    );
}

/// 标题样式的字号/字体/粗体/下划线/对齐/行距必须真正进入渲染出的 galley。
#[test]
fn heading_style_is_consumed_by_rendering() {
    use crate::theme::{HeadingAlign, HeadingStyle};
    let mut theme = Theme::get(crate::theme::ThemeKind::Light);
    theme.heading_styles[0] = HeadingStyle {
        size: 40.0,
        cjk: "苹方".to_string(),
        latin: "Georgia".to_string(),
        bold: true,
        underline: true,
        align: HeadingAlign::Center,
        lh: 1.8,
        space_before: 24.0,
        space_after: 16.0,
    };
    let ctx = ctx_with_fonts();
    let doc = Document::new("# 标题 Heading", None);
    let blocks = doc.blocks.clone();
    let outline: Vec<OutlineItem> = Vec::new();
    let folded: HashSet<usize> = HashSet::new();
    let mut images = ImageCache::new();
    let mut actions: Vec<Action> = Vec::new();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0));
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let c = ui.ctx().clone();
                let mut env = RenderEnv {
                    theme: &theme,
                    ctx: &c,
                    images: &mut images,
                    base_dir: None,
                    outline: &outline,
                    actions: &mut actions,
                    max_width: 600.0,
                    cross_sel: None,
                    folded: &folded,
                    group_tab: 0,
                    code_wrap: false,
                    quote_first: true,
                    quote_last: true,
                };
                for (i, b) in blocks.iter().enumerate() {
                    let _ = render_block(ui, i, b, &mut env, false);
                }
            });
        },
    );
    out.textures_delta.clear();
    let galley = out
        .shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("标题") => Some(t.galley.clone()),
            _ => None,
        })
        .or_else(|| {
            out.shapes.iter().find_map(|cs| match &cs.shape {
                egui::Shape::Vec(v) => v.iter().find_map(|s| match s {
                    egui::Shape::Text(t) if t.galley.text().contains("标题") => {
                        Some(t.galley.clone())
                    }
                    _ => None,
                }),
                _ => None,
            })
        })
        .expect("标题文本应被渲染");
    assert_eq!(
        galley.job.halign,
        egui::Align::Center,
        "对齐应进入 LayoutJob"
    );
    let sec = galley
        .job
        .sections
        .iter()
        .find(|s| galley.job.text[s.byte_range.start.0..s.byte_range.end.0].contains("标"))
        .expect("标题文字段");
    assert_eq!(sec.format.font_id.size, 40.0, "字号应取配置值");
    assert_eq!(
        sec.format.font_id.family,
        egui::FontFamily::Name("markd-hb-pf-georgia".into()),
        "字族应是中/英文字体与粗体的组合族"
    );
    assert!(sec.format.underline != egui::Stroke::NONE, "下划线应生效");
    let lh = sec.format.line_height.expect("应设置行高");
    assert!((lh - 72.0).abs() < 0.01, "行高 = 字号 × 行距：{lh}");
    assert!(
        (galley.size().y - 72.0).abs() < 1.5,
        "单行标题的排版高度必须等于 字号 × 行距：{}",
        galley.size().y
    );
}

/// 段落样式（设置 → 段落）必须真的进入普通段落的 LayoutJob：
/// 字号、组合字族、加粗 / 斜体 / 下划线、对齐、行高、首行缩进全部生效。
#[test]
fn paragraph_style_is_consumed_by_rendering() {
    use crate::theme::{HeadingAlign, ParagraphStyle};
    let mut theme = Theme::get(crate::theme::ThemeKind::Light);
    theme.paragraph = ParagraphStyle {
        indent: 2.0,
        cjk: "苹方".to_string(),
        latin: "Georgia".to_string(),
        size: 20.0,
        bold: true,
        underline: true,
        italic: true,
        align: HeadingAlign::Center,
        lh: 1.5,
        spacing: 16.0,
    };
    let ctx = ctx_with_fonts();
    let doc = Document::new("正文段落 Paragraph", None);
    let blocks = doc.blocks.clone();
    let outline: Vec<OutlineItem> = Vec::new();
    let folded: HashSet<usize> = HashSet::new();
    let mut images = ImageCache::new();
    let mut actions: Vec<Action> = Vec::new();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0));
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let c = ui.ctx().clone();
                let mut env = RenderEnv {
                    theme: &theme,
                    ctx: &c,
                    images: &mut images,
                    base_dir: None,
                    outline: &outline,
                    actions: &mut actions,
                    max_width: 600.0,
                    cross_sel: None,
                    folded: &folded,
                    group_tab: 0,
                    code_wrap: false,
                    quote_first: true,
                    quote_last: true,
                };
                for (i, b) in blocks.iter().enumerate() {
                    let _ = render_block(ui, i, b, &mut env, false);
                }
            });
        },
    );
    out.textures_delta.clear();
    let galley = out
        .shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("正文段落") => {
                Some(t.galley.clone())
            }
            egui::Shape::Vec(v) => v.iter().find_map(|s| match s {
                egui::Shape::Text(t) if t.galley.text().contains("正文段落") => {
                    Some(t.galley.clone())
                }
                _ => None,
            }),
            _ => None,
        })
        .expect("段落文本应被渲染");
    assert_eq!(
        galley.job.halign,
        egui::Align::Center,
        "对齐应进入 LayoutJob"
    );
    let sec = galley
        .job
        .sections
        .iter()
        .find(|s| galley.job.text[s.byte_range.start.0..s.byte_range.end.0].contains("正文"))
        .expect("段落文字段");
    assert_eq!(sec.format.font_id.size, 20.0, "字号应取段落配置值");
    assert_eq!(
        sec.format.font_id.family,
        egui::FontFamily::Name("markd-hb-pf-georgia".into()),
        "字族应是中/英文字体与粗体的组合族"
    );
    assert!(sec.format.underline != egui::Stroke::NONE, "下划线应生效");
    assert!(sec.format.italics, "斜体应生效");
    let lh = sec.format.line_height.expect("应设置行高");
    assert!((lh - 30.0).abs() < 0.01, "行高 = 字号 × 行距：{lh}");
    let first = galley.job.sections.first().expect("至少一段");
    assert!(
        (first.leading_space - 40.0).abs() < 0.01,
        "首行缩进 = 2 字符 × 20px：{}",
        first.leading_space
    );
}

/// 连续多个行内代码（如 `` `Infinity` `-Infinity` `NaN` ``）在任何绘制路径下
/// 都不能互相压住圆角边框：编辑态 `inline_job`（含段落样式）、渲染态
/// `build_layout` 都要留出可见间隙。
#[test]
fn adjacent_legacy_inline_codes_keep_visible_gap() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let ctx = ctx_with_fonts();
    let src = "`Infinity` `-Infinity` `NaN`";
    let inlines = inlines_of(src);
    let styles = crate::ast::inline_code_styles(&inlines);
    let bg = theme.inline_code_bg();

    let collect = |galley: &egui::Galley| -> Vec<egui::Rect> {
        crate::render::inline_code_bg_shapes_styled(galley, egui::Pos2::ZERO, &theme, &styles)
            .into_iter()
            .filter_map(|s| match s {
                egui::Shape::Rect(r) if r.fill == bg => Some(r.rect),
                _ => None,
            })
            .collect()
    };
    let assert_gaps = |label: &str, mut rects: Vec<egui::Rect>| {
        assert_eq!(
            rects.len(),
            3,
            "{label} 应画出 3 个独立代码片，实际 {rects:?}"
        );
        rects.sort_by(|a, b| a.left().total_cmp(&b.left()));
        for pair in rects.windows(2) {
            let gap = pair[1].left() - pair[0].right();
            assert!(
                gap >= 2.0,
                "{label} 相邻行内代码片重叠/贴边：{rects:?}，间隙 {gap:.2}"
            );
        }
    };

    // 编辑态（普通段落：inline_job + 段落样式）
    let mut job = crate::render::inline_job(src, &theme, theme.body, theme.text, 800.0, None, None);
    crate::render::apply_paragraph_layout(&mut job, &theme.paragraph, theme.text);
    let g_edit = ctx.fonts_mut(|f| f.layout_job(job));
    assert_gaps("编辑态", collect(&g_edit));

    // 渲染态
    let job = crate::render::build_layout(&inlines, &theme, theme.body, theme.text, false);
    let g_render = ctx.fonts_mut(|f| f.layout_job(job));
    assert_gaps("渲染态", collect(&g_render));
}
