use super::*;

/// 测试环境里行号栏的期望宽度：按行数分档得到的物理 cm、窗口所在显示器折算，
/// 与产品代码同一口径，不写死 pt 数。
fn expected_gutter_width(total_lines: usize) -> f32 {
    let digits = total_lines.max(1).checked_ilog10().unwrap_or(0) + 1;
    let cm = 1.4 + 0.35 * (digits.saturating_sub(3) as f32).min(4.0);
    markd_platform::display::cm_to_pt_for_window(&egui::Context::default(), cm)
}

/// 测试环境里行号右缘到栏右边框的期望间距：物理 0.4 cm 折算。
fn expected_gutter_pad() -> f32 {
    markd_platform::display::cm_to_pt_for_window(&egui::Context::default(), 0.4)
}

/// 回归：编辑区正文（段落 / 活动块 / 引用）都必须按窗口宽度软换行。
#[test]
fn long_paragraph_wraps_in_editor_column() {
    let text = "word ".repeat(300);
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut label_size = egui::Vec2::ZERO;
    let mut edit_size = egui::Vec2::ZERO;
    let mut quote_size = egui::Vec2::ZERO;
    frame(700.0, |ui| {
        egui::ScrollArea::vertical()
            .id_salt("t")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let outer_w = ui.available_width();
                let page_w = (outer_w * 0.9).max(200.0);
                ui.horizontal_top(|ui| {
                    let pad = ((outer_w - page_w) / 2.0).max(0.0);
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(page_w);
                        label_size = ui.add(egui::Label::new(text.clone())).rect.size();
                        let mut buf = text.clone();
                        let out = TextEdit::multiline(&mut buf)
                            .desired_rows(1)
                            .desired_width(page_w)
                            .frame(egui::Frame::NONE)
                            .return_key(Option::<egui::KeyboardShortcut>::None)
                            .show(ui);
                        edit_size = out.response.response.rect.size();

                        // 引用块内部是横向布局，最容易退化成不换行。
                        let quote = Block::Quote {
                            level: 1,
                            content: vec![crate::ast::Inline::Text(text.clone())],
                            source: text.clone().into(),
                        };
                        let ctx_q = ui.ctx().clone();
                        let folded: HashSet<usize> = HashSet::new();
                        let mut env = RenderEnv {
                            theme: &theme,
                            ctx: &ctx_q,
                            images: &mut images,
                            base_dir: None,
                            outline: &[],
                            actions: &mut actions,
                            max_width: page_w,
                            cross_sel: None,
                            folded: &folded,
                            group_tab: 0,
                            code_wrap: false,
                            quote_first: true,
                            quote_last: true,
                        };
                        quote_size = render::render_block(ui, 0, &quote, &mut env, false)
                            .rect
                            .size();
                    });
                });
            });
    });
    assert!(label_size.y > 40.0, "Label 没有换行：size={label_size:?}");
    assert!(label_size.x <= 700.0, "Label 超出窗口：size={label_size:?}");
    assert!(edit_size.y > 40.0, "TextEdit 没有换行：size={edit_size:?}");
    assert!(quote_size.y > 40.0, "引用块没有换行：size={quote_size:?}");
    assert!(quote_size.x <= 700.0, "引用块超出窗口：size={quote_size:?}");
}

/// 行号栏宽度按**全文行数**分档：1–999 → 1.4cm、每多一位 +0.35cm，
/// 最高 2.8cm（≥7 位）。物理宽度经显示器折算，不写死 pt；关闭行号时为 0。
/// 四种模式共用这张表，由模式无关的 `gutter_width` 保证。
#[test]
fn gutter_width_scales_by_line_count_buckets() {
    let ctx = egui::Context::default();
    for (lines, cm) in [
        (1, 1.4),
        (999, 1.4),
        (1000, 1.75),
        (9999, 1.75),
        (10000, 2.1),
        (99999, 2.1),
        (100000, 2.45),
        (999999, 2.45),
        (1_000_000, 2.8),
    ] {
        let want = markd_platform::display::cm_to_pt_for_window(&ctx, cm);
        let got = gutter_width(&ctx, true, lines);
        assert!(
            (got - want).abs() < 0.01,
            "{lines} 行应宽 {cm}cm（{want:.2}pt），实测 {got:.2}pt"
        );
        let digits = lines.checked_ilog10().unwrap_or(0) + 1;
        assert_eq!(
            gutter_bucket(lines),
            digits.saturating_sub(3) as i32,
            "{lines} 行的档位不对"
        );
    }
    assert_eq!(
        gutter_width(&ctx, false, 500_000),
        0.0,
        "关闭行号时栏宽为 0"
    );
    // 行号右缘缩进：物理 0.4 cm，跨档恒定。
    assert!((gutter_pad(&ctx) - expected_gutter_pad()).abs() < 0.01);
}

/// 源码模式：行号上下间距必须等于编辑区域正文的行距（同一个 row_h）。
/// 行号画在 galley 每行的垂直中心，相邻行号 y 差 == 相邻正文行 baseline 差。
#[test]
fn source_mode_line_number_gap_matches_body_line_gap() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let src = "\n".repeat(11);
    let mut doc = Document::new(&src, None);
    let mut state = EditorState::default();
    let ctx = egui::Context::default();
    let nums = source_frame_numbers(
        &mut doc,
        &mut state,
        &ctx,
        &theme,
        &mut images,
        &mut actions,
        vec![],
        1.0,
    );
    assert!(nums.len() >= 8, "首屏该画出一批行号，实际 {}", nums.len());
    let mut sorted = nums.clone();
    sorted.sort_by_key(|n| n.text.parse::<usize>().unwrap_or(0));
    // 源码模式行号间距与正文行距都由同一行高（字号 × 行距倍数）决定，二者天然一致。
    let want = source_row_height(&theme);
    let mut pairs = 0;
    for w in sorted.windows(2) {
        let a = w[0].text.parse::<usize>().unwrap();
        let b = w[1].text.parse::<usize>().unwrap();
        if b != a + 1 {
            continue;
        }
        let gap = w[1].pos.y - w[0].pos.y;
        assert!(
            (gap - want).abs() < 1.0,
            "行号 {a}→{b} 间距 {gap:.2}pt，正文行距 {want:.2}pt，二者应一致"
        );
        pairs += 1;
    }
    assert!(pairs >= 5, "应至少验证 5 对相邻行号，实际 {pairs}");
}

