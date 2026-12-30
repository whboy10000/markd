use super::*;

/// 行内公式墨迹的垂直中心必须与所在行正文文字的垂直中心对齐。
///
/// 之前按公式内部基线对齐文字基线，带上下标的行内公式整体偏低；现在改为
/// 以公式真实墨迹中心对齐同行正文字形（字体框中心），并保留水平占位偏移。
#[test]
fn inline_math_image_centers_on_text_line() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |_root| {});
    out.textures_delta.clear();
    let mut cache = ImageCache::new();
    let math = cache
        .math_shapes("x^2 + y^2", 16.0, MathDisplay::Inline)
        .expect("公式原生渲染失败");
    let marker = '\u{E000}';
    // 与真实排版一致：行内同时有正文字形和公式占位字形。
    let galley = ctx.fonts_mut(|f| {
        f.layout_no_wrap(
            format!("a{marker}"),
            egui::FontId::proportional(16.0),
            egui::Color32::WHITE,
        )
    });
    let scale = 1.0;
    let size = math.size * scale;
    let baseline = math.baseline * scale;
    // 墨迹偏移与生产代码（MathBuild::push）一致：段内左右各 1px 呼吸位，占位段
    // 只有一个字符、没有 extra_letter_spacing，所以不必再扣首字符位移。
    let ink_dx = 1.0 - math.ink.min.x * scale;
    let run = InlineMathRun {
        marker,
        math: Some(math),
        size,
        baseline,
        ink_dx,
        scale,
        tall: false,
    };
    let origin = egui::pos2(100.0, 50.0);
    let shapes = math_image_shapes(&galley, origin, &[run], theme.text, ctx.pixels_per_point());
    assert!(!shapes.is_empty(), "公式形状没有落到占位字符上");

    // 计算所有形状的包围盒。
    let bounds = shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Mesh(m) => Some(m.calc_bounds()),
            egui::Shape::Rect(r) => Some(r.rect),
            _ => None,
        })
        .fold(egui::Rect::NOTHING, |acc, r| acc.union(r));
    assert!(bounds.width() > 0.0 && bounds.height() > 0.0);
    // 公式墨迹中心必须落在同行正文字形的字体框中心上。
    let row = &galley.rows[0];
    let text_glyph = row
        .glyphs
        .iter()
        .find(|g| g.chr == 'a')
        .expect("应找到正文字形");
    let text_center = origin.y + row.pos.y + text_glyph.pos.y - text_glyph.font_ascent
        + text_glyph.font_height * 0.5;
    assert!(
        (bounds.center().y - text_center).abs() < 0.5,
        "公式墨迹中心未对齐文字中心：math_center={}, text_center={text_center}",
        bounds.center().y
    );
}

/// 回归：跨块选区高亮必须 ① 覆盖最后一个字（不能每行少一截）
/// ② 画在文字下层（否则蓝底盖住文字，看起来"字没了"）。
#[test]
fn cross_sel_highlight_covers_last_char_and_sits_behind_text() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0));
    let block = Block::Paragraph {
        content: vec![Inline::Text("abcde".to_string())],
        source: "abcde".to_string().into(),
    };
    let outline: Vec<OutlineItem> = Vec::new();
    let folded: HashSet<usize> = HashSet::new();
    let mut images = ImageCache::new();
    let mut actions: Vec<Action> = Vec::new();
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
                    max_width: 700.0,
                    cross_sel: Some((0, 0, 0, 5)),
                    folded: &folded,
                    group_tab: 0,
                    code_wrap: false,
                    quote_first: true,
                    quote_last: true,
                };
                let _ = render_block(ui, 0, &block, &mut env, false);
            });
        },
    );
    // 选区底色被塞进 Shape::Vec 里，先摊平再看
    fn flatten<'a>(s: &'a egui::Shape, out: &mut Vec<&'a egui::Shape>) {
        match s {
            egui::Shape::Vec(v) => {
                for x in v {
                    flatten(x, out);
                }
            }
            other => out.push(other),
        }
    }
    let mut flat: Vec<&egui::Shape> = Vec::new();
    for cs in &out.shapes {
        flatten(&cs.shape, &mut flat);
    }
    let mut sel: Option<(usize, egui::Rect)> = None;
    let mut txt: Option<(usize, egui::Rect)> = None;
    for (i, shape) in flat.iter().enumerate() {
        match shape {
            egui::Shape::Rect(r) if r.fill == theme.selection => sel = Some((i, r.rect)),
            egui::Shape::Text(t) if t.galley.text() == "abcde" => {
                txt = Some((i, egui::Rect::from_min_size(t.pos, t.galley.size())))
            }
            _ => {}
        }
    }
    let (sel_idx, sel_rect) = sel.expect("应画出选区底色");
    let (txt_idx, txt_rect) = txt.expect("应渲染文字");
    assert!(
        sel_rect.right() >= txt_rect.right() - 0.5,
        "选区右缘必须覆盖最后一个字：选区={sel_rect:?} 文字={txt_rect:?}"
    );
    assert!(
        sel_idx < txt_idx,
        "选区底色必须在文字之前绘制（垫在文字下层）：{sel_idx} vs {txt_idx}"
    );
    out.textures_delta.clear();
}

/// 双击选词边界：连续字母/数字/汉字算一个词，标点只选单字符。
#[test]
fn word_bounds_selects_word_or_char() {
    let t: Vec<char> = "hello 世界!".chars().collect();
    // "hello" = 0..5
    assert_eq!(word_bounds(&t, 2), (0, 5));
    // 空格（下标 5）只选它自己
    assert_eq!(word_bounds(&t, 5), (5, 6));
    // 连续汉字 "世界" = 6..8
    assert_eq!(word_bounds(&t, 6), (6, 8));
    assert_eq!(word_bounds(&t, 7), (6, 8));
    // 标点 "!" 只选单字符
    assert_eq!(word_bounds(&t, 8), (8, 9));
    // 空文本
    assert_eq!(word_bounds(&[], 0), (0, 0));
}

/// 单击链接文字的命中测试：渲染态按 AST 标签区间，编辑态按原始 Markdown。
#[test]
fn link_click_hit_test() {
    let inlines = crate::ast::parse_inline("看[这段](https://e.com)文字");
    assert_eq!(link_at(&inlines, 1).as_deref(), Some("https://e.com"));
    assert_eq!(link_at(&inlines, 3).as_deref(), Some("https://e.com"));
    assert_eq!(link_at(&inlines, 0), None);
    assert_eq!(link_at(&inlines, 4), None);

    let src = "看[这段](https://e.com)文字";
    assert_eq!(link_at_markdown(src, 2).as_deref(), Some("https://e.com"));
    assert_eq!(link_at_markdown(src, 4).as_deref(), Some("https://e.com"));
    assert_eq!(link_at_markdown(src, 0), None);
}

/// 编辑态排版必须保留原始字符，否则光标/字节偏移会和缓冲区错位。
#[test]
fn inline_job_keeps_raw_text() {
    let theme = Theme::get(ThemeKind::Light);
    let src = "**粗** *斜* `码` ~~删~~ [链](https://e.com) 普通文字";
    let job = inline_job(src, &theme, 16.0, theme.text, 400.0, None, None);
    assert_eq!(job.text, src, "排版后的文本必须与缓冲区完全一致");
}

/// 加粗文字的外观在「编辑态(inline_job)」与「渲染态(build_layout)」必须一致：
/// 都用 markd-bold 真粗体、都用普通正文色。否则鼠标离开加粗文字（退出编辑态）
/// 时会突然变色（强调色）且变细（wght 对静态字体不生效）。
#[test]
fn bold_looks_same_in_edit_and_render_modes() {
    use crate::ast::parse_inline;
    let theme = Theme::get(ThemeKind::Light);
    let bold_family = egui::FontFamily::Name("markd-bold".into());

    // 编辑态：**粗** 的正文段（egui 0.37 LayoutSection 无 text 字段，按 byte_range 取）
    let edit = inline_job("**粗体**", &theme, 16.0, theme.text, 400.0, None, None);
    let edit_bold = edit
        .sections
        .iter()
        .find(|s| {
            let (a, b) = (s.byte_range.start.0, s.byte_range.end.0);
            edit.text.get(a..b) == Some("粗体")
        })
        .expect("应有加粗正文段");
    assert_eq!(edit_bold.format.font_id.family, bold_family);
    assert_eq!(edit_bold.format.color, theme.text);

    // 渲染态：解析出的 Inline::Strong
    let inlines = parse_inline("**粗体**");
    let render = build_layout(&inlines, &theme, 16.0, theme.text, false);
    let render_bold = render
        .sections
        .iter()
        .find(|s| {
            let (a, b) = (s.byte_range.start.0, s.byte_range.end.0);
            render.text.get(a..b) == Some("粗体")
        })
        .expect("应有加粗正文段");
    assert_eq!(
        render_bold.format.font_id.family, bold_family,
        "渲染态加粗字体应与编辑态一致（真粗体），实际 {:?}",
        render_bold.format.font_id.family
    );
    assert_eq!(
        render_bold.format.color, theme.text,
        "渲染态加粗颜色应与编辑态一致（不变色），实际 {:?}",
        render_bold.format.color
    );
}

