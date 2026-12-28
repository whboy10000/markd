use super::*;

/// 清掉当前线程留下的换行按钮记录，避免并行测试或上一个场景串扰。
fn clear_wrap_trace() {
    let tid = std::thread::current().id();
    if let Ok(mut t) = WRAP_TRACE.lock() {
        t.retain(|e| e.3 != tid);
    }
}

/// 取当前线程本帧记录的换行按钮（矩形、是否激活、是否被点），取完即清。
fn take_wrap_trace() -> Vec<(egui::Rect, bool, bool)> {
    let tid = std::thread::current().id();
    let mut t = WRAP_TRACE.lock().unwrap();
    let out = t
        .iter()
        .filter(|e| e.3 == tid)
        .map(|e| (e.0, e.1, e.2))
        .collect();
    t.retain(|e| e.3 != tid);
    out
}

/// 清掉当前线程留下的悬浮操作盒记录。
fn clear_act_trace() {
    let tid = std::thread::current().id();
    if let Ok(mut t) = crate::render::CODE_ACT_TRACE.lock() {
        t.retain(|e| e.2 != tid);
    }
}

/// 取当前线程最后一次记录的悬浮操作盒矩形。
fn latest_act_rect() -> egui::Rect {
    let tid = std::thread::current().id();
    crate::render::CODE_ACT_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.2 == tid)
        .map(|e| e.0)
        .expect("代码块应记录悬浮操作盒矩形")
}

/// 让鼠标移入独立代码块右上角热区并使操作盒淡入完成。
fn hover_act_box(
    ctx: &egui::Context,
    block: &Block,
    folded: &HashSet<usize>,
    code_wrap: bool,
    actions: &mut Vec<Action>,
) -> Vec<egui::epaint::ClippedShape> {
    let act = latest_act_rect();
    let _ = render_frame(
        ctx,
        block,
        code_wrap,
        folded,
        vec![egui::Event::PointerMoved(act.center())],
        actions,
    );
    let mut shapes = Vec::new();
    for _ in 0..3 {
        shapes = render_frame(ctx, block, code_wrap, folded, vec![], actions);
    }
    shapes
}

fn long_code_block() -> Block {
    let code = format!(
        "let LONG_LINE_MARKER = \"{}\";",
        "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
    );
    Block::Code {
        lang: "rust".to_string(),
        source: format!("```rust\n{code}\n```").into(),
        code,
        quote: 0,
    }
}

/// 在独立 Context 里渲染一个块：`max_width = 320` 让长行在开启换行时必然折行。
fn render_frame(
    ctx: &egui::Context,
    block: &Block,
    code_wrap: bool,
    folded: &HashSet<usize>,
    events: Vec<egui::Event>,
    actions: &mut Vec<Action>,
) -> Vec<egui::epaint::ClippedShape> {
    let theme = Theme::get(ThemeKind::Light);
    let outline: Vec<OutlineItem> = Vec::new();
    let mut images = ImageCache::new();
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        },
        |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let mut env = RenderEnv {
                    theme: &theme,
                    ctx,
                    images: &mut images,
                    base_dir: None,
                    outline: &outline,
                    actions,
                    max_width: 320.0,
                    cross_sel: None,
                    folded,
                    group_tab: 0,
                    code_wrap,
                    quote_first: true,
                    quote_last: true,
                };
                let _ = render_block(ui, 0, block, &mut env, false);
            });
        },
    );
    out.textures_delta.clear();
    out.shapes
}

fn text_rows(galley: &egui::Galley) -> usize {
    galley
        .rows
        .iter()
        .filter(|r| r.char_count_excluding_newline().0 > 0)
        .count()
}

fn code_galley(shapes: &[egui::epaint::ClippedShape], needle: &str) -> egui::Galley {
    shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) => Some((*t.galley).clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("渲染输出里找不到包含「{needle}」的代码 galley"))
}