/// 行号栏锚定在编辑区最左侧：代码窗口从 700px 拉到 1500px（全窗口 /
/// 部分窗口）时，源码模式与混合模式的行号 x 坐标都必须不变，
/// 且数字右缘始终位于按行数分档的行号栏内（距右缘物理 0.4cm）。
#[test]
fn gutter_stays_fixed_across_window_widths_and_modes() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let src = "alpha\n\nbeta\n\ngamma";

    let run = |source_mode: bool, width: f32| -> Vec<(String, f32, f32)> {
        let mut images = ImageCache::new();
        let mut actions: Vec<crate::render::Action> = Vec::new();
        let mut doc = Document::new(src, None);
        let mut state = EditorState::default();
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 900.0),
            )),
            ..Default::default()
        };
        let mut nums: Vec<(String, f32, f32)> = Vec::new();
        let mut out = ctx.run_ui(input, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let c = ui.ctx().clone();
                let _ = show_editor(
                    ui,
                    &mut doc,
                    &mut state,
                    &theme,
                    &c,
                    &mut images,
                    None,
                    &[],
                    source_mode,
                    false,
                    false,
                    true,
                    1,
                    &mut actions,
                );
            });
        });
        for cs in &out.shapes {
            if let egui::Shape::Text(t) = &cs.shape {
                let s = t.galley.text();
                if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) {
                    nums.push((s.to_string(), t.pos.x, t.galley.size().x));
                }
            }
        }
        out.textures_delta.clear();
        nums
    };

    for source_mode in [true, false] {
        let narrow = run(source_mode, 700.0);
        let wide = run(source_mode, 1500.0);
        assert!(!narrow.is_empty(), "source_mode={source_mode} 应有行号");
        assert_eq!(
            narrow.len(),
            wide.len(),
            "source_mode={source_mode} 两种窗口宽度下行号数量应一致"
        );
        for (i, (text, x, _)) in narrow.iter().enumerate() {
            assert_eq!(text, &wide[i].0, "source_mode={source_mode} 行号顺序应一致");
            assert!(
                (x - wide[i].1).abs() < 0.5,
                "source_mode={source_mode} 行号 {text} 的 x 随窗口宽度变化：{x} → {}",
                wide[i].1
            );
            // 数字右缘：四种模式的栏与数字都锚定在 max_rect().left()，
            // 绝对 x 应一致（面板内边距 + 栏宽 - 缩进）。这里只校验它稳定，
            // 具体一致性由 gutter_rect_is_identical_across_all_four_modes 覆盖。
            let digit_right_x = x + narrow[i].2;
            assert!(
                (digit_right_x - wide[i].1 - wide[i].2).abs() < 0.5,
                "source_mode={source_mode} 行号 {text} 右缘右移：{digit_right_x:.1}"
            );
        }
    }
}

/// 源码模式行号栏宽度恒定验证：抓取行号数字的真实绘制坐标，
/// 回车增加一行后（行数 10→11，位数都被 max(3) 钳住），
/// 所有行号的 x 位置必须保持不动（宽度没变、正文没横移）。
#[test]
fn source_mode_gutter_x_stays_put_across_enter() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let src: String = (1..=10)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut doc = Document::new(&src, None);
    let mut state = EditorState::default();
    let ctx = egui::Context::default();

    // 跑一帧源码模式（行号开启），返回所有行号数字 (文本, 锚点位置)
    let mut run = |doc: &mut Document,
                   state: &mut EditorState,
                   events: Vec<egui::Event>|
     -> Vec<(String, egui::Pos2)> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 900.0),
            )),
            events,
            ..Default::default()
        };
        let mut nums: Vec<(String, egui::Pos2)> = Vec::new();
        let mut out = ctx.run_ui(input, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let c = ui.ctx().clone();
                let _ = show_editor(
                    ui,
                    doc,
                    state,
                    &theme,
                    &c,
                    &mut images,
                    None,
                    &[],
                    true, // source_mode
                    false,
                    false,
                    true, // show_line_numbers
                    1,
                    &mut actions,
                );
            });
        });
        for cs in &out.shapes {
            if let egui::Shape::Text(t) = &cs.shape {
                let s = t.galley.text();
                if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) {
                    nums.push((s.to_string(), t.pos));
                }
            }
        }
        out.textures_delta.clear();
        nums
    };

    let key = |pressed: bool| -> Vec<egui::Event> {
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Default::default(),
        }]
    };
    let click = egui::pos2(400.0, 100.0);

    // 基线：10 行文档
    let before = run(&mut doc, &mut state, vec![]);
    assert_eq!(before.len(), 10, "应有 10 个行号数字，实际 {:?}", before);

    // 点击编辑区聚焦 TextEdit，然后回车新增一行
    run(
        &mut doc,
        &mut state,
        vec![
            egui::Event::PointerMoved(click),
            egui::Event::PointerButton {
                pos: click,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    run(
        &mut doc,
        &mut state,
        vec![egui::Event::PointerButton {
            pos: click,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    run(&mut doc, &mut state, key(true));
    run(&mut doc, &mut state, key(false));

    // 回车后：11 行
    let after = run(&mut doc, &mut state, vec![]);
    assert_eq!(after.len(), 11, "回车后应有 11 个行号数字");
    assert_eq!(
        doc.source().matches('\n').count() + 1,
        11,
        "文档应真的多了一行"
    );
    // 共同行号的 x 必须完全一致：行号栏宽度恒定，正文没有横移
    for (text, before_pos) in &before {
        let matched = after
            .iter()
            .find(|(t, _)| t == text)
            .map(|(_, p)| *p)
            .expect("回车后原有行号应仍在");
        assert_eq!(
            before_pos.x, matched.x,
            "行号 {text} 的 x 坐标在回车后发生了移动（行号栏宽度不稳定）"
        );
    }
}

/// 一帧里画出来的行号数字：锚点、字形矩形（相对锚点）、所在裁剪区左缘。
#[derive(Clone, Debug, PartialEq)]
struct NumberShape {
    text: String,
    pos: egui::Pos2,
    rect: egui::Rect,
    clip_left: f32,
}

/// 源码模式跑一帧，返回画出的行号。`time` 必须逐帧推进：egui 的滚轮是跨帧
/// 平滑的，时间不动画面就永远滚不到位。
#[allow(clippy::too_many_arguments)]
fn source_frame_numbers(
    doc: &mut Document,
    state: &mut EditorState,
    ctx: &egui::Context,
    theme: &Theme,
    images: &mut ImageCache,
    actions: &mut Vec<crate::render::Action>,
    events: Vec<egui::Event>,
    time: f64,
) -> Vec<NumberShape> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 900.0),
        )),
        time: Some(time),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |root| {
        egui::CentralPanel::default().show(root, |ui| {
            let c = ui.ctx().clone();
            let _ = show_editor(
                ui,
                doc,
                state,
                theme,
                &c,
                images,
                None,
                &[],
                true,
                false,
                false,
                true,
                1,
                actions,
            );
        });
    });
    let mut nums: Vec<NumberShape> = Vec::new();
    for cs in &out.shapes {
        if let egui::Shape::Text(t) = &cs.shape {
            let s = t.galley.text();
            if !s.is_empty() && s.chars().all(|ch| ch.is_ascii_digit()) {
                nums.push(NumberShape {
                    text: s.to_string(),
                    pos: t.pos,
                    rect: t.galley.rect,
                    clip_left: cs.clip_rect.left(),
                });
            }
        }
    }
    out.textures_delta.clear();
    nums
}