/// 加粗 `**…**` 与标题 / 斜体同口径：只有光标落在正文首字之前的插入点
/// 才露出这一对 `**`；点击加粗正文内部任意位置保持加粗渲染态，不展开标记。
#[test]
fn inline_job_reveals_bold_markers_only_before_first_char() {
    let theme = Theme::get(ThemeKind::Light);
    // "**粗**"：*0 *1 粗2 *3 *4；正文首字前的插入点是 2。
    for cursor in [2] {
        let job = inline_job(
            "**粗**",
            &theme,
            16.0,
            theme.text,
            400.0,
            Some(cursor),
            None,
        );
        // 首尾 section 即开头/结尾的标记：显现时是正常 16px 字体，
        // 隐藏时是 0.1px 透明字体。
        let first = job.sections.first().expect("应有排版段");
        let last = job.sections.last().expect("应有排版段");
        assert!(
            first.format.font_id.size >= 15.0 && last.format.font_id.size >= 15.0,
            "cursor={cursor} 时加粗标记应显现，实际 {job:?}"
        );
        // 露出的标记用普通字重，不能跟着加粗。
        assert_eq!(
            first.format.font_id.family,
            FontFamily::Proportional,
            "露出的 ** 应是普通字重"
        );
    }

    // 光标在加粗正文内部（首字之后 / 尾字）或 span 之外 → 仍隐藏，不展开。
    for cursor in [0, 1, 3, 4, 5] {
        let job = inline_job(
            "**粗**",
            &theme,
            16.0,
            theme.text,
            400.0,
            Some(cursor),
            None,
        );
        let first = job.sections.first().expect("应有排版段");
        let last = job.sections.last().expect("应有排版段");
        assert!(
            first.format.font_id.size < 1.0 && last.format.font_id.size < 1.0,
            "cursor={cursor} 时加粗标记应隐藏，实际 {job:?}"
        );
    }

    // `*斜*`（手打的星号斜体）的配对标记仍保持隐藏——按钮写的是 `<em>`，
    // 星号属于用户手写源码，藏起来更像渲染结果；`~~` 会随光标露出（见下一个用例）。
    let hex = inline_job("*斜*", &theme, 16.0, theme.text, 400.0, Some(1), None);
    let (first, last) = (
        hex.sections.first().expect("应有排版段"),
        hex.sections.last().expect("应有排版段"),
    );
    assert!(
        first.format.font_id.size < 1.0 && last.format.font_id.size < 1.0,
        "光标在 *斜* 内部时星号应保持隐藏，实际 {hex:?}"
    );
}

/// 斜体按钮写的是 `<em>…</em>`：只有光标落在斜体正文首字之前的插入点
/// （`<em>` 之后、首字之前，和标题首字露出 `#`、行内代码首字前露出反引号
/// 同一口径）才露出标签；点击斜体正文内部任意位置保持斜体渲染态，不展开标记。
#[test]
fn inline_job_reveals_em_tags_only_before_first_char() {
    let theme = Theme::get(ThemeKind::Light);
    // "<em>斜</em>"：0..4 是 `<em>`，4 是「斜」，5..10 是 `</em>`。
    let src = "<em>斜</em>";
    // 首字前的插入点：cursor == 4。此时一对标签都显现且为正体，正文保持斜体。
    let job = inline_job(src, &theme, 16.0, theme.text, 400.0, Some(4), None);
    let first = job.sections.first().expect("应有排版段");
    let last = job.sections.last().expect("应有排版段");
    assert!(
        first.format.font_id.size >= 15.0 && last.format.font_id.size >= 15.0,
        "cursor=4 时 <em> 标签应显现，实际 {job:?}"
    );
    assert!(
        !first.format.italics && !last.format.italics,
        "露出的 <em> 标签应是正体，否则看着像多打了字"
    );
    let body = job
        .sections
        .iter()
        .find(|s| s.byte_range.start.0 <= 4 && s.byte_range.end.0 > 4)
        .expect("应有正文段");
    assert!(body.format.italics, "cursor=4 时正文应保持斜体");

    // 点击斜体正文任意位置（含首字内部、末字之后、标签内部位置）或 span 外
    // → 标签保持隐藏，不进入部分源码模式。
    for cursor in [0, 1, 2, 3, 5, 6, 10, 11] {
        let job = inline_job(src, &theme, 16.0, theme.text, 400.0, Some(cursor), None);
        let first = job.sections.first().expect("应有排版段");
        let last = job.sections.last().expect("应有排版段");
        assert!(
            first.format.font_id.size < 1.0 && last.format.font_id.size < 1.0,
            "cursor={cursor} 时 <em> 标签应隐藏，实际 {job:?}"
        );
    }
}

/// 下划线按钮写的是 `<u>…</u>`（或带 style 的彩色开标签）：与标题 / 斜体同口径，
/// 只有光标落在正文首字之前才露出完整开闭标签；点击下划线正文内部保持渲染态。
/// 带 color style 的开标签长度不同，也要按实际长度计算首字前的插入点。
#[test]
fn inline_job_reveals_underline_tags_only_before_first_char() {
    let theme = Theme::get(ThemeKind::Light);
    let check = |src: &str, open_len: usize, close_start: usize, body: &str| {
        // 首字前 → 开闭标签都显现，且标签自身不带下划线，正文保持下划线。
        let job = inline_job(src, &theme, 16.0, theme.text, 700.0, Some(open_len), None);
        let first = job.sections.first().expect("应有排版段");
        let last = job.sections.last().expect("应有排版段");
        assert!(
            first.format.font_id.size >= 15.0 && last.format.font_id.size >= 15.0,
            "{src}: 首字前应露出下划线标签，实际 {job:?}"
        );
        assert_eq!(
            first.format.underline,
            egui::Stroke::NONE,
            "{src}: 露出的开标签不应带下划线"
        );
        assert_eq!(
            last.format.underline,
            egui::Stroke::NONE,
            "{src}: 露出的闭标签不应带下划线"
        );
        let text = job
            .sections
            .iter()
            .find(|sec| &job.text[sec.byte_range.start.0..sec.byte_range.end.0] == body)
            .expect("下划线正文段");
        assert_ne!(
            text.format.underline,
            egui::Stroke::NONE,
            "正文应保留下划线"
        );

        // 正文内部 / 标签内部 / span 之外 → 标签保持隐藏。
        let total = src.chars().count();
        for cursor in 0..=total {
            if cursor == open_len {
                continue;
            }
            let job = inline_job(src, &theme, 16.0, theme.text, 700.0, Some(cursor), None);
            let first = job.sections.first().expect("应有排版段");
            let last = job.sections.last().expect("应有排版段");
            assert!(
                first.format.font_id.size < 1.0 && last.format.font_id.size < 1.0,
                "{src}: cursor={cursor} 不应露出下划线标签，实际 {job:?}"
            );
        }
        assert!(close_start > open_len);
    };

    check("<u>下划线</u>", 3, 6, "下划线");
    let colored = r##"<u style="text-decoration-color:#22c55e">绿</u>"##;
    check(colored, 41, 42, "绿");
}

/// 删除线按钮写的是 `~~…~~`：与标题 / 斜体同口径，只有光标落在正文首字
/// 之前的插入点才露出这一对 `~~`；点击删除线正文内部保持渲染态，不展开标记。
#[test]
fn inline_job_reveals_strike_markers_only_before_first_char() {
    let theme = Theme::get(ThemeKind::Light);
    // "~~删~~"：0/1 是开标记，2 是「删」，3/4 是闭标记；首字前插入点是 2。
    let src = "~~删~~";
    for cursor in [2] {
        let job = inline_job(src, &theme, 16.0, theme.text, 400.0, Some(cursor), None);
        let first = job.sections.first().expect("应有排版段");
        let last = job.sections.last().expect("应有排版段");
        assert!(
            first.format.font_id.size >= 15.0 && last.format.font_id.size >= 15.0,
            "cursor={cursor} 时 ~~ 应显现，实际 {job:?}"
        );
        // 露出的标记本身不能带删除线，否则看着像多划了一道。
        assert!(
            first.format.strikethrough == egui::Stroke::NONE
                && last.format.strikethrough == egui::Stroke::NONE,
            "cursor={cursor} 时露出的 ~~ 不应带删除线"
        );
        // 正文仍然是删除线。
        let body = job
            .sections
            .iter()
            .find(|s| s.byte_range.start.0 <= 2 && s.byte_range.end.0 > 2)
            .expect("应有正文段");
        assert!(
            body.format.strikethrough != egui::Stroke::NONE,
            "cursor={cursor} 时正文应保持删除线"
        );
    }

    // 光标在删除线正文内部或 span 之外 → 仍隐藏，不展开。
    for cursor in [0, 1, 3, 4, 5] {
        let job = inline_job(src, &theme, 16.0, theme.text, 400.0, Some(cursor), None);
        let first = job.sections.first().expect("应有排版段");
        let last = job.sections.last().expect("应有排版段");
        assert!(
            first.format.font_id.size < 1.0 && last.format.font_id.size < 1.0,
            "cursor={cursor} 时 ~~ 应隐藏，实际 {job:?}"
        );
    }
}

/// 行内代码：只有光标落在正文首字之前（和标题首字露出 `#` 同一思想）才露出
/// 这一对反引号；光标进入代码内部/尾部不展开，避免点击时版式跳动。
#[test]
fn inline_job_reveals_code_ticks_only_at_content_start() {
    let theme = Theme::get(ThemeKind::Light);
    let code_size = 16.0 * 0.88;

    // 光标在正文首字之前（首反引号之后）→ 露出。
    let cursor = 1;
    let job = inline_job("`码`", &theme, 16.0, theme.text, 400.0, Some(cursor), None);
    let first = job.sections.first().expect("应有排版段");
    let last = job.sections.last().expect("应有排版段");
    for f in [&first.format, &last.format] {
        assert!(
            (f.font_id.size - code_size).abs() < 0.01,
            "cursor={cursor} 时行内代码的反引号应显现且用代码字号，实际 {job:?}"
        );
        assert_eq!(
            f.background,
            egui::Color32::TRANSPARENT,
            "背景交给圆角代码片绘制"
        );
    }

    // 光标在代码外、正文之后、尾反引号之后 → 全部隐藏，不触发展开。
    for cursor in [0, 2, 3] {
        let job = inline_job("`码`", &theme, 16.0, theme.text, 400.0, Some(cursor), None);
        let first = job.sections.first().expect("应有排版段");
        let last = job.sections.last().expect("应有排版段");
        assert!(
            first.format.font_id.size < 1.0 && last.format.font_id.size < 1.0,
            "cursor={cursor} 时不应露出反引号，实际 {job:?}"
        );
    }

    // 多反引号定界符：只在正文首字之前露出，正文内部不露出。
    let src = "``a`b``"; // 开闭各两个反引号，内容起于下标 2
    let revealed = inline_job(src, &theme, 16.0, theme.text, 400.0, Some(2), None);
    assert_eq!(
        revealed.sections.first().unwrap().format.font_id.size,
        code_size,
        "内容首字前应露出双反引号"
    );
    let inside = inline_job(src, &theme, 16.0, theme.text, 400.0, Some(3), None);
    assert!(
        inside.sections.first().unwrap().format.font_id.size < 1.0,
        "内容内部不应露出双反引号，实际 {inside:?}"
    );

    // 正文与反引号同字号，且文字使用行内代码配色。
    let job = inline_job("`码`", &theme, 16.0, theme.text, 400.0, Some(1), None);
    for section in &job.sections {
        assert!(
            (section.format.font_id.size - code_size).abs() < 0.01,
            "行内代码字号应为正文的 0.88：{}",
            section.format.font_id.size
        );
        assert_eq!(section.format.background, egui::Color32::TRANSPARENT);
        assert_eq!(section.format.color, theme.inline_code_fg());
    }
}