/// 功能栏只保留 复制 / 删除 / 折叠 / 设置：行号和自动换行已收进设置浮层，
/// 不再作为顶部按钮出现。
#[test]
fn toolbar_has_no_line_number_or_wrap_buttons() {
    let block = long_code_block();
    let empty = HashSet::new();
    let ctx = egui::Context::default();
    let mut actions = Vec::new();
    clear_act_trace();
    let hidden = render_frame(&ctx, &block, false, &empty, vec![], &mut actions);
    let hidden_texts: Vec<String> = hidden
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        !hidden_texts.iter().any(|t| t == "复制"),
        "鼠标不在右上角时操作盒应隐藏：{hidden_texts:?}"
    );
    // 鼠标移入代码第一行右上角热区：四个操作按钮收进悬浮盒后浮现。
    let shapes = hover_act_box(&ctx, &block, &empty, false, &mut actions);
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    for label in ["复制", "删除", "折叠"] {
        assert!(
            texts.iter().any(|t| t == label),
            "悬浮操作盒应保留「{label}」按钮：{texts:?}"
        );
    }
    assert!(
        !texts.iter().any(|t| t.trim() == "行号"),
        "功能栏不应再出现「行号」按钮：{texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t.trim() == "自动换行"),
        "功能栏不应再出现文字换行按钮：{texts:?}"
    );
    assert!(
        take_wrap_trace().is_empty(),
        "旧版换行按钮的 trace 不应再被记录"
    );
}

/// 折叠态：功能栏保留；中间代码卡只预览前 10 行（12 行块少显示最后 2 行），
/// 底部出现网页同款摘要卡「已收起 2 行 / 保留前 10 行预览 · 共 12 行 / 展开全部」。
#[test]
fn folded_code_block_shows_partial_preview_and_summary_card() {
    let block = twelve_line_block();
    let folded: HashSet<usize> = [0].into_iter().collect();
    clear_wrap_trace();
    let ctx = egui::Context::default();
    let mut actions = Vec::new();
    clear_act_trace();
    let _ = render_frame(&ctx, &block, false, &folded, vec![], &mut actions);
    // 折叠态与参考网页一致：操作盒仍收在第一行右上角，悬停热区才浮现（语言按钮不显示）。
    let shapes = hover_act_box(&ctx, &block, &folded, false, &mut actions);
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    for label in ["展开", "删除", "复制"] {
        assert!(
            texts.iter().any(|t| t == label),
            "折叠态悬浮操作盒应保留「{label}」按钮：{texts:?}"
        );
    }
    assert!(
        !texts.iter().any(|t| t.trim() == "行号"),
        "折叠态功能栏不应再出现「行号」：{texts:?}"
    );
    let joined = texts.join("\n");
    assert!(
        joined.contains("PART_LINE_01") && joined.contains("PART_LINE_10"),
        "折叠预览应显示前 10 行：{texts:?}"
    );
    assert!(
        !joined.contains("PART_LINE_11") && !joined.contains("PART_LINE_12"),
        "折叠预览不应排版第 11、12 行：{texts:?}"
    );
    assert!(
        joined.contains("已收起 2 行"),
        "摘要卡应显示已收起的行数：{texts:?}"
    );
    assert!(
        joined.contains("保留前 10 行预览 · 共 12 行"),
        "摘要卡应显示预览/总行数：{texts:?}"
    );
    assert!(
        joined.contains("展开全部"),
        "摘要卡应显示「展开全部」：{texts:?}"
    );
    // 预览卡上方有一条横向分隔线：长度超过大半宽度、位于第一行预览文字之上。
    let preview_top = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("PART_LINE_01") => Some(t.pos.y),
            _ => None,
        })
        .fold(f32::INFINITY, f32::min);
    let has_separator = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::LineSegment { points, stroke } => {
            (points[0].y - points[1].y).abs() < 0.01
                && (points[1].x - points[0].x).abs() > 250.0
                && stroke.width <= 1.2
                && points[0].y < preview_top
        }
        _ => false,
    });
    assert!(has_separator, "折叠预览卡片上方应有横向分隔线");
    assert!(
        take_wrap_trace().is_empty(),
        "折叠态不应再记录旧版换行按钮 trace"
    );
}

fn text_center(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<egui::Pos2> {
    shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text().contains(needle) => {
            Some(t.pos + t.galley.rect.center().to_vec2())
        }
        _ => None,
    })
}

/// 把鼠标按下 + 松开落在 `p` 上，返回点击期间累计的 actions。
fn click_at(
    ctx: &egui::Context,
    block: &Block,
    folded: &HashSet<usize>,
    p: egui::Pos2,
) -> Vec<Action> {
    let mut actions = Vec::new();
    let _ = render_frame(
        ctx,
        block,
        false,
        folded,
        vec![
            egui::Event::PointerMoved(p),
            egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
        ],
        &mut actions,
    );
    let _ = take_wrap_trace();
    let _ = render_frame(
        ctx,
        block,
        false,
        folded,
        vec![egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        }],
        &mut actions,
    );
    let _ = take_wrap_trace();
    actions
}