/// 一路向下滚到文末，等画面停稳后返回最后可见的那批行号。
/// 虚拟化之后 4 位数行号只有滚到文末才画得出来，测试要看它就得真滚过去。
fn scroll_source_to_bottom(
    doc: &mut Document,
    state: &mut EditorState,
    ctx: &egui::Context,
    theme: &Theme,
    images: &mut ImageCache,
    actions: &mut Vec<crate::render::Action>,
    time: &mut f64,
) -> Vec<NumberShape> {
    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        // 负号 = 内容上移 = 往下翻；一次给够，余量由滚动区自己钳住。
        delta: egui::vec2(0.0, -50_000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Default::default(),
    };
    *time += 1.0 / 60.0;
    let mut prev = source_frame_numbers(
        doc,
        state,
        ctx,
        theme,
        images,
        actions,
        vec![egui::Event::PointerMoved(egui::pos2(400.0, 300.0)), wheel],
        *time,
    );
    for _ in 0..600 {
        *time += 1.0 / 60.0;
        let next = source_frame_numbers(doc, state, ctx, theme, images, actions, vec![], *time);
        if next == prev && !ctx.input(|i| i.is_scrolling()) {
            return next;
        }
        prev = next;
    }
    panic!("滚动 600 帧后画面还没稳定");
}

/// 跨过 999 行的边界表现：栏宽按行数分档从 1.4 → 1.75 cm，正文相应变窄，
/// 行号数字整体右移（右缘仍距栏右边框 0.4 cm）。一帧只画视口内的行号，
/// 4 位数那一档靠滚到文末来验。
#[test]
fn source_mode_gutter_grows_past_999_lines() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    // 999 行文档（位数 3）
    let src: String = (1..=999)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut doc = Document::new(&src, None);
    let mut state = EditorState::default();
    let ctx = egui::Context::default();
    let mut t = 0.0f64;
    let mut frame = |events: Vec<egui::Event>, t: &mut f64| {
        *t += 1.0 / 60.0;
        source_frame_numbers(
            &mut doc,
            &mut state,
            &ctx,
            &theme,
            &mut images,
            &mut actions,
            events,
            *t,
        )
    };

    let before = frame(vec![], &mut t);
    assert!(!before.is_empty(), "首屏该有行号");
    assert!(
        before.len() < 200,
        "虚拟化后一帧只该画视口内的行号，实际 {}",
        before.len()
    );

    // 聚焦后回车：999 → 1000 行，跨过位数边界
    let click = egui::pos2(400.0, 100.0);
    frame(
        vec![
            egui::Event::PointerMoved(click),
            egui::Event::PointerButton {
                pos: click,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
        &mut t,
    );
    frame(
        vec![egui::Event::PointerButton {
            pos: click,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
        &mut t,
    );
    let key = |pressed: bool| -> Vec<egui::Event> {
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Default::default(),
        }]
    };
    frame(key(true), &mut t);
    frame(key(false), &mut t);

    let after = frame(vec![], &mut t);
    assert!(
        after.len() < 200,
        "回车后一帧仍只该画视口内的行号，实际 {}",
        after.len()
    );
    // 回车前 999 行（1.4cm）→ 回车后 1000 行（1.75cm）：栏宽增加一档，
    // 数字右缘随之右移，右移量 = 两档宽度差；行号仍右对齐到新栏右缘内 0.4cm。
    let win_ctx = egui::Context::default();
    let shift_want = markd_platform::display::cm_to_pt_for_window(&win_ctx, 0.35);
    let mut shifts = Vec::new();
    for b in &before {
        let matched = after
            .iter()
            .find(|n| n.text == b.text)
            .unwrap_or_else(|| panic!("回车后原有行号 {} 不见了", b.text));
        shifts.push(matched.pos.x - b.pos.x);
    }
    let avg_shift = shifts.iter().sum::<f32>() / shifts.len() as f32;
    assert!(
        (avg_shift - shift_want).abs() < 1.0,
        "跨 999 行栏宽应从 1.4→1.75cm，行号右移约 {shift_want:.2}pt，实测均值 {avg_shift:.2}pt"
    );

    // 文末：4 位数行号与同一屏的 3 位数、与首屏行号共用一个右对齐锚点。
    let bottom = scroll_source_to_bottom(
        &mut doc,
        &mut state,
        &ctx,
        &theme,
        &mut images,
        &mut actions,
        &mut t,
    );
    assert!(
        bottom.iter().any(|n| n.text == "1000"),
        "该滚到最后一行，实际 {:?}",
        bottom.iter().map(|n| &n.text).collect::<Vec<_>>()
    );
    // 行号右对齐到 gutter 内一条固定竖线：`Painter::text` 存的锚点是字形
    // 矩形左上角，位数变多时左缘自然左移，所以「同一列」要比右缘。
    let right = |n: &NumberShape| n.pos.x + n.rect.max.x;
    let four = bottom
        .iter()
        .find(|n| n.text.len() == 4)
        .expect("文末有 4 位数行号");
    let three = bottom
        .iter()
        .find(|n| n.text.len() == 3)
        .expect("文末有 3 位数行号");
    assert!(
        (right(four) - right(three)).abs() < 0.5,
        "位数 3→4 把行号右缘挪了 {:.2}px",
        right(four) - right(three)
    );
    assert!(
        (right(four) - right(&after[0])).abs() < 0.5,
        "文末行号右缘与首屏不一致：{:.2} vs {:.2}",
        right(four),
        right(&after[0])
    );
}

/// 行号数字必须完整显示：字形矩形左缘不得越过滚动区裁剪区左缘，
/// 否则数字被裁得只剩一部分。首屏（1〜2 位）与文末（3→4 位最宽一档）都查。
#[test]
fn source_mode_line_numbers_not_clipped() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let src: String = (1..=999)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut doc = Document::new(&src, None);
    let mut state = EditorState::default();
    let ctx = egui::Context::default();
    let mut t = 0.0f64;
    let check = |nums: &[NumberShape], where_: &str| {
        for n in nums {
            // galley 矩形是相对锚点的，屏幕左缘 = pos.x + rect.left()
            let screen_left = n.pos.x + n.rect.left();
            assert!(
                screen_left >= n.clip_left - 0.5,
                "{where_}的行号 {} 左缘 {screen_left:.1} 越过裁剪区左缘 {:.1}，被裁剪",
                n.text,
                n.clip_left
            );
        }
    };

    t += 1.0 / 60.0;
    let nums = source_frame_numbers(
        &mut doc,
        &mut state,
        &ctx,
        &theme,
        &mut images,
        &mut actions,
        vec![],
        t,
    );
    check(&nums, "首屏");
    assert!(
        nums.len() >= 10,
        "视口内该画出一批行号，实际 {}",
        nums.len()
    );
    assert!(
        nums.len() < 200,
        "一帧不该再画完整篇 999 个行号，实际 {}",
        nums.len()
    );

    let bottom = scroll_source_to_bottom(
        &mut doc,
        &mut state,
        &ctx,
        &theme,
        &mut images,
        &mut actions,
        &mut t,
    );
    check(&bottom, "文末");
    assert!(
        bottom.iter().any(|n| n.text == "999"),
        "该滚到最后一行，实际 {:?}",
        bottom.iter().map(|n| &n.text).collect::<Vec<_>>()
    );
}