/// 光标落在链接源码范围内时露出 `[标签](地址)`（URL 用链接色），
/// 光标在链接外时仍隐藏标记、只显示带下划线的标签。
#[test]
fn inline_job_reveals_link_source_inside_span() {
    let theme = Theme::get(ThemeKind::Light);
    let src = "[点我](https://e.com)";

    // 光标在标签/地址里 → 露出完整源码，全部字符都是正常字号。
    for cursor in [1, 2, 5, 18] {
        let job = inline_job(src, &theme, 16.0, theme.text, 600.0, Some(cursor), None);
        assert!(
            job.sections.iter().all(|s| s.format.font_id.size >= 15.0),
            "cursor={cursor} 时链接源码应显现: {job:?}"
        );
    }

    // 露出的 URL 用链接色，方便辨认和修改（标签文字仍是正文色）。
    let job = inline_job(src, &theme, 16.0, theme.text, 600.0, Some(1), None);
    let url_section = job
        .sections
        .iter()
        .find(|s| s.format.color == theme.link && s.format.font_id.size >= 15.0)
        .expect("应能找到 URL 的排版段");
    assert_eq!(
        url_section.format.color, theme.link,
        "露出的 URL 应用链接色: {job:?}"
    );

    // 光标在链接外 → 方括号/圆括号仍隐藏，只剩标签文字。
    for cursor in [0, 19] {
        let job = inline_job(src, &theme, 16.0, theme.text, 600.0, Some(cursor), None);
        let first = job.sections.first().expect("应有排版段");
        let last = job.sections.last().expect("应有排版段");
        assert!(
            first.format.font_id.size < 1.0 && last.format.font_id.size < 1.0,
            "cursor={cursor} 时链接标记应隐藏: {job:?}"
        );
    }
}

/// 行内代码样式对齐方案 B / C：字号 0.88、品红/天蓝文字、透明背景
/// （圆角代码片由 inline_code_bg_shapes 单独绘制，选区蓝底自然盖在上面）。
#[test]
fn inline_code_uses_scheme_b_and_c() {
    for kind in [ThemeKind::Light, ThemeKind::Dark] {
        let theme = Theme::get(kind);
        for job in [
            inline_job("前 `码` 后", &theme, 16.0, theme.text, 400.0, None, None),
            build_layout(
                &crate::ast::parse_inline("前 `码` 后"),
                &theme,
                16.0,
                theme.text,
                false,
            ),
        ] {
            let chip = job
                .sections
                .iter()
                .find(|s| s.format.color == theme.inline_code_fg())
                .unwrap_or_else(|| panic!("{kind:?} 应有行内代码段：{job:?}"));
            assert_eq!(
                chip.format.background,
                egui::Color32::TRANSPARENT,
                "背景交给圆角代码片绘制，TextFormat 不再填底色"
            );
            assert_eq!(
                chip.format.font_id.family,
                egui::FontFamily::Name("markd-code-inline".into())
            );
            assert!(
                (chip.format.font_id.size - 16.0 * 0.88).abs() < 0.01,
                "行内代码字号应为正文的 0.88：{}",
                chip.format.font_id.size
            );
        }
    }
    // 方案 B / C 的具体配色。
    let light = Theme::get(ThemeKind::Light);
    assert_eq!(
        light.inline_code_bg(),
        egui::Color32::from_rgb(239, 241, 245)
    );
    assert_eq!(
        light.inline_code_fg(),
        egui::Color32::from_rgb(214, 51, 108)
    );
    assert_eq!(
        light.inline_code_border(),
        Some(egui::Color32::from_rgb(226, 230, 238))
    );
    let dark = Theme::get(ThemeKind::Dark);
    assert_eq!(
        dark.inline_code_fg(),
        egui::Color32::from_rgb(125, 211, 252)
    );
    assert_eq!(dark.inline_code_border(), None, "方案 C 不描边");
}

/// 落单的标记（用户正在输入、尚未闭合）仍要显现，否则按键像没生效。
#[test]
fn inline_job_shows_lone_bold_marker() {
    let theme = Theme::get(ThemeKind::Light);
    let job = inline_job("**粗体", &theme, 16.0, theme.text, 400.0, Some(2), None);
    let first = job.sections.first().expect("应有排版段");
    assert!(
        first.format.font_id.size >= 15.0,
        "未闭合的 ** 应显现: {job:?}"
    );
}

/// 行内代码片：代码段要有圆角底色；浅色方案 B 额外加一圈 1px 描边，
/// 深色方案 C 只铺底色。
#[test]
fn inline_code_pills_match_scheme_b_and_c() {
    for (kind, expected) in [(ThemeKind::Dark, 1usize), (ThemeKind::Light, 2usize)] {
        let theme = Theme::get(kind);
        egui::__run_test_ui(|ui| {
            let job = build_layout(
                &crate::ast::parse_inline("前 `码` 后"),
                &theme,
                16.0,
                theme.text,
                false,
            );
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            let shapes = inline_code_bg_shapes(&galley, Pos2::ZERO, &theme);
            assert_eq!(
                shapes.len(),
                expected,
                "{kind:?} 代码片形状数量不对（底色 + 可选描边）：{shapes:?}"
            );
            // 底色矩形应落在代码字符附近，而不是整行。
            match &shapes[0] {
                egui::Shape::Rect(r) => {
                    assert!(r.rect.width() > 0.0 && r.rect.width() < galley.size().x);
                    assert!(r.rect.left() > 0.0, "不应从行首开始：{:?}", r.rect);
                }
                other => panic!("代码片底色应为矩形：{other:?}"),
            }
        });
    }
}

/// 行内公式 `$…$` / `\(…\)` / `^…^`：定界符默认隐藏，只留公式正文；
/// 只有光标落在公式正文首字之前的插入点才露出两侧定界符，进入部分源码模式，
/// 与标题 / 行内代码 / 加粗同一口径；点在公式正文内部任意位置都不摊开源码。
#[test]
fn inline_job_reveals_math_delimiters_only_before_first_char() {
    let theme = Theme::get(ThemeKind::Light);
    let cases = [
        ("前 $x+y$ 后", '$', 1usize),
        (r"前 \(x+y\) 后", '\\', 2usize),
        ("^x+y^", '^', 1usize),
    ];
    for (src, open_ch, close_len) in cases {
        let chars: Vec<char> = src.chars().collect();
        let open_start = chars.iter().position(|&c| c == open_ch).expect("开定界符");
        let body_start = chars.iter().position(|&c| c == 'x').expect("公式首字");
        let body_end = chars.iter().rposition(|&c| c == open_ch || (open_ch == '\\' && c == '('))
            .filter(|_| open_ch != '\\')
            .unwrap_or_else(|| chars.iter().rposition(|&c| c == '\\').expect("闭定界符"));
        let span_end = body_end + if open_ch == '\\' { close_len } else { 1 };
        let delim_visible = |job: &egui::text::LayoutJob| {
            job.sections.iter().any(|sec| {
                if sec.format.font_id.size < 15.0 {
                    return false;
                }
                let a = src[..sec.byte_range.start.0].chars().count();
                let b = src[..sec.byte_range.end.0].chars().count();
                (a..b).any(|k| {
                    (open_start..body_start).contains(&k) || (body_end..span_end).contains(&k)
                })
            })
        };

        let job_none = inline_job(src, &theme, 16.0, theme.text, 400.0, None, None);
        assert_eq!(job_none.text, src, "排版文本必须保持与缓冲区一致");
        assert!(!delim_visible(&job_none), "{src:?} 无光标时定界符应隐藏：{job_none:?}");
        // 正文始终可见（不能被当成标记藏掉）。
        for sec in &job_none.sections {
            if sec.format.font_id.size < 15.0 {
                continue;
            }
            let a = src[..sec.byte_range.start.0].chars().count();
            let b = src[..sec.byte_range.end.0].chars().count();
            assert!(
                (a..b).all(|k| !(open_start..body_start).contains(&k)
                    && !(body_end..span_end).contains(&k)),
                "{src:?} 隐藏的只能是定界符，不能藏正文"
            );
        }
        // 没有光标 / 光标在公式外 / 开定界符后正文首字前以外 / 正文内部 / 尾部：
        // 定界符都隐藏。
        for cursor in [
            None,
            Some(0),
            Some(open_start),
            Some(body_start + 1),
            Some(body_end),
            Some(span_end),
            Some(chars.len()),
        ] {
            let job = inline_job(src, &theme, 16.0, theme.text, 400.0, cursor, None);
            assert!(
                !delim_visible(&job),
                "{src:?} cursor={cursor:?} 时定界符应隐藏：{job:?}"
            );
        }
        // 边界：光标恰好落在开定界符之后、正文首字之前 → 两侧定界符露出。
        let job = inline_job(
            src,
            &theme,
            16.0,
            theme.text,
            400.0,
            Some(body_start),
            None,
        );
        assert!(
            delim_visible(&job),
            "{src:?} 光标停在正文首字前时应露出定界符：{job:?}"
        );
    }
    // 金额写法不是公式，不能被拆成定界符 / 正文两套字号。
    let money = "价格 $5 和 $10";
    let job = inline_job(money, &theme, 16.0, theme.text, 400.0, None, None);
    assert!(
        job.sections.iter().all(|s| s.format.font_id.size >= 15.0),
        "金额里的 `$` 不应被当成公式定界符隐藏：{job:?}"
    );
}