/// 折叠摘要卡整条可点击展开（发出 FoldToggle），不会误触发正文 Caret。
#[test]
fn folded_summary_click_expands_block() {
    let block = long_code_block();
    let folded: HashSet<usize> = [0].into_iter().collect();
    let ctx = egui::Context::default();
    let mut actions = Vec::new();
    let shapes = render_frame(&ctx, &block, false, &folded, vec![], &mut actions);
    let p = text_center(&shapes, "已折叠")
        .or_else(|| text_center(&shapes, "已收起"))
        .expect("折叠态应显示摘要卡");
    let actions = click_at(&ctx, &block, &folded, p);
    assert!(
        actions.iter().any(|a| matches!(a, Action::FoldToggle(0))),
        "点击折叠摘要卡应发出 FoldToggle：{actions:?}"
    );
}

/// 折叠态的首行预览整行可点击展开，不带独立展开按钮，也不会误触发正文 Caret。
#[test]
fn folded_first_line_click_expands_block() {
    let block = twelve_line_block();
    let folded: HashSet<usize> = [0].into_iter().collect();
    let ctx = egui::Context::default();
    let mut actions = Vec::new();
    let shapes = render_frame(&ctx, &block, false, &folded, vec![], &mut actions);
    let p = text_center(&shapes, "PART_LINE_01").expect("折叠态应显示首行代码");
    let actions = click_at(&ctx, &block, &folded, p);
    assert!(
        actions.iter().any(|a| matches!(a, Action::FoldToggle(0))),
        "点击首行预览应发出 FoldToggle：{actions:?}"
    );
    assert!(
        !actions.iter().any(|a| matches!(a, Action::Caret(..))),
        "首行预览点击不应被当成正文点击：{actions:?}"
    );
}

fn twelve_line_block() -> Block {
    let code = (1..=12)
        .map(|i| format!("let PART_LINE_{i:02} = {i};"))
        .collect::<Vec<_>>()
        .join("\n");
    Block::Code {
        lang: "rust".to_string(),
        source: format!("```rust\n{code}\n```").into(),
        code,
        quote: 0,
    }
}

/// 关闭自动换行：代码 galley 保持单行、宽度超过 `max_width` 交给横向滚动；
/// 开启后折成多行且宽度收进 `max_width` 内。
#[test]
fn code_block_wrap_changes_galley_layout() {
    let block = long_code_block();
    let empty = HashSet::new();
    let mut actions = Vec::new();

    let shapes = render_frame(
        &egui::Context::default(),
        &block,
        false,
        &empty,
        vec![],
        &mut actions,
    );
    let plain = code_galley(&shapes, "LONG_LINE_MARKER");
    assert_eq!(
        text_rows(&plain),
        1,
        "关闭换行时长行必须保持单行（实际 {} 个文字行）",
        text_rows(&plain)
    );
    assert!(
        plain.rect.width() > 320.0,
        "关闭换行时 galley 应保持完整行宽（> max_width），实际 {}",
        plain.rect.width()
    );

    let shapes = render_frame(
        &egui::Context::default(),
        &block,
        true,
        &empty,
        vec![],
        &mut actions,
    );
    let wrapped = code_galley(&shapes, "LONG_LINE_MARKER");
    assert!(
        text_rows(&wrapped) > 1,
        "开启换行后长行应折成多行（实际 {} 个文字行）",
        text_rows(&wrapped)
    );
    assert!(
        wrapped.rect.width() <= 320.0 + 0.5,
        "开启换行后 galley 宽度应收进 max_width，实际 {}",
        wrapped.rect.width()
    );
}

fn long_code_group() -> Block {
    let java = format!(
        "String LONG_GROUP_MARKER = \"{}\";",
        "yyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyy"
    );
    let python = "print('short')".to_string();
    Block::CodeGroup {
        items: vec![
            crate::ast::CodeGroupItem {
                lang: "java".to_string(),
                code: java.clone(),
            },
            crate::ast::CodeGroupItem {
                lang: "python".to_string(),
                code: python.clone(),
            },
        ],
        source: format!("```code-group\n```java\n{java}\n```\n```python\n{python}\n```\n```")
            .into(),
        quote: 0,
    }
}