/// 代码块编辑态与渲染态的盒子顶部必须对齐：
/// 点击进入编辑后代码块不能整体跳动（原先 TextEdit 与 Label 行高差会导致 ~5px 位移）。
/// 旧版这里还断言常驻「复制」文字按钮的偏移；操作盒改为 hover 悬浮后，
/// 按钮位置由 `markd-ui-render` 的 code_wrap / `markd-ui` 的 code_workbench 测试覆盖。
/// 注意：文档前面放一个段落，代码块保持渲染态，才能对比两态。
#[test]
fn code_block_edit_toolbar_stays_inside_box() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("前言\n\n```rust\nfn main() {}\n```", None);
    let mut state = EditorState::default();
    let ctx = egui::Context::default();

    // 抓取代码块盒子矩形
    let mut run = |doc: &mut Document,
                   state: &mut EditorState,
                   events: Vec<egui::Event>|
     -> Option<egui::Rect> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 900.0),
            )),
            events,
            ..Default::default()
        };
        let mut box_rect: Option<egui::Rect> = None;
        let mut out = ctx.run_ui(input, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let c = ui.ctx().clone();
                let _ = show_editor(
                    ui,
                    doc,
                    state,
                    &theme,
                    &c,
                    &mut images,
                    None,
                    &[],
                    false,
                    false,
                    false,
                    true,
                    1,
                    &mut actions,
                );
            });
        });
        out.textures_delta.clear();
        for cs in &out.shapes {
            match &cs.shape {
                // 盒子 = 最大的 code_bg 填充矩形
                egui::Shape::Rect(r)
                    if (r.fill == theme.code_bg
                        || r.fill == egui::Color32::from_rgb(0xff, 0xff, 0xff))
                        && r.rect.width() > 200.0 =>
                {
                    let area = r.rect.width() * r.rect.height();
                    let bigger = box_rect.is_none_or(|b| area > b.width() * b.height());
                    if bigger {
                        box_rect = Some(r.rect);
                    }
                }
                _ => {}
            }
        }
        box_rect
    };

    // 渲染态盒子顶部（active=0 指向段落，代码块渲染）
    let before = run(&mut doc, &mut state, vec![]);

    // 点击代码块（在段落下方）进入编辑态
    let click = egui::pos2(400.0, 90.0);
    run(
        &mut doc,
        &mut state,
        vec![
            egui::Event::PointerMoved(click),
            egui::Event::PointerButton {
                pos: click,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    run(
        &mut doc,
        &mut state,
        vec![egui::Event::PointerButton {
            pos: click,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    let after = run(&mut doc, &mut state, vec![]);
    // 盒子顶部不得明显移动（TextEdit 与 Label 的响应矩形有 ~2px 的固有差，
    // 肉眼不可见；之前是行高不一致导致的 5px，已修复）
    let b1 = before.as_ref().expect("渲染态盒子");
    let b2 = after.as_ref().expect("编辑态盒子");
    assert!(
        (b1.top() - b2.top()).abs() < 3.0,
        "盒子顶部移动了：渲染态 {:.1} → 编辑态 {:.1}",
        b1.top(),
        b2.top()
    );
}

/// VS Code 样式：行号栏**不画底色带、不画分隔线**——行号区与正文区背景同色
/// （实测 VS Code 截图 x=3..119 全是 #0F1010，无任何竖线）。占位矩形仍存在，
/// 竖向覆盖视口、横向宽度按行数分档（本测试文档 3 行 = 1.4 cm），四模式一致。
#[test]
fn gutter_has_no_visible_strip_and_no_separator_in_all_modes() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let gutter_bg = theme.bg;
    let modes = [
        ("源码", true, false, false),
        ("即时渲染", false, false, false),
        ("专注", false, true, false),
        ("打字机", false, false, true),
    ];
    for (label, source_mode, focus_mode, typewriter) in modes {
        let mut images = ImageCache::new();
        let mut actions: Vec<crate::render::Action> = Vec::new();
        let mut doc = Document::new("alpha\nbeta\ngamma", None);
        let mut state = EditorState::default();
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 800.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let c = ui.ctx().clone();
                let _ = show_editor(
                    ui,
                    &mut doc,
                    &mut state,
                    &theme,
                    &c,
                    &mut images,
                    None,
                    &[],
                    source_mode,
                    focus_mode,
                    typewriter,
                    true, // 显示行号
                    1,
                    &mut actions,
                );
            });
        });
        let bg_rect = out.shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill == gutter_bg => Some(r.rect),
            _ => None,
        });
        let bg = bg_rect.unwrap_or_else(|| panic!("{label}模式应画行号栏占位"));
        // 占位宽度仍是分档宽度（正文从这里之后开始）。
        let width_ok = (bg.width() - expected_gutter_width(3)).abs() < 0.5;
        // 不画分隔线：任何与占位右缘同 x 的竖线都不该存在。
        let has_sep = out.shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::LineSegment { points, stroke } => {
                stroke.color == theme.border
                    && points.len() == 2
                    && (points[0].x - bg.right()).abs() < 0.5
                    && (points[1].x - bg.right()).abs() < 0.5
                    && (points[1].y - points[0].y).abs() > 100.0
            }
            _ => false,
        });
        out.textures_delta.clear();
        assert!(
            width_ok,
            "{label}模式行号栏占位宽 {:.1}，应为 {}",
            bg.width(),
            expected_gutter_width(3)
        );
        assert!(
            !has_sep,
            "{label}模式不该画行号栏右缘分隔线（VS Code 样式）"
        );
    }
}