/// 高亮 `==文字==` 与加粗 / 删除线同口径：只有光标落在 `==` 之后、正文首字
/// 之前的那个插入点才露出一对 `==`（部分源码模式）；点在正文内部任意位置都
/// 保持富文本显示。露出的标记本身不带高亮底色，否则看着像多涂了两个等号。
#[test]
fn inline_job_reveals_highlight_markers_only_before_first_char() {
    let theme = Theme::get(ThemeKind::Light);
    // "==高=="：0/1 是开标记，2 是「高」，3/4 是闭标记，插入点 2 在正文首字前。
    let src = "==高==";
    let job = inline_job(src, &theme, 16.0, theme.text, 400.0, Some(2), None);
    let first = job.sections.first().expect("应有排版段");
    let last = job.sections.last().expect("应有排版段");
    assert!(
        first.format.font_id.size >= 15.0 && last.format.font_id.size >= 15.0,
        "cursor=2 时 == 应显现，实际 {job:?}"
    );
    for f in [&first.format, &last.format] {
        assert_eq!(
            f.background,
            egui::Color32::TRANSPARENT,
            "露出的 == 不应带高亮底色"
        );
    }
    // 正文始终高亮。
    let body = job
        .sections
        .iter()
        .find(|s| s.byte_range.start.0 <= 2 && s.byte_range.end.0 > 2)
        .expect("应有正文段");
    assert_ne!(
        body.format.background,
        egui::Color32::TRANSPARENT,
        "正文应保持高亮底色"
    );

    // 光标在正文内部（3）、正文首字之后 / 标记之前 / 开标记之前 / 闭标记之后
    // 或没有光标 → 标记隐藏，正文仍高亮。
    for cursor in [None, Some(0), Some(1), Some(3), Some(4), Some(5)] {
        let job = inline_job(src, &theme, 16.0, theme.text, 400.0, cursor, None);
        let first = job.sections.first().expect("应有排版段");
        let last = job.sections.last().expect("应有排版段");
        assert!(
            first.format.font_id.size < 1.0 && last.format.font_id.size < 1.0,
            "cursor={cursor:?} 时 == 应隐藏，实际 {job:?}"
        );
        let body = job
            .sections
            .iter()
            .find(|s| s.byte_range.start.0 <= 2 && s.byte_range.end.0 > 2)
            .expect("应有正文段");
        assert_ne!(
            body.format.background,
            egui::Color32::TRANSPARENT,
            "cursor={cursor:?} 时正文应保持高亮底色"
        );
    }
}

/// 高亮底色可在设置里覆盖：渲染态与编辑态必须同时跟着变；
/// 深底色上文字自动切近白，浅底色沿用正文色。
#[test]
fn highlight_color_override_applies_in_both_modes_and_adapts_text() {
    use crate::ast::parse_inline;
    use crate::theme::{ColorOverrides, ThemeColor};

    let with_highlight = |rgb: [u8; 3]| {
        let mut o = ColorOverrides::default();
        o.set(ThemeColor::Highlight, Some(rgb));
        Theme::get_with_overrides(ThemeKind::Light, &o)
    };
    fn body_of<'a>(job: &'a egui::text::LayoutJob, text: &str) -> &'a egui::text::LayoutSection {
        job.sections
            .iter()
            .find(|s| job.text.get(s.byte_range.start.0..s.byte_range.end.0) == Some(text))
            .expect("应找到高亮正文段")
    }

    let dark = with_highlight([20, 40, 90]);
    let want_bg = egui::Color32::from_rgb(20, 40, 90);
    let want_fg = egui::Color32::from_rgb(250, 250, 250);
    assert_eq!(dark.highlight_bg(), want_bg, "覆盖必须真的写进主题");
    assert_eq!(dark.highlight_fg(), want_fg);
    let rendered = build_layout(&parse_inline("==高亮=="), &dark, 16.0, dark.text, false);
    let edit = inline_job("==高亮==", &dark, 16.0, dark.text, 400.0, None, None);
    for job in [&rendered, &edit] {
        let body = body_of(job, "高亮");
        assert_eq!(
            body.format.background, want_bg,
            "高亮底色应使用设置里的颜色"
        );
        assert_eq!(
            body.format.color, want_fg,
            "深底色上的文字应为近白，实际 {:?}",
            body.format.color
        );
    }

    let light = with_highlight([250, 240, 10]);
    let rendered = build_layout(&parse_inline("==高亮=="), &light, 16.0, light.text, false);
    let edit = inline_job("==高亮==", &light, 16.0, light.text, 400.0, None, None);
    for job in [&rendered, &edit] {
        let body = body_of(job, "高亮");
        assert_eq!(
            body.format.background,
            egui::Color32::from_rgb(250, 240, 10)
        );
        assert_eq!(
            body.format.color, light.text,
            "浅底色沿用正文色，实际 {:?}",
            body.format.color
        );
    }
}

/// 编辑态 galley 下标 → 所见下标的换算：**渲染时没藏起来的标记也要算标记**。
///
/// `<u>`、`[[双链]]`、`$公式$`、`[^脚注]`、`<span style=…>` 在编辑态里字号是正文
/// 大小（故意露出来方便改），只按字号判断会把它们算成可见字符，换算整体偏后，
/// 拖选/剪切于是多删选区后面几个字。
#[test]
fn plain_index_skips_markup_that_stays_visible() {
    let theme = Theme::get(ThemeKind::Light);
    let cases = [
        ("甲乙<u>下划线</u>丙丁", "甲乙下划线丙丁"),
        ("甲乙#双链目标{blue}丙丁", "甲乙#双链目标丙丁"),
        ("甲乙$E=mc^2$丙丁", "甲乙E=mc^2丙丁"),
        ("甲乙[^注释]丙丁", "甲乙注释丙丁"),
        (
            "甲乙<span style=\"color:red\">红色</span>丙丁",
            "甲乙红色丙丁",
        ),
        ("甲乙**加粗**丙丁", "甲乙加粗丙丁"),
        ("甲乙普通丙丁", "甲乙普通丙丁"),
    ];
    for (src, want) in cases {
        let job = crate::render::inline_job(src, &theme, theme.body, theme.text, 700.0, None, None);
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |_root| {});
        out.textures_delta.clear();
        let galley = ctx.fonts_mut(|f| f.layout_job(job));
        let want_chars: Vec<char> = want.chars().collect();
        for i in 0..=src.chars().count() {
            let got = crate::render::plain_char_index(&galley, want, i);
            // 期望：源码前 i 个字符里有多少是真正文——用 want 从头匹配算。
            let expect = plain_prefix_len(src, i, &want_chars);
            assert_eq!(
                got, expect,
                "{src:?} 第 {i} 个字符处换算错：got={got} expect={expect}"
            );
        }
    }
}

/// 纯测试用：源码前 `n` 个字符里、按 `want` 顺序能对上的正文个数。
fn plain_prefix_len(src: &str, n: usize, want: &[char]) -> usize {
    let chars: Vec<char> = src.chars().collect();
    let mut k = 0usize;
    for &ch in chars.iter().take(n) {
        if want.get(k) == Some(&ch) {
            k += 1;
        }
    }
    k
}

/// `<u>下划线</u>` 在编辑态也要藏掉标签、把文字真正置下划线。
///
/// 以前 `inline_job` 没有 `<u>` 分支：标签按正文字号原样显示，既难看，又让
/// 「编辑态看得见的字符」比 `plain()` 多出 7 个，拖选/剪切的字符换算整体后移
/// （剪切会多删选区后面几个字）。这里钉住两个结果：标签 0.1px、中间文字有下划线。
#[test]
fn edit_job_hides_underline_tags_and_underlines_text() {
    let theme = Theme::get(ThemeKind::Light);
    let job = crate::render::inline_job(
        "甲乙<u>下划线</u>丙",
        &theme,
        theme.body,
        theme.text,
        700.0,
        None,
        None,
    );
    assert_eq!(job.text, "甲乙<u>下划线</u>丙", "缓冲区必须是原始 Markdown");
    let tiny: Vec<&str> = job
        .sections
        .iter()
        .filter(|s| s.format.font_id.size < 1.0)
        .map(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0])
        .collect();
    assert_eq!(tiny, vec!["<u>", "</u>"], "标签必须藏起来，实际 {tiny:?}");
    let body = job
        .sections
        .iter()
        .find(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0] == "下划线")
        .expect("正文分段");
    assert_ne!(
        body.format.underline,
        egui::Stroke::NONE,
        "标签之间的文字要真的有下划线"
    );
}

/// 批注 span 的正文要按所见文本的字符下标登记区间，且标签/正文要把 HTML 实体还原。
#[test]
fn annotation_ranges_cover_visible_text_only() {
    let src = r#"前<span data-note="A &gt; B" data-tag="设计要点">重点文字</span>后"#;
    let inlines = crate::ast::parse_inline(src);
    let mut ranges = Vec::new();
    let mut pos = 0usize;
    crate::render::inline::collect_annotation_ranges(&inlines, &mut ranges, &mut pos);
    assert_eq!(pos, "前重点文字后".chars().count(), "标签不算字符位");
    assert_eq!(ranges.len(), 1);
    let a = &ranges[0];
    assert_eq!(a.start, 1);
    assert_eq!(a.end, 5);
    assert_eq!(a.note, "A > B", "实体应还原");
    assert_eq!(a.tag, "设计要点");
    assert_eq!(
        crate::render::inline::annotation_at(&inlines, 3).map(|a| a.note),
        Some("A > B".to_string())
    );
}