/// 代码组的折行 / 单行布局跟随换行偏好（开关已收进设置浮层，功能栏不再有换行按钮）。
#[test]
fn code_group_layout_follows_wrap_preference() {
    let block = long_code_group();
    let empty = HashSet::new();
    let mut actions = Vec::new();
    clear_wrap_trace();
    let ctx = egui::Context::default();
    let shapes = render_frame(&ctx, &block, false, &empty, vec![], &mut actions);
    assert!(
        take_wrap_trace().is_empty(),
        "代码组功能栏不应再画旧版换行按钮"
    );
    // 功能栏 / 语言浮层默认隐藏、悬停才浮现；这里只钉布局与折行偏好。
    let plain = code_galley(&shapes, "LONG_GROUP_MARKER");
    assert_eq!(
        text_rows(&plain),
        1,
        "关闭换行时组内长行保持单行（实际 {} 个文字行）",
        text_rows(&plain)
    );
    assert!(plain.rect.width() > 320.0);

    // 开启后长行折行。
    let shapes = render_frame(
        &egui::Context::default(),
        &block,
        true,
        &empty,
        vec![],
        &mut actions,
    );
    let wrapped = code_galley(&shapes, "LONG_GROUP_MARKER");
    assert!(
        text_rows(&wrapped) > 1,
        "开启换行后代码组内长行应折行（实际 {} 个文字行）",
        text_rows(&wrapped)
    );
    assert!(wrapped.rect.width() <= 320.0 + 0.5);

    // 切到第二个标签（短行）仍正常渲染。
    clear_wrap_trace();
    let theme = Theme::get(ThemeKind::Light);
    let outline: Vec<OutlineItem> = Vec::new();
    let mut images = ImageCache::new();
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        },
        |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let mut env = RenderEnv {
                    theme: &theme,
                    ctx: &ctx,
                    images: &mut images,
                    base_dir: None,
                    outline: &outline,
                    actions: &mut actions,
                    max_width: 320.0,
                    cross_sel: None,
                    folded: &empty,
                    group_tab: 1,
                    code_wrap: true,
                    quote_first: true,
                    quote_last: true,
                };
                let _ = render_block(ui, 0, &block, &mut env, false);
            });
        },
    );
    out.textures_delta.clear();
    let _ = take_wrap_trace();
    let py = code_galley(&out.shapes, "print('short')");
    assert_eq!(text_rows(&py), 1, "组内短代码不应被拆行");
}

/// 代码组预览态内层卡片与外层 shell 共用同一底色：只画外层背景矩形，
/// 不再叠一块异色内卡；普通代码块虽然保留内外两层矩形，但两层填充色相同。
#[test]
fn code_group_preview_blends_inner_card_with_shell() {
    let theme = Theme::get(ThemeKind::Light);
    let empty = HashSet::new();
    let mut actions = Vec::new();
    let mut count_bg_rects = |block: &Block| -> usize {
        let shapes = render_frame(
            &egui::Context::default(),
            block,
            false,
            &empty,
            vec![],
            &mut actions,
        );
        shapes
            .iter()
            .filter(|cs| match &cs.shape {
                egui::Shape::Rect(r) => {
                    r.fill == theme.code_bg_top
                        && r.rect.width() > 200.0
                        && r.rect.height() > 20.0
                }
                _ => false,
            })
            .count()
    };
    assert_eq!(
        count_bg_rects(&long_code_group()),
        1,
        "代码组预览只应有外层 shell 背景，内层卡片不应再铺独立底色"
    );
    assert_eq!(
        count_bg_rects(&long_code_block()),
        2,
        "普通代码块保留外壳 + 内卡两层结构，且两层都使用 #EDF1FD 同色底"
    );
}

/// 代码正文位于外壳内独立代码卡里：外壳 6px + 代码卡 18px 内边距 = 距外壳左缘 24px。
#[test]
fn code_body_text_hugs_panel_left_border() {
    let block = long_code_block();
    let empty = HashSet::new();
    let mut actions = Vec::new();
    let ctx = egui::Context::default();
    let shapes = render_frame(&ctx, &block, false, &empty, vec![], &mut actions);
    let theme = Theme::get(ThemeKind::Light);
    let panel = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill == theme.code_bg_top => Some(r.rect),
            _ => None,
        })
        .filter(|r| r.width() > 200.0 && r.height() > 30.0)
        .min_by(|a, b| a.left().total_cmp(&b.left()))
        .expect("应画出代码面板背景矩形");
    let text_left = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("LONG_LINE_MARKER") => Some(t.pos.x),
            _ => None,
        })
        .min_by(|a, b| a.total_cmp(b))
        .expect("应画出代码正文");
    let gap = text_left - panel.left();
    assert!(
        (gap - 24.0).abs() <= 1.5,
        "代码正文应位于独立代码卡内（期望距外壳左缘 24px，实际 {gap:.2}px，面板 left={:.2}，文字 left={text_left:.2}）",
        panel.left()
    );
}