/// 源码模式：行号栏占位恒定存在（与正文同色、无可见底色带），「显示行号」
/// 开关只控制栏里的数字。默认（开关关闭）时占位还在（3 行文档宽 1.4 cm）、
/// 只是没有数字；开关打开时数字才出现。
#[test]
fn source_mode_gutter_always_shown_but_digits_follow_switch() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let gutter_bg = theme.bg;

    let run = |show_line_numbers: bool| -> (Vec<f32>, bool) {
        let mut images = ImageCache::new();
        let mut actions: Vec<crate::render::Action> = Vec::new();
        let mut doc = Document::new("alpha\nbeta\ngamma", None);
        let mut state = EditorState::default();
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 800.0),
                )),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let c = ui.ctx().clone();
                    let _ = show_editor(
                        ui,
                        &mut doc,
                        &mut state,
                        &theme,
                        &c,
                        &mut images,
                        None,
                        &[],
                        true,
                        false,
                        false,
                        show_line_numbers,
                        1,
                        &mut actions,
                    );
                });
            },
        );
        let widths: Vec<f32> = out
            .shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) if r.fill == gutter_bg => Some(r.rect.width()),
                _ => None,
            })
            .collect();
        // 行号数字：只认纯数字 galley（正文含字母，不会误判）。
        let has_digits = out.shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => {
                let s = t.galley.text();
                !s.is_empty() && s.chars().all(|ch| ch.is_ascii_digit())
            }
            _ => false,
        });
        out.textures_delta.clear();
        (widths, has_digits)
    };

    // 默认（开关关闭）：占位仍在，只是不写数字。
    let (widths, has_digits) = run(false);
    assert!(!has_digits, "开关关闭时不应画行号数字");
    assert_eq!(widths.len(), 1, "行号栏占位应恒定存在，恰好一条");
    assert!(
        (widths[0] - expected_gutter_width(3)).abs() < 0.5,
        "行号栏占位宽 {:.1}，应为 {}",
        widths[0],
        expected_gutter_width(3)
    );

    // 开关打开：栏底色不变，数字出现。
    let (widths_open, has_digits_open) = run(true);
    assert!(has_digits_open, "开关打开时应画行号数字");
    assert_eq!(widths_open, widths, "开关只影响数字，不应改变行号栏占位");
}

/// 回归用户反馈：源码模式左右滑动时正文会"划过"行号栏。
/// 机制：`ScrollArea::both` 横向滚动让 `horizontal` 里的行号占位与正文一起左移，
/// 而 `paint_gutter` 是滚动前画好、固定在屏幕左缘的；后画的正文就盖到了行号栏上。
/// 修复把正文的绘制裁剪到行号栏右缘以右。判据：横向滚动后，正文文字形状的
/// `clip_rect.left()` 不得小于行号栏右缘 —— 否则文字会画进行号栏区域。
#[test]
fn source_mode_horizontal_scroll_does_not_cover_the_gutter() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let gutter_bg = theme.bg;
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    // 一行超长 ASCII：窗口 800 宽放不下，必然出现横向滚动。
    let long = "x".repeat(300);
    let mut doc = Document::new(&long, None);
    let mut state = EditorState::default();
    let ctx = egui::Context::default();

    let run = |events: Vec<egui::Event>,
               time: f64,
               doc: &mut Document,
               state: &mut EditorState,
               images: &mut ImageCache,
               actions: &mut Vec<crate::render::Action>|
     -> (Option<f32>, Vec<(f32, f32)>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 900.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let c = ui.ctx().clone();
                let _ = show_editor(
                    ui,
                    doc,
                    state,
                    &theme,
                    &c,
                    images,
                    None,
                    &[],
                    true,
                    false,
                    false,
                    true,
                    1,
                    actions,
                );
            });
        });
        // 行号栏底色矩形的右缘（正文必须止步于此）。
        let gutter_right = out.shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill == gutter_bg => Some(r.rect.right()),
            _ => None,
        });
        // 正文文字形状的 (绘制起点 x, 裁剪左缘)。行号数字也是 Text，但它画在外层
        // painter（不收缩裁剪）、本就待在行号栏内，必须排除——只统计正文。
        let texts: Vec<(f32, f32)> = out
            .shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => {
                    let s = t.galley.text();
                    let is_line_number =
                        !s.trim().is_empty() && s.chars().all(|ch| ch.is_ascii_digit());
                    if s.trim().is_empty() || is_line_number {
                        None
                    } else {
                        Some((t.pos.x, cs.clip_rect.left()))
                    }
                }
                _ => None,
            })
            .collect();
        out.textures_delta.clear();
        (gutter_right, texts)
    };

    // 先静置几帧让布局稳定，再给一个横向滚轮（shift 修饰 = 横向滚动）。
    let mut time = 0.0;
    let mut last = run(
        vec![],
        time,
        &mut doc,
        &mut state,
        &mut images,
        &mut actions,
    );
    for _ in 0..30 {
        time += 1.0 / 60.0;
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(-200.0, 0.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::SHIFT,
        };
        last = run(
            vec![egui::Event::PointerMoved(egui::pos2(400.0, 300.0)), wheel],
            time,
            &mut doc,
            &mut state,
            &mut images,
            &mut actions,
        );
    }
    let (gutter_right, texts) = last;
    let gutter_right = gutter_right.expect("源码模式应画出行号栏底色");

    assert!(!texts.is_empty(), "源码模式应画出行号文字");
    // 关键断言：没有任何文字被允许画进行号栏（裁剪左缘不得早于行号栏右缘）。
    // 未做裁剪时，横向滚动的正文 clip 左缘会退到视口左缘（< gutter_right），
    // 表现为文字盖住行号栏。
    for (pos_x, clip_left) in &texts {
        assert!(
            *clip_left >= gutter_right - 0.5,
            "正文文字绘制起点 x={pos_x:.1} 的裁剪左缘 {clip_left:.1} 小于行号栏右缘 \
             {gutter_right:.1}：横向滑动时正文会盖住行号栏",
        );
    }
}