/// 书签标签在渲染态占 24px 透明槽位、不显示源码，并能在 galley 里定位出标记矩形；
/// 编辑态 inline_job 仍保留标签字符（TextEdit 光标下标不错位），但同样压成隐藏槽位。
#[test]
fn bookmark_tag_reserves_hidden_slot_and_marker_rect() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |_root| {});
    out.textures_delta.clear();
    let tag = "<a id=\"markd-bookmark-1\"></a>";
    let src = format!("前{tag}后");
    let inlines = crate::ast::parse_inline(&src);
    let ids = bookmark_ids_in_inlines(&inlines);
    assert_eq!(ids, vec!["markd-bookmark-1".to_string()]);
    let mut math_images = ImageCache::new();
    let mut math = MathBuild::new(&ctx, math_images.math_cache(), 600.0);
    let job = build_layout_with_math(&inlines, &theme, 15.0, theme.text, false, &mut math);
    assert!(
        job.text.contains(BOOKMARK_SLOT_CHAR),
        "渲染态应插入透明占位字符：{:?}",
        job.text
    );
    assert!(
        !job.text.contains("markd-bookmark-1"),
        "渲染态不应显示书签源码：{:?}",
        job.text
    );
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    let rects = bookmark_marker_rects(&galley, egui::pos2(10.0, 20.0), &ids);
    assert_eq!(rects.len(), 1);
    assert_eq!(rects[0].0, "markd-bookmark-1");
    assert!((rects[0].1.width() - 18.0).abs() < 0.01);
    assert!(rects[0].1.min.x > 10.0 && rects[0].1.max.x < galley.rect.width() + 10.0);

    // 编辑态：缓冲区的字符一个不少，但标签段是 0.1px 透明字。
    let job_edit = inline_job(&src, &theme, 15.0, theme.text, 600.0, Some(0), None);
    assert_eq!(job_edit.text, src);
    let tag_section = job_edit
        .sections
        .iter()
        .find(|s| &job_edit.text[s.byte_range.start.0..s.byte_range.end.0] == tag)
        .expect("标签应是独立分段");
    assert!(tag_section.format.font_id.size <= 0.5);
    assert_eq!(tag_section.format.color, egui::Color32::TRANSPARENT);
    // 有真实字体时 0.1px 透明字推进量接近 0，需要正字距把整段标签撑到 24px 槽位。
    assert!(
        tag_section.format.extra_letter_spacing > 0.0,
        "长书签标签应用正字距撑开到 24px 槽位"
    );
    let galley_edit = ctx.fonts_mut(|f| f.layout_job(job_edit));
    let rects_edit = bookmark_marker_rects(&galley_edit, egui::pos2(0.0, 0.0), &[]);
    assert_eq!(rects_edit.len(), 1, "编辑态应能从 galley 扫描出书签标签");
    assert_eq!(rects_edit[0].0, "markd-bookmark-1");
}

/// 正文书签小方块固定使用紫色主题（浅色 #6366f1 / 深色 #8b93ff），
/// 不跟随默认偏蓝的 `theme.accent`，也不再写死橙色。
#[test]
fn bookmark_marker_body_uses_purple_theme() {
    for kind in [ThemeKind::Light, ThemeKind::Dark] {
        let theme = Theme::get(kind);
        let ctx = egui::Context::default();
        let mut warm = ctx.run_ui(egui::RawInput::default(), |_| {});
        warm.textures_delta.clear();
        let src = "前<a id=\"markd-bookmark-1\"></a>后";
        let job = inline_job(src, &theme, 15.0, theme.text, 600.0, Some(0), None);
        let galley = ctx.fonts_mut(|f| f.layout_job(job));
        let ids: Vec<String> = Vec::new();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 200.0),
                )),
                ..Default::default()
            },
            |root| {
                let ui = egui::Ui::new(
                    root.ctx().clone(),
                    egui::Id::unique("bookmark_marker_theme_ui"),
                    egui::UiBuilder::default().max_rect(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400.0, 200.0),
                    )),
                );
                let rects =
                    crate::render::bookmark_marker_rects(&galley, egui::pos2(20.0, 20.0), &ids);
                assert_eq!(rects.len(), 1, "galley 中应解析出书签标记位置");
                draw_bookmark_markers(&ui, &theme, &galley, egui::pos2(20.0, 20.0), 0, &ids);

                let mut has_accent_body = false;
                let mut has_old_orange = false;
                ui.painter().for_each_shape(|cs| {
                    if let egui::Shape::Rect(r) = &cs.shape {
                        if r.fill == theme.bookmark_color() && (r.rect.width() - 18.0).abs() < 1.5 {
                            has_accent_body = true;
                        }
                        if r.fill == egui::Color32::from_rgb(217, 134, 59) {
                            has_old_orange = true;
                        }
                    }
                });
                assert!(
                    has_accent_body,
                    "正文书签标记主体应使用 theme.bookmark_color() 紫色"
                );
                assert_ne!(
                    theme.bookmark_color(),
                    theme.accent,
                    "书签紫色不应跟随默认偏蓝的 theme.accent"
                );
                assert!(!has_old_orange, "不应再画旧橙色书签标记");
            },
        );
        out.textures_delta.clear();
    }
}

/// 带颜色的下划线：渲染态下划线颜色取 `text-decoration-color`，文字颜色不变，
/// 后续普通正文不再带下划线。
#[test]
fn colored_underline_draws_colored_line_without_changing_text_color() {
    let theme = Theme::get(ThemeKind::Light);
    let inl = crate::ast::parse_inline(r##"<u style="text-decoration-color:#ef4444">红字</u>正"##);
    let job = crate::render::build_layout(&inl, &theme, theme.body, theme.text, false);
    let red = Color32::from_rgb(0xef, 0x44, 0x44);
    let slice = |s: &egui::text::LayoutSection| &job.text[s.byte_range.start.0..s.byte_range.end.0];
    let body = job
        .sections
        .iter()
        .find(|s| slice(s) == "红字")
        .expect("应找到「红字」分段");
    assert_eq!(body.format.underline.color, red, "下划线颜色应取设置色");
    assert_eq!(
        body.format.color, theme.text,
        "文字颜色不能被下划线颜色改掉"
    );
    let tail = job
        .sections
        .iter()
        .find(|s| slice(s) == "正")
        .expect("应找到后续正文「正」");
    assert_eq!(
        tail.format.underline,
        egui::Stroke::NONE,
        "标签外的文字不应有下划线"
    );
}

/// 编辑态：带颜色的 `<u style="…">` 开标签同样隐藏（0.1px），中间文字用该颜色画线，
/// 否则编辑态的可见字符比 `plain()` 多出整个标签，拖选/剪切的字符换算会错位。
#[test]
fn edit_job_hides_colored_underline_tag_and_underlines_with_color() {
    let theme = Theme::get(ThemeKind::Light);
    let src = r##"甲<u style="text-decoration-color:#22c55e">绿</u>乙"##;
    let job = crate::render::inline_job(src, &theme, theme.body, theme.text, 700.0, None, None);
    assert_eq!(job.text, src, "缓冲区必须保留原始 Markdown");
    let slice = |s: &egui::text::LayoutSection| &job.text[s.byte_range.start.0..s.byte_range.end.0];
    let tiny: Vec<&str> = job
        .sections
        .iter()
        .filter(|s| s.format.font_id.size < 1.0)
        .map(slice)
        .collect();
    assert_eq!(
        tiny,
        vec![r##"<u style="text-decoration-color:#22c55e">"##, "</u>"],
        "带颜色的下划线标签必须整段藏起来"
    );
    let body = job
        .sections
        .iter()
        .find(|s| slice(s) == "绿")
        .expect("正文分段");
    assert_eq!(
        body.format.underline.color,
        Color32::from_rgb(0x22, 0xc5, 0x5e),
        "编辑态下划线颜色应取标签里的 style 颜色"
    );
    assert_eq!(body.format.color, theme.text, "文字颜色不变");
}

/// 同位置插入两个书签：两个 18px 标记必须各占一个 24px 槽位、不重叠；
/// 渲染态与编辑态的槽位宽度和间距一致（之前渲染态负 3px 叠在一起、编辑态
/// 标签被 0.1px 字的 2px 实际推进撑到 80px 宽）。
#[test]
fn adjacent_bookmark_slots_do_not_overlap_in_both_states() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |_root| {});
    out.textures_delta.clear();
    let tag1 = "<a id=\"markd-bookmark-1\"></a>";
    let tag2 = "<a id=\"markd-bookmark-2\"></a>";
    let src = format!("前{tag1}{tag2}后");
    let inlines = crate::ast::parse_inline(&src);
    let ids = bookmark_ids_in_inlines(&inlines);
    assert_eq!(ids.len(), 2);
    let mut math_images = ImageCache::new();
    let mut math = MathBuild::new(&ctx, math_images.math_cache(), 600.0);
    let job = build_layout_with_math(&inlines, &theme, 15.0, theme.text, false, &mut math);
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    let rects = bookmark_marker_rects(&galley, egui::pos2(0.0, 0.0), &ids);
    assert_eq!(rects.len(), 2);
    let gap = rects[1].1.left() - rects[0].1.right();
    // 槽位目标宽度 24px，但 0.1px 透明占位字的实际推进量随平台字体回退而变，
    // 保留「不重叠 + 至少 3px 呼吸位」这条跨平台不变量即可。
    assert!(gap >= 3.0, "渲染态两个书签应留出呼吸间距，实际 gap={gap}");
    let pitch = rects[1].1.center().x - rects[0].1.center().x;
    assert!(
        (21.0..=25.0).contains(&pitch),
        "渲染态相邻书签槽位中心应相距约 24px：{pitch:.2}，{:?}",
        rects.iter().map(|(_, r)| r.center().x).collect::<Vec<_>>()
    );

    let job_edit = inline_job(&src, &theme, 15.0, theme.text, 600.0, Some(0), None);
    let galley_edit = ctx.fonts_mut(|f| f.layout_job(job_edit));
    let rects_edit = bookmark_marker_rects(&galley_edit, egui::pos2(0.0, 0.0), &[]);
    assert_eq!(rects_edit.len(), 2);
    let gap_edit = rects_edit[1].1.left() - rects_edit[0].1.right();
    assert!(
        gap_edit >= 3.0,
        "编辑态两个书签应留出呼吸间距，实际 gap={gap_edit}"
    );
    assert!(
        (galley_edit.rect.width() - galley.rect.width()).abs() <= 3.0,
        "两态书签槽位总宽应一致：render={} edit={}",
        galley.rect.width(),
        galley_edit.rect.width()
    );

    // 段首书签也要有完整槽位，不能因为首字形不吃字距而压到后面的字上。
    let src0 = format!("{tag1}后");
    let in0 = crate::ast::parse_inline(&src0);
    let ids0 = bookmark_ids_in_inlines(&in0);
    let mut math0_images = ImageCache::new();
    let mut math0 = MathBuild::new(&ctx, math0_images.math_cache(), 600.0);
    let job0 = build_layout_with_math(&in0, &theme, 15.0, theme.text, false, &mut math0);
    let g0 = ctx.fonts_mut(|f| f.layout_job(job0));
    let r0 = bookmark_marker_rects(&g0, egui::pos2(0.0, 0.0), &ids0);
    assert_eq!(r0.len(), 1);
    assert!(
        r0[0].1.min.x >= 0.0 && r0[0].1.max.x <= 26.0,
        "段首书签标记应完整落在自身槽位内，实际 {:?}",
        r0[0].1
    );
}