/// 取当前线程最后一次记录的语言按钮矩形。
fn latest_lang_rect() -> egui::Rect {
    let tid = std::thread::current().id();
    crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == tid)
        .map(|e| e.0)
        .expect("代码块应记录语言按钮矩形")
}

/// 超过三行时语言按钮落到右下角，贴齐代码卡内底边，与最后一行视觉行大致水平；
/// 一至三行时语言按钮改与右上角操作盒同排，不适用这条对齐规则。
#[test]
fn lang_button_aligns_with_last_code_line() {
    let empty = HashSet::new();
    let theme = Theme::get(ThemeKind::Light);
    let line_h = theme.code_line_height();
    for (code, expected_rows) in [
        ("let a = 1;\nlet b = 2;\nlet c = 3;\nlet d = 4;", 4usize),
        ("let a = 1;\nlet b = 2;\nlet c = 3;\nlet d = 4;\n", 5usize),
    ] {
        let block = Block::Code {
            lang: "rust".to_string(),
            source: format!("```rust\n{code}\n```").into(),
            code: code.to_string(),
            quote: 0,
        };
        let ctx = egui::Context::default();
        let mut actions = Vec::new();
        for _ in 0..2 {
            let _ = render_frame(&ctx, &block, false, &empty, vec![], &mut actions);
        }
        let shapes = render_frame(&ctx, &block, false, &empty, vec![], &mut actions);
        let lang = latest_lang_rect();
        let (galley, pos) = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text().contains("let a = 1;") => {
                    Some((t.galley.clone(), t.pos))
                }
                _ => None,
            })
            .expect("应渲染出代码正文");
        assert_eq!(
            galley.rows.len(),
            expected_rows,
            "场景 {code:?} 应排成 {expected_rows} 个视觉行"
        );
        let row_idx = galley.rows.len() - 1;
        let row_h = galley.rows[row_idx].max_y() - galley.rows[row_idx].min_y();
        assert!(
            (row_h - line_h).abs() <= 0.5,
            "代码行高应跟随主题（期望 {line_h}，实际 {row_h}）"
        );
        let last_center =
            pos.y + (galley.rows[row_idx].min_y() + galley.rows[row_idx].max_y()) * 0.5;
        // 语言按钮贴齐代码卡内底边，中心通常比最后一行文字中心低几像素。
        assert!(
            (lang.center().y - last_center).abs() <= 5.0,
            "场景 {code:?} 的语言按钮中心应与最后一行代码水平（按钮 {:?} 中心 {:.1}，最后一行中心 {:.1}）",
            lang,
            lang.center().y,
            last_center
        );
    }
}

/// 折叠态下把鼠标移到代码块右下角（语言按钮原本的热区）也不能浮现语言按钮。
#[test]
fn folded_code_block_hides_corner_lang_button_on_hover() {
    let block = twelve_line_block();
    let ctx = egui::Context::default();
    let mut actions = Vec::new();
    let folded: HashSet<usize> = [0].into_iter().collect();
    let _ = render_frame(&ctx, &block, false, &folded, vec![], &mut actions);
    let lang = latest_lang_rect();
    let _ = render_frame(
        &ctx,
        &block,
        false,
        &folded,
        vec![egui::Event::PointerMoved(lang.center())],
        &mut actions,
    );
    for _ in 0..5 {
        let shapes = render_frame(&ctx, &block, false, &folded, vec![], &mut actions);
        let has_lang = shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text() == "Rust",
            _ => false,
        });
        assert!(!has_lang, "代码块折叠时右下角不应显示语言选择按钮");
    }
}

/// 代码块外壳与内卡不再叠两圈边框：内卡矩形无描边，描边只出现在外壳上。
#[test]
fn code_inner_card_has_no_border() {
    let theme = Theme::get(ThemeKind::Light);
    let empty = HashSet::new();
    let mut actions = Vec::new();
    let shapes = render_frame(
        &egui::Context::default(),
        &long_code_block(),
        false,
        &empty,
        vec![],
        &mut actions,
    );
    let mut shell_strokes = 0;
    for cs in &shapes {
        if let egui::Shape::Rect(r) = &cs.shape
            && r.rect.width() > 200.0
            && r.rect.height() > 20.0
            && r.stroke.width > 0.0
            && r.stroke.color.a() > 0
        {
            assert_ne!(
                r.fill,
                theme.code_bg_top,
                "内卡底色矩形不应再叠加描边：{r:?}"
            );
            shell_strokes += 1;
        }
    }
    assert!(shell_strokes >= 1, "外壳仍应保留一圈描边");
}