/// 回归用户反馈：源码模式「编辑区域显示不齐全、左侧行号栏把编辑区域压住了」。
///
/// 根因：`add_space(gutter_w - spacing)` 扣掉了一个不存在的 item_spacing。
/// egui 0.37 的 `add_space` 走 `advance_cursor`，下一个 widget 不会再补 spacing，
/// 扣掉 8pt 后正文起点比行号栏右缘（也是裁剪左缘）靠左一截，正文每行开头
/// 被 `shrink_clip_rect` 裁掉；同时正文右缘少占同样宽，视口右侧留白。
///
/// 判据：正文文字的绘制起点 x 必须落在行号栏右缘上（误差 <= 0.5pt），
/// 且裁剪左缘不得大于绘制起点（否则开头被裁）。短行与超长行都要成立。
#[test]
fn source_mode_text_starts_at_gutter_edge_without_being_clipped() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let gutter_bg = theme.bg;

    for (label, src) in [
        ("短行", "alpha\nbeta\ngamma"),
        ("超长行", "x".repeat(300).as_str()),
    ] {
        let mut images = ImageCache::new();
        let mut actions: Vec<crate::render::Action> = Vec::new();
        let mut doc = Document::new(src, None);
        let mut state = EditorState::default();
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 900.0),
                )),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let c = ui.ctx().clone();
                    let _ = show_editor(
                        ui,
                        &mut doc,
                        &mut state,
                        &theme,
                        &c,
                        &mut images,
                        None,
                        &[],
                        true,
                        false,
                        false,
                        true,
                        1,
                        &mut actions,
                    );
                });
            },
        );

        // 行号栏底色右缘 = 正文应当开始的 x。
        let gutter_right = out.shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill == gutter_bg => Some(r.rect.right()),
            _ => None,
        });
        let gutter_right = gutter_right.unwrap_or_else(|| panic!("{label}：应画出行号栏底色"));

        // 正文 galley 的绘制起点与它自己的裁剪左缘（排除行号数字）。
        let bodies: Vec<(f32, f32)> = out
            .shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => {
                    let s = t.galley.text();
                    let is_line_number =
                        !s.trim().is_empty() && s.chars().all(|ch| ch.is_ascii_digit());
                    if s.trim().is_empty() || is_line_number {
                        None
                    } else {
                        Some((t.pos.x, cs.clip_rect.left()))
                    }
                }
                _ => None,
            })
            .collect();
        assert!(!bodies.is_empty(), "{label}：应画出正文文字");

        for (pos_x, clip_left) in bodies {
            assert!(
                (pos_x - gutter_right).abs() <= 0.5,
                "{label}：正文起点 {pos_x:.1} 应紧贴行号栏右缘 {gutter_right:.1}，\
                 偏左说明被行号栏压住、偏右说明正文右侧留白"
            );
            assert!(
                clip_left <= pos_x + 0.5,
                "{label}：裁剪左缘 {clip_left:.1} 大于正文起点 {pos_x:.1}，\
                 正文开头被裁掉一截"
            );
        }
        out.textures_delta.clear();
    }
}

#[test]
fn diag_mode_geometry_detail() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let bg = theme.bg;
    for (label, src) in [("源码", true), ("即时渲染", false)] {
        let mut doc = Document::new("alpha\nbeta\ngamma", None);
        let mut state = EditorState::default();
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 800.0),
                )),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let c = ui.ctx().clone();
                    let _ = show_editor(
                        ui,
                        &mut doc,
                        &mut state,
                        &theme,
                        &c,
                        &mut ImageCache::new(),
                        None,
                        &[],
                        src,
                        false,
                        false,
                        true,
                        1,
                        &mut Vec::new(),
                    );
                });
            },
        );
        let gutters: Vec<egui::Rect> = out
            .shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) if r.fill == bg => Some(r.rect),
                _ => None,
            })
            .collect();
        let body: Vec<(f32, f32)> = out
            .shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => {
                    let s = t.galley.text();
                    if !s.trim().is_empty() && !s.chars().all(|c| c.is_ascii_digit()) {
                        Some((t.pos.x, cs.clip_rect.left()))
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .collect();
        eprintln!("[GEO2] {label}: gutters={:?} body={:?}", gutters, body);
        out.textures_delta.clear();
    }
}