/// 编辑态书签图标必须放在标签槽位空白里，不能压到前一个汉字或后一个汉字；
/// 行尾书签也要落在最后一个字右侧。覆盖不同字号与标签前后光标位置
/// （之前编辑态用 pos_from_cursor 估算槽位，会在部分字号/光标下偏左压字）。
#[test]
fn edit_bookmark_marker_never_covers_neighboring_text() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let mut warm = ctx.run_ui(egui::RawInput::default(), |_root| {});
    warm.textures_delta.clear();
    let tag = "<a id=\"markd-bookmark-1\"></a>";
    let srcs = [
        format!("哈哈哈{tag}哈哈哈"),
        format!("哈哈哈{tag}"),
        format!("{tag}哈哈哈"),
    ];
    for src in &srcs {
        let total = src.chars().count();
        let tag_start = src.find(tag).unwrap();
        let tag_char_start = src[..tag_start].chars().count();
        let tag_char_end = tag_char_start + tag.chars().count();
        for size in [15.0_f32, 16.0, 18.0] {
            for caret in [
                0usize,
                tag_char_start,
                tag_char_start + 8,
                tag_char_end,
                total,
            ] {
                let caret = caret.min(total);
                let job = inline_job(src, &theme, size, theme.text, 700.0, Some(caret), None);
                let galley = ctx.fonts_mut(|f| f.layout_job(job));
                let rects = bookmark_marker_rects(&galley, egui::pos2(0.0, 0.0), &[]);
                assert_eq!(rects.len(), 1, "src={src:?} size={size} caret={caret}");
                let marker = rects[0].1;
                let mut acc = 0usize;
                for row in &galley.rows {
                    let n = row.char_count_including_newline().0;
                    let (rs, re) = (acc, acc + n);
                    acc = re;
                    if tag_char_start >= rs && tag_char_start < re {
                        let lo = tag_char_start - rs;
                        let hi = tag_char_end - rs;
                        if let Some(prev) = row.glyphs.get(lo.wrapping_sub(1)) {
                            let prev_right = row.pos.x + prev.pos.x + prev.advance_width;
                            assert!(
                                marker.left() >= prev_right + 1.0,
                                "图标压到前一个字符：src={src:?} size={size} caret={caret} \
                                 prev_right={prev_right:.2} marker={marker:?}"
                            );
                        }
                        if let Some(next) = row.glyphs.get(hi) {
                            let next_left = row.pos.x + next.pos.x;
                            assert!(
                                marker.right() <= next_left - 1.0,
                                "图标压到后一个字符：src={src:?} size={size} caret={caret} \
                                 next_left={next_left:.2} marker={marker:?}"
                            );
                        }
                        break;
                    }
                }
            }
        }
    }
}

/// 右键点击书签标记应上报 `context`（携带书签 id 与屏幕位置），而不是
/// 走左键的 `clicked` 打开弹窗；左键仍只上报 `clicked`。
#[test]
fn bookmark_marker_click_buttons_are_distinguished() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let mut warm = ctx.run_ui(egui::RawInput::default(), |_| {});
    warm.textures_delta.clear();
    let src = "前<a id=\"markd-bookmark-1\"></a>后";
    let inlines = crate::ast::parse_inline(src);
    let ids = bookmark_ids_in_inlines(&inlines);
    let mut math_images = ImageCache::new();
    let mut math = MathBuild::new(&ctx, math_images.math_cache(), 600.0);
    let job = build_layout_with_math(&inlines, &theme, 15.0, theme.text, false, &mut math);
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    let origin = egui::pos2(20.0, 20.0);
    let rect = bookmark_marker_rects(&galley, origin, &ids)[0].1;
    let center = rect.center();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 200.0));

    let frame = |ctx: &egui::Context, events: Vec<egui::Event>| {
        let raw = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let mut hit = None;
        let mut out = ctx.run_ui(raw, |root| {
            let ui = egui::Ui::new(
                root.ctx().clone(),
                egui::Id::unique("bookmark_marker_click_test"),
                egui::UiBuilder::default().max_rect(screen),
            );
            hit = Some(draw_bookmark_markers(&ui, &theme, &galley, origin, 0, &ids));
        });
        out.textures_delta.clear();
        hit.unwrap()
    };
    let moved = || vec![egui::Event::PointerMoved(center)];
    let button = |button: egui::PointerButton, pressed: bool| {
        vec![egui::Event::PointerButton {
            pos: center,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]
    };
    // egui 的命中测试使用上一帧的控件矩形，所以先跑一帧让标记完成注册。
    let _ = frame(&ctx, moved());

    // 右键：按下帧不触发，抬起帧上报 context。
    let down = frame(&ctx, button(egui::PointerButton::Secondary, true));
    assert!(down.clicked.is_none() && down.context.is_none());
    let up = frame(&ctx, button(egui::PointerButton::Secondary, false));
    let (id, pos) = up.context.expect("右键书签应上报上下文菜单");
    assert_eq!(id, "markd-bookmark-1");
    assert!((pos.x - center.x).abs() < 1.0 && (pos.y - center.y).abs() < 1.0);
    assert!(up.clicked.is_none(), "右键不应同时触发左键点击");

    // 左键：只上报 clicked，不弹右键菜单。
    let _ = frame(&ctx, button(egui::PointerButton::Primary, true));
    let up = frame(&ctx, button(egui::PointerButton::Primary, false));
    assert_eq!(up.clicked.as_deref(), Some("markd-bookmark-1"));
    assert!(up.context.is_none(), "左键不应触发右键菜单");
}

#[test]
fn hash_tag_uses_hash_pill_with_hidden_color_suffix() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let mut warm = ctx.run_ui(egui::RawInput::default(), |_| {});
    warm.textures_delta.clear();
    let src = "前 #重点{blue} 后";
    let inlines = crate::ast::parse_inline(src);
    let job = build_layout(&inlines, &theme, 15.0, theme.text, false);
    assert_eq!(
        job.text, "前 #重点 后",
        "渲染态显示井号与内容，不显示颜色后缀"
    );
    let find = |key: &str| -> &egui::text::LayoutSection {
        job.sections
            .iter()
            .find(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0] == key)
            .unwrap_or_else(|| panic!("缺少分段 {key}: {:?}", job.sections))
    };
    let hash = find("#");
    let body = find("重点");
    let want_bg = egui::Color32::from_rgb(231, 243, 255);
    let want_ink = egui::Color32::from_rgb(28, 95, 168);
    assert_eq!(hash.format.strikethrough.width, -1.0, "`#` 标记新胶囊开始");
    assert_eq!(hash.format.strikethrough.color, want_bg);
    assert!(
        hash.format.color.a() < 255,
        "`#` 应比正文淡（约 0.6 透明度）"
    );
    assert_eq!(
        hash.format.color,
        egui::Color32::from_rgba_unmultiplied(want_ink.r(), want_ink.g(), want_ink.b(), 153)
    );
    assert_eq!(body.format.strikethrough.width, 0.0, "正文续接同一胶囊");
    assert_eq!(body.format.strikethrough.color, want_bg);
    assert_eq!(body.format.color, want_ink);
    assert!((body.format.font_id.size - 15.0 * 0.93).abs() < 0.01);
    assert!(body.format.extra_letter_spacing >= 0.14);

    // 编辑态：胶囊保持显示，颜色后缀被压成 0.1px 隐藏标记，光标在标签里也不拆开。
    let edit = inline_job(src, &theme, 15.0, theme.text, 600.0, Some(6), None);
    let suffix = edit
        .sections
        .iter()
        .find(|s| &edit.text[s.byte_range.start.0..s.byte_range.end.0] == "{blue}")
        .expect("颜色后缀应是独立隐藏段");
    assert!(suffix.format.font_id.size < 0.5);
    assert_eq!(suffix.format.color, egui::Color32::TRANSPARENT);
    let galley = ctx.fonts_mut(|f| f.layout_job(edit));
    // 编辑态下标换算：后三个字符（{blue}）不可见，但 `#` 与内容必须可见。
    let mut plain = String::new();
    crate::ast::plain_inline(src, &mut plain);
    assert_eq!(plain, "前 #重点 后");
    assert_eq!(crate::render::plain_char_index(&galley, &plain, 7), 5);
}