/// 四种模式（源码 / 即时渲染 / 专注 / 打字机）的行号栏必须一般宽、且左缘对齐。
///
/// 回归：源码模式用 `ScrollArea::both()`，其 viewport 的 `clip_rect().left()` 是
/// 面板内边距（实测 8），而另外三种模式用 `ScrollArea::vertical()` clip.left 是 0。
/// `paint_gutter` 曾用 clip.left 作左缘，导致源码模式的栏整体右移 8pt，看着
/// 与其他模式不统一（虽然栏宽数值相同）。统一改用 `max_rect().left()` 后，
/// 各模式的栏矩形必须逐像素相等。
#[test]
fn gutter_rect_is_identical_across_all_four_modes() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let gutter_bg = theme.bg;

    let gutter_rect = |source: bool, focus: bool, typewriter: bool| -> egui::Rect {
        let mut doc = Document::new("alpha\nbeta\ngamma", None);
        let mut state = EditorState::default();
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 800.0),
                )),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let c = ui.ctx().clone();
                    let _ = show_editor(
                        ui,
                        &mut doc,
                        &mut state,
                        &theme,
                        &c,
                        &mut ImageCache::new(),
                        None,
                        &[],
                        source,
                        focus,
                        typewriter,
                        true,
                        1,
                        &mut Vec::new(),
                    );
                });
            },
        );
        let rect = out.shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill == gutter_bg => Some(r.rect),
            _ => None,
        });
        out.textures_delta.clear();
        rect.expect("开关打开时四种模式都应画出行号栏底色")
    };

    let source = gutter_rect(true, false, false);
    for (label, args) in [
        ("即时渲染", (false, false, false)),
        ("专注", (false, true, false)),
        ("打字机", (false, false, true)),
    ] {
        let other = gutter_rect(args.0, args.1, args.2);
        assert!(
            same_rect_approx(source, other),
            "源码模式行号栏 {source:?} 与{label}模式 {other:?} 不重合"
        );
    }
}

/// 两张矩形在 0.01pt 内相等（测试内复用，避免依赖 paint 模块私有函数）。
fn same_rect_approx(a: egui::Rect, b: egui::Rect) -> bool {
    (a.min.x - b.min.x).abs() < 0.01
        && (a.min.y - b.min.y).abs() < 0.01
        && (a.max.x - b.max.x).abs() < 0.01
        && (a.max.y - b.max.y).abs() < 0.01
}

/// 源码模式的代码字体必须与正文同字号：字号跟随设置里的「字体大小」，
/// 不能被写死成物理尺寸，否则正文调大后源码模式仍是小字（用户反馈的 bug）。
#[test]
fn source_mode_font_follows_theme_size() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let expect_font = theme.mono;
    let ctx = egui::Context::default();
    // 实际 galley 用这个字号。
    let mut doc = Document::new("alpha\nbeta\ngamma", None);
    let mut state = EditorState::default();
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 800.0),
            )),
            ..Default::default()
        },
        |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let c = ui.ctx().clone();
                let _ = show_editor(
                    ui,
                    &mut doc,
                    &mut state,
                    &theme,
                    &c,
                    &mut ImageCache::new(),
                    None,
                    &[],
                    true,
                    false,
                    false,
                    true,
                    1,
                    &mut Vec::new(),
                );
            });
        },
    );
    let sizes: Vec<f32> = out
        .shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => {
                let s = t.galley.text();
                (!s.trim().is_empty())
                    .then(|| {
                        t.galley
                            .job
                            .sections
                            .first()
                            .map(|sec| sec.format.font_id.size)
                    })
                    .flatten()
            }
            _ => None,
        })
        .collect();
    assert!(!sizes.is_empty(), "源码模式应画出正文文字");
    for size in sizes {
        assert!(
            (size - expect_font).abs() < 0.5,
            "源码模式 galley 字号 {size} 应与正文字号一致（{expect_font:.2}pt）"
        );
    }
    out.textures_delta.clear();
}

/// 源码模式默认自动换行：长行在正文列宽内折成多个视觉行、不产生横向滚动；
/// 行号只在每个源码行的先头写一次（续行不重复编号），关闭换行后恢复单行横滚。
#[test]
fn source_mode_wraps_long_lines_and_keeps_source_line_numbers() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let row_h = source_row_height(&theme);
    let long = "alpha ".repeat(90);
    let src = format!("{long}\nsecond line\ntail");

    let run = |wrap: bool| -> (Vec<String>, f32, Vec<(String, f32)>, f32) {
        let ctx = egui::Context::default();
        let mut doc = Document::new(&src, None);
        let mut state = EditorState::default();
        state.source_wrap = wrap;
        let mut images = ImageCache::new();
        let mut actions: Vec<crate::render::Action> = Vec::new();
        let mut rows: Vec<String> = Vec::new();
        let mut max_row_w = 0.0f32;
        let mut digits: Vec<(String, f32)> = Vec::new();
        for f in 0..2 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(620.0, 800.0),
                    )),
                    time: Some(f as f64 / 60.0),
                    ..Default::default()
                },
                |root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        let c = ui.ctx().clone();
                        let _ = show_editor(
                            ui,
                            &mut doc,
                            &mut state,
                            &theme,
                            &c,
                            &mut images,
                            None,
                            &[],
                            true,
                            false,
                            false,
                            true,
                            1,
                            &mut actions,
                        );
                    });
                },
            );
            if f == 1 {
                for cs in &out.shapes {
                    let egui::Shape::Text(t) = &cs.shape else {
                        continue;
                    };
                    let text = t.galley.text();
                    let trimmed = text.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if trimmed.chars().all(|ch| ch.is_ascii_digit()) {
                        digits.push((trimmed.to_string(), t.pos.y));
                    } else if text.contains("alpha") {
                        rows = t
                            .galley
                            .rows
                            .iter()
                            .map(|r| r.text().trim_end_matches('\n').to_string())
                            .collect();
                        max_row_w = t
                            .galley
                            .rows
                            .iter()
                            .map(|r| r.row.size.x)
                            .fold(0.0f32, f32::max);
                    }
                }
            }
            out.textures_delta.clear();
        }
        (rows, max_row_w, digits, state.source.wrap_columns())
    };

    let (rows, max_row_w, mut digits, wrap_w) = run(true);
    let wrap_w = wrap_w.max(1.0);
    assert!(
        rows.len() >= 6,
        "长行应自动折成多行，实际只有 {} 行：{rows:?}",
        rows.len()
    );
    assert!(
        max_row_w <= wrap_w + 1.5,
        "自动换行后每行宽度不得超过正文列宽 {wrap_w}，实际 {max_row_w}"
    );
    assert!(
        rows.iter().any(|r| r.contains("second line")),
        "折行后第二个源码行也必须完整显示：{rows:?}"
    );
    assert!(
        rows.last().is_some_and(|r| r.trim() == "tail"),
        "最后一个源码行应显示在折行后的末尾：{rows:?}"
    );
    digits.sort_by(|a, b| a.1.total_cmp(&b.1));
    let nums: Vec<&str> = digits.iter().map(|(s, _)| s.as_str()).collect();
    assert_eq!(
        nums,
        vec!["1", "2", "3"],
        "行号只能按源码行递增、不重复写续行"
    );
    assert!(
        digits[1].1 - digits[0].1 > row_h * 1.5,
        "第 1 个源码行折成了多行，行号 2 应明显下移：{digits:?}, row_h={row_h}"
    );

    // 关闭自动换行：回到一行源码一个视觉行，长行撑宽供横向滚动。
    let (rows_off, max_w_off, digits_off, _) = run(false);
    assert_eq!(rows_off.len(), 3, "关闭换行后三行源码各占一个视觉行");
    assert!(
        max_w_off > wrap_w + 10.0,
        "关闭换行时长行应超过正文列宽以便横向滚动：{max_w_off} vs {wrap_w}"
    );
    let nums_off: Vec<&str> = digits_off.iter().map(|(s, _)| s.as_str()).collect();
    assert_eq!(nums_off, vec!["1", "2", "3"]);
}