#[test]
fn hash_tag_hover_changes_pill_background_and_shadow() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let mut warm = ctx.run_ui(egui::RawInput::default(), |_| {});
    warm.textures_delta.clear();
    let inlines = crate::ast::parse_inline("#灵感{blue}");
    let job = build_layout(&inlines, &theme, 15.0, theme.text, false);
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    let origin = egui::pos2(10.0, 10.0);
    let base = crate::render::tag_bg_shapes(&galley, origin, &theme, None);
    let hover_pos = crate::render::tag_content_rows(&galley, origin, 0, 1 + "灵感".chars().count())
        .first()
        .map(|(r, _)| r.center())
        .expect("应能定位标签矩形");
    let hover = crate::render::tag_bg_shapes(&galley, origin, &theme, Some(hover_pos));
    let fill_count = |shapes: &[egui::Shape], color: egui::Color32| -> usize {
        shapes
            .iter()
            .filter(|s| matches!(s, egui::Shape::Rect(r) if r.fill == color))
            .count()
    };
    let base_bg = egui::Color32::from_rgb(231, 243, 255);
    let hover_bg = egui::Color32::from_rgb(217, 236, 255);
    assert_eq!(fill_count(&base, base_bg), 1, "常态应有一层胶囊底色");
    assert_eq!(fill_count(&base, hover_bg), 0);
    assert_eq!(fill_count(&hover, hover_bg), 1, "悬停底色应切到 --bg-hover");
    assert_eq!(fill_count(&hover, base_bg), 0);
    assert!(hover.len() > base.len(), "悬停应增加阴影与更深描边");
}

/// 编辑态 `<sup>` / `<sub>`：标签隐藏，内容缩字号并分别贴行顶 / 行底。
#[test]
fn inline_job_renders_superscript_and_subscript_valign() {
    let theme = Theme::get(ThemeKind::Light);
    let job = inline_job(
        "x<sup>2</sup> y<sub>1</sub>",
        &theme,
        16.0,
        theme.text,
        400.0,
        None,
        None,
    );
    let sup = job.sections.iter().find(|s| {
        s.format.valign == egui::Align::TOP && (s.format.font_id.size - 16.0 * 0.72).abs() < 0.01
    });
    let sub = job.sections.iter().find(|s| {
        s.format.valign == egui::Align::BOTTOM && (s.format.font_id.size - 16.0 * 0.72).abs() < 0.01
    });
    assert!(sup.is_some(), "上标应缩小并贴行顶");
    assert!(sub.is_some(), "下标应缩小并贴行底");
}

/// 编辑态 `<sup>` / `<sub>`：与加粗同一口径，只有光标在正文首字前一个插入点
/// 才露出正常字号的标签，点在正文内部或尾部都隐藏。
#[test]
fn inline_job_reveals_sup_sub_tags_only_before_first_char() {
    let theme = Theme::get(ThemeKind::Light);
    // "x<sup>2</sup>"：开标签在 1..6，正文「2」在 6，插入点 6 在首字前。
    let src = "x<sup>2</sup>";
    let hidden = inline_job(src, &theme, 16.0, theme.text, 400.0, Some(7), None);
    assert!(
        hidden.sections.iter().all(|s| {
            let text = &hidden.text[s.byte_range.start.0..s.byte_range.end.0];
            !(text.contains("<sup>") || text.contains("</sup>")) || s.format.font_id.size < 1.0
        }),
        "光标在正文内部时 sup 标签应隐藏：{hidden:?}"
    );
    let revealed = inline_job(src, &theme, 16.0, theme.text, 400.0, Some(6), None);
    let open = revealed
        .sections
        .iter()
        .find(|s| revealed.text[s.byte_range.start.0..s.byte_range.end.0].contains("<sup>"))
        .expect("应有开标签段");
    let close = revealed
        .sections
        .iter()
        .find(|s| revealed.text[s.byte_range.start.0..s.byte_range.end.0].contains("</sup>"))
        .expect("应有闭标签段");
    assert!(
        open.format.font_id.size >= 15.0 && open.format.valign == egui::Align::BOTTOM,
        "开标签应按正常字号显示，不跟着变成上标：{:?}",
        open.format
    );
    assert!(
        close.format.font_id.size >= 15.0 && close.format.valign == egui::Align::BOTTOM,
        "闭标签应按正常字号显示：{:?}",
        close.format
    );

    // 下标同理：`x<sub>1</sub>` 的正文首字插入点也是开标签之后。
    let src = "x<sub>1</sub>";
    let hidden = inline_job(src, &theme, 16.0, theme.text, 400.0, Some(7), None);
    assert!(
        hidden.sections.iter().all(|s| {
            let text = &hidden.text[s.byte_range.start.0..s.byte_range.end.0];
            !(text.contains("<sub>") || text.contains("</sub>")) || s.format.font_id.size < 1.0
        }),
        "光标在正文内部时 sub 标签应隐藏：{hidden:?}"
    );
    let revealed = inline_job(src, &theme, 16.0, theme.text, 400.0, Some(6), None);
    let open = revealed
        .sections
        .iter()
        .find(|s| revealed.text[s.byte_range.start.0..s.byte_range.end.0].contains("<sub>"))
        .expect("应有开标签段");
    assert!(
        open.format.font_id.size >= 15.0 && open.format.valign == egui::Align::BOTTOM,
        "sub 开标签应按正常字号显示：{:?}",
        open.format
    );
}

/// 表格编辑态的行内排版：`<span style=…>` 字体颜色 / 高亮底色标签隐藏成
/// 富文本，只有光标在正文首字前一个插入点才露出；正文内部点击不展开。
#[test]
fn table_inline_job_hides_color_and_background_spans_until_before_first_char() {
    let theme = Theme::get(ThemeKind::Light);
    let src = "<span style=\"color:#ff0000\">红字</span>";
    let open_len = "<span style=\"color:#ff0000\">".chars().count();
    let inside = open_len + 1;
    let hidden = inline_job_for_table(src, &theme, 16.0, theme.text, 400.0, Some(inside), None);
    assert!(
        hidden.sections.iter().all(|s| {
            let text = &hidden.text[s.byte_range.start.0..s.byte_range.end.0];
            !(text.contains("<span") || text.contains("</span>")) || s.format.font_id.size < 1.0
        }),
        "光标点在彩色正文内部时 span 标签应隐藏：{hidden:?}"
    );
    let body = hidden
        .sections
        .iter()
        .find(|s| hidden.text[s.byte_range.start.0..s.byte_range.end.0].contains("红字"))
        .expect("正文段");
    assert_eq!(
        body.format.color,
        egui::Color32::from_rgb(0xff, 0, 0),
        "正文应显示为 span 指定的前景色"
    );
    assert_eq!(
        body.format.font_id.size, 16.0,
        "正文不能因为隐藏 span 而改变字号"
    );

    let revealed = inline_job_for_table(src, &theme, 16.0, theme.text, 400.0, Some(open_len), None);
    let open = revealed
        .sections
        .iter()
        .find(|s| revealed.text[s.byte_range.start.0..s.byte_range.end.0].contains("<span"))
        .expect("应有开标签段");
    let close = revealed
        .sections
        .iter()
        .find(|s| revealed.text[s.byte_range.start.0..s.byte_range.end.0].contains("</span>"))
        .expect("应有闭标签段");
    assert!(
        open.format.font_id.size >= 15.0 && close.format.font_id.size >= 15.0,
        "光标在正文首字前时 span 标签应露出"
    );
    // 露出的标签本身按外层默认色显示，不带红色。
    assert_eq!(
        open.format.color, theme.text,
        "露出的开标签不应跟着变成红色"
    );

    let bg_src = "<span style=\"background:#203040\">深底</span>";
    let bg = inline_job_for_table(bg_src, &theme, 16.0, theme.text, 400.0, None, None);
    let body = bg
        .sections
        .iter()
        .find(|s| bg.text[s.byte_range.start.0..s.byte_range.end.0].contains("深底"))
        .expect("背景色正文段");
    assert_eq!(
        body.format.background,
        egui::Color32::from_rgb(0x20, 0x30, 0x40),
        "正文应带 span 背景色"
    );
    assert!(
        body.format.color.r() > 220 && body.format.color.g() > 220,
        "深色背景上文字应自动切近白：{:?}",
        body.format.color
    );

    // 主编辑区仍保留 `<span>` 标签可见（方便直接改 style），不受表格模式影响。
    let main_edit = inline_job(src, &theme, 16.0, theme.text, 400.0, Some(inside), None);
    let visible_open = main_edit.sections.iter().any(|s| {
        main_edit.text[s.byte_range.start.0..s.byte_range.end.0].contains("<span style=")
            && s.format.font_id.size >= 15.0
    });
    assert!(visible_open, "主编辑区不应隐藏 span 标签");
}

/// 回归：链接下划线不再用 epaint 内置画法（会落到整行行框底部，正文行高
/// 1.85 时离文字十几像素），改为按字形基线自绘；同时链接色改用品牌靛蓝。
#[test]
fn link_underline_hugs_baseline_and_uses_brand_palette() {
    for kind in ThemeKind::ALL {
        let theme = Theme::get(kind);
        let want = match kind {
            ThemeKind::Light => Color32::from_rgb(79, 70, 229),
            ThemeKind::Dark => Color32::from_rgb(165, 180, 252),
        };
        assert_eq!(theme.link, want, "链接色应按新配色");
    }

    let theme = Theme::get(ThemeKind::Light);
    let src = "[点我](https://e.com)";
    let mut job = inline_job(src, &theme, 16.0, theme.text, 600.0, Some(0), None);
    let pstyle = crate::theme::default_paragraph_style();
    apply_paragraph_layout(&mut job, &pstyle, theme.text);
    // 内置下划线换成透明占位，区间仍可读回。
    strip_link_underlines(&mut job, theme.link);
    assert!(
        job.sections.iter().any(|s| s.format.underline.width > 0.0
            && s.format.underline.color == egui::Color32::TRANSPARENT),
        "链接段应保留透明下划线占位供自绘定位"
    );

    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |_root| {});
    out.textures_delta.clear();
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    assert_eq!(link_underline_ranges(&galley.job), vec![(1, 3)]);

    // 光标进入链接源码范围（部分源码模式展开）时不再画链接下划线。
    let mut revealed = inline_job(src, &theme, 16.0, theme.text, 600.0, Some(1), None);
    strip_link_underlines(&mut revealed, theme.link);
    assert!(
        link_underline_ranges(&revealed).is_empty(),
        "链接源码展开时不应再画下划线"
    );

    let origin = egui::pos2(100.0, 50.0);
    let shapes = link_underline_shapes(&galley, origin, &theme);
    assert_eq!(shapes.len(), 1, "两字链接应合并成一条下划线");
    let rect = match &shapes[0] {
        egui::Shape::Rect(r) => r.rect,
        other => panic!("下划线应为矩形，实际 {other:?}"),
    };
    let row = &galley.rows[0];
    let glyph = &row.row.glyphs[1];
    let baseline = origin.y + row.pos.y + glyph.pos.y;
    let line_center = rect.center().y;
    let gap = line_center - baseline;
    assert!(
        (1.2..=3.2).contains(&gap),
        "下划线应贴着基线下方约 2px，实际 {gap}px"
    );
    let row_bottom = origin.y + row.pos.y + row.row.size.y;
    assert!(
        row_bottom - line_center > 3.0,
        "下划线不能落到行框底部：line={line_center}, row_bottom={row_bottom}"
    );
    // x 范围覆盖标签两个字的宽度，不能把前后隐藏的 `[` / `]` 也算进去。
    let label_x0 = origin.x + row.pos.x + row.row.glyphs[1].pos.x;
    let label_x1 = origin.x + row.pos.x + row.row.glyphs[2].max_x();
    assert!((rect.left() - label_x0).abs() < 0.6);
    assert!((rect.right() - label_x1).abs() < 0.6);
}