/// 自动换行模式下滚动到文末：虚拟切片要按视觉行前缀和定位到后面的源码行，
/// 末尾内容与真实源码行号都必须完整显示（不能因折行前缀算错而停在旧片段）。
#[test]
fn source_mode_wrap_scroll_reaches_last_lines_with_correct_numbers() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut lines: Vec<String> = (0..160)
        .map(|i| format!("line{i:03} {}", "word ".repeat(36)))
        .collect();
    lines.push("LAST_LINE_MARKER".to_string());
    let total_lines = lines.len();
    let src = lines.join("\n");

    let ctx = egui::Context::default();
    let mut doc = Document::new(&src, None);
    let mut state = EditorState::default();
    state.source_wrap = true;
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();

    let mut last_out = None;
    for f in 0..6 {
        let mut events = vec![egui::Event::PointerMoved(egui::pos2(300.0, 260.0))];
        if f > 0 {
            events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -1.0e7),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Default::default(),
            });
        }
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(620.0, 520.0),
                )),
                time: Some(f as f64 / 60.0),
                events,
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let c = ui.ctx().clone();
                    let _ = show_editor(
                        ui,
                        &mut doc,
                        &mut state,
                        &theme,
                        &c,
                        &mut images,
                        None,
                        &[],
                        true,
                        false,
                        false,
                        true,
                        7,
                        &mut actions,
                    );
                });
            },
        );
        out.textures_delta.clear();
        last_out = Some(out);
    }
    let out = last_out.expect("至少应跑一帧");
    let mut body = String::new();
    let mut digits: Vec<String> = Vec::new();
    for cs in &out.shapes {
        let egui::Shape::Text(t) = &cs.shape else {
            continue;
        };
        let text = t.galley.text();
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.chars().all(|ch| ch.is_ascii_digit()) {
            digits.push(trimmed.to_string());
        } else if text.contains("word") || text.contains("LAST_LINE_MARKER") {
            for row in &t.galley.rows {
                body.push_str(&row.text());
                body.push('\n');
            }
        }
    }
    assert!(
        body.contains("LAST_LINE_MARKER"),
        "滚到文末后应显示最后一行；实际可见片段：{body:?}"
    );
    assert!(
        digits.iter().any(|d| d == &total_lines.to_string()),
        "滚到文末后应写出最后一个源码行的行号 {total_lines}，实际行号：{digits:?}"
    );
    assert!(
        state.scroll_offset > 0.0,
        "应确实滚动到文末，实际 offset={}",
        state.scroll_offset
    );
}

/// 「视图 → 边距」：显式左右边距会把正文列左缘右推、右缘左收，
/// 并把实际生效的边距写回 `EditorState` 供调节面板展示。
#[test]
fn explicit_horizontal_margins_shift_body_column_and_report_applied_values() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let src = "# 边距\n\n这一段用来验证左右边距对正文版心的影响，文字足够长从而能够观察换行宽度和左右边界的移动。";
    let run = |left: Option<f32>, right: Option<f32>| -> (f32, f32, (f32, f32, f32, f32)) {
        let mut images = ImageCache::new();
        let mut actions: Vec<crate::render::Action> = Vec::new();
        let mut doc = Document::new(src, None);
        let mut state = EditorState::default();
        state.margin_left = left;
        state.margin_right = right;
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100.0, 800.0),
            )),
            ..Default::default()
        };
        let mut rect = (0.0, 0.0, 0.0, 0.0);
        for _ in 0..2 {
            let mut out = ctx.run_ui(input.clone(), |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let c = ui.ctx().clone();
                    let _ = show_editor(
                        ui,
                        &mut doc,
                        &mut state,
                        &theme,
                        &c,
                        &mut images,
                        None,
                        &[],
                        false,
                        false,
                        false,
                        false,
                        1,
                        &mut actions,
                    );
                });
            });
            out.textures_delta.clear();
            if let Some((_, r)) = state.last_block_rects.iter().find(|(i, _)| *i == 1) {
                rect = *r;
            }
        }
        (state.applied_margin_left, state.applied_margin_right, rect)
    };

    let (def_l, def_r, def_rect) = run(None, None);
    let (set_l, set_r, set_rect) = run(Some(140.0), Some(90.0));

    assert!(
        def_l > 20.0 && def_r > 0.0,
        "默认边距应非零：{def_l}/{def_r}"
    );
    assert!((set_l - 140.0).abs() < 0.6, "左边距应为 140，实际 {set_l}");
    assert!((set_r - 90.0).abs() < 0.6, "右边距应为 90，实际 {set_r}");
    let shift = set_rect.0 - def_rect.0;
    assert!(
        (shift - (140.0 - def_l)).abs() < 2.0,
        "正文左缘应随左边距右移 {:.1}，实际 {shift:.1}",
        140.0 - def_l
    );
    let def_w = def_rect.2 - def_rect.0;
    let set_w = set_rect.2 - set_rect.0;
    assert!(
        set_w < def_w - 50.0,
        "显式边距应让正文列变窄：默认 {def_w:.1}，设置后 {set_w:.1}"
    );
}