/// 引用块编辑态：span 标签默认隐藏并显示富文本颜色；只有光标落在「正文首字
/// 之前」那个插入点才进入部分源码模式露出一对标签，点击正文内部保持富文本、
/// 不触发布局跳动。
#[test]
fn quote_inline_job_reveals_span_tags_only_before_first_char() {
    let theme = Theme::get(ThemeKind::Light);
    let src = "<span style=\"color:#47d45b\">红字</span>";
    let open_len = "<span style=\"color:#47d45b\">".chars().count();
    let tag_visible = |job: &egui::text::LayoutJob| {
        job.sections.iter().any(|s| {
            let text = &job.text[s.byte_range.start.0..s.byte_range.end.0];
            (text.contains("<span") || text.contains("</span>")) && s.format.font_id.size >= 15.0
        })
    };
    // 正文内部：保持富文本，不露源码（避免点击彩色文字时版式跳动）。
    let inside = inline_job_for_quote(
        src,
        &theme,
        16.0,
        theme.text,
        400.0,
        Some(open_len + 1),
        None,
    );
    assert!(
        !tag_visible(&inside),
        "光标在正文内部时 span 标签应隐藏：{inside:?}"
    );
    let body = inside
        .sections
        .iter()
        .find(|s| &inside.text[s.byte_range.start.0..s.byte_range.end.0] == "红字")
        .expect("正文段");
    assert_eq!(
        body.format.color,
        egui::Color32::from_rgb(0x47, 0xd4, 0x5b),
        "隐藏标签时正文应保持 span 指定的前景色"
    );
    // 边界：光标落在开标签之后、正文首字之前 → 部分源码模式，一对标签都露出。
    let at_boundary =
        inline_job_for_quote(src, &theme, 16.0, theme.text, 400.0, Some(open_len), None);
    assert!(
        tag_visible(&at_boundary),
        "光标停在正文首字之前时应露出 span 标签源码：{at_boundary:?}"
    );
    let body = at_boundary
        .sections
        .iter()
        .find(|s| &at_boundary.text[s.byte_range.start.0..s.byte_range.end.0] == "红字")
        .expect("正文段");
    assert_eq!(
        body.format.color,
        egui::Color32::from_rgb(0x47, 0xd4, 0x5b),
        "露出标签后正文仍应保持 span 指定的前景色"
    );
    // 没有光标（例如刚套完颜色、程序抑制露出）时同样只显示富文本。
    let none = inline_job_for_quote(src, &theme, 16.0, theme.text, 400.0, None, None);
    assert!(!tag_visible(&none), "无光标时应保持标签隐藏：{none:?}");
}

/// 块引用渲染态：圆角强调色芯片底（不是直角 TextFormat 背景），
/// 编辑态：`#^blk-…` 不再被误判成井号标签，定界符与正文同字号、同基线。
#[test]
fn block_ref_chip_is_rounded_theme_styled_and_not_wiki_tag() {
    for kind in [ThemeKind::Light, ThemeKind::Dark] {
        let theme = Theme::get(kind);
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        let src = "前 [[markd#^blk-abc]] 后";
        let inlines = crate::ast::parse_inline(src);
        let job = build_layout(&inlines, &theme, 15.0, theme.text, false);
        let link = job
            .sections
            .iter()
            .find(|s| {
                let t = &job.text[s.byte_range.start.0..s.byte_range.end.0];
                t.contains("markd")
            })
            .expect("应有块引用文字段");
        assert_eq!(
            link.format.background,
            egui::Color32::TRANSPARENT,
            "渲染态块引用不应再用直角 TextFormat 背景"
        );
        assert_eq!(link.format.color, crate::render::block_ref_ink(&theme));
        let galley = ctx.fonts_mut(|f| f.layout_job(job));
        let origin = egui::pos2(10.0, 20.0);
        let ranges = crate::render::block_ref_display_ranges(&inlines);
        assert_eq!(ranges.len(), 1);
        let shapes = crate::render::block_ref_bg_shapes_from_inlines(
            &galley, origin, &theme, &inlines, None,
        );
        let fill = shapes
            .iter()
            .find_map(|s| match s {
                egui::Shape::Rect(r)
                    if r.fill != egui::Color32::TRANSPARENT && r.stroke.width == 0.0 =>
                {
                    Some(r.clone())
                }
                _ => None,
            })
            .expect("应有圆角芯片底色");
        assert_eq!(fill.corner_radius.nw, 7, "芯片底应为 7px 圆角");
        assert!(
            (fill.rect.center().y - (origin.y + galley.rows[0].row.size.y * 0.5)).abs() < 1.5,
            "芯片底应与行文字垂直居中对齐：chip={:?} row_h={}",
            fill.rect,
            galley.rows[0].row.size.y
        );
        assert!(
            shapes
                .iter()
                .any(|s| matches!(s, egui::Shape::Rect(r) if r.stroke.width == 1.0)),
            "应有 1px 主题色描边"
        );

        // 编辑态：光标位于引用末尾 → 露出 `[[` / `]]`，且整段同字号；`#` 不产生井号胶囊。
        let cursor = 2 + "[[markd#^blk-abc]]".chars().count();
        let edit = inline_job(src, &theme, 15.0, theme.text, 600.0, Some(cursor), None);
        let galley_e = ctx.fonts_mut(|f| f.layout_job(edit.clone()));
        let wiki = crate::render::tag_bg_shapes(&galley_e, origin, &theme, None);
        assert!(
            wiki.is_empty(),
            "块引用内部的 `#` 不应被误判为井号标签并画出胶囊"
        );
        let delim = crate::render::block_ref_delim(&theme);
        let ink = crate::render::block_ref_ink(&theme);
        let open = src.chars().position(|c| c == '[').unwrap();
        let bracket = edit
            .sections
            .iter()
            .find(|s| {
                let t = &edit.text[s.byte_range.start.0..s.byte_range.end.0];
                t == "[[" && s.format.font_id.size > 10.0
            })
            .expect("光标在引用内时应露出完整字号的 [[ 定界符");
        assert_eq!(bracket.format.color, delim);
        let inner = edit
            .sections
            .iter()
            .find(|s| {
                let t = &edit.text[s.byte_range.start.0..s.byte_range.end.0];
                t == "markd" || t.contains("markd")
            })
            .expect("应有引用正文段");
        assert_eq!(inner.format.color, ink);
        assert!((inner.format.font_id.size - 15.0).abs() < 0.01);
        assert_eq!(open, 2);
        let edit_shapes =
            crate::render::block_ref_bg_shapes_from_source(&galley_e, origin, &theme, None);
        assert!(
            edit_shapes
                .iter()
                .any(|s| matches!(s, egui::Shape::Rect(r) if r.fill != egui::Color32::TRANSPARENT && r.corner_radius.nw > 0)),
            "编辑态也应有圆角芯片底"
        );
    }
}

/// 空行插入书签时，整行只有 0.1px 透明压缩标签，egui 算出的行高≈0；
/// 书签图标必须与正文光标行垂直居中，不能顶到行首。
#[test]
fn bookmark_icon_on_empty_line_is_vertically_centered() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let mut warm = ctx.run_ui(egui::RawInput::default(), |_| {});
    warm.textures_delta.clear();
    let tag = "<a id=\"markd-bookmark-1\"></a>";
    let origin = egui::pos2(20.0, 40.0);

    // 编辑态（空行只含书签标签源码）
    let job = inline_job(
        tag,
        &theme,
        theme.body,
        theme.text,
        700.0,
        Some(tag.chars().count()),
        None,
    );
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    let rects = bookmark_marker_rects(&galley, origin, &[]);
    assert_eq!(rects.len(), 1);
    let center_y = rects[0].1.center().y;
    assert!(
        (center_y - (origin.y + 11.0)).abs() <= 2.0,
        "编辑态空行书签应与 ~22px 正文行垂直居中，实际 center.y={center_y:.2}"
    );

    // 渲染态（空行只含书签占位字形）
    let inlines = crate::ast::parse_inline(tag);
    let ids = bookmark_ids_in_inlines(&inlines);
    let mut images = ImageCache::new();
    let mut math = MathBuild::new(&ctx, images.math_cache(), 700.0);
    let job = build_layout_with_math(&inlines, &theme, theme.body, theme.text, false, &mut math);
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    let rects = bookmark_marker_rects(&galley, origin, &ids);
    assert_eq!(rects.len(), 1);
    let center_y = rects[0].1.center().y;
    assert!(
        (center_y - (origin.y + 11.0)).abs() <= 2.0,
        "渲染态空行书签应与 ~22px 正文行垂直居中，实际 center.y={center_y:.2}"
    );
}
