use super::*;

/// 应用级悬停验证：混合模式渲染表格后，鼠标悬停在单元格上
/// （悬停工具栏出现），表格的行/列分隔线必须一条不少、坐标不变。
#[test]
fn table_hover_keeps_separator_lines() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("前言\n\n甲|乙\n---|---\n一|二\n三|四", None);
    let mut state = EditorState::default();
    let ctx = egui::Context::default();

    let mut run = |doc: &mut Document,
                   state: &mut EditorState,
                   events: Vec<egui::Event>|
     -> Vec<(f32, f32, f32, f32, f32)> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 900.0),
            )),
            events,
            ..Default::default()
        };
        let mut segs: Vec<(f32, f32, f32, f32, f32)> = Vec::new();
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
        for cs in &out.shapes {
            if let egui::Shape::LineSegment { points, stroke } = &cs.shape {
                segs.push((
                    points[0].x,
                    points[0].y,
                    points[1].x,
                    points[1].y,
                    stroke.width,
                ));
            }
        }
        out.textures_delta.clear();
        segs
    };

    let has = |segs: &[(f32, f32, f32, f32, f32)], s: &(f32, f32, f32, f32, f32)| {
        segs.iter().any(|t| {
            (t.0 - s.0).abs() < 0.5
                && (t.1 - s.1).abs() < 0.5
                && (t.2 - s.2).abs() < 0.5
                && (t.3 - s.3).abs() < 0.5
                && (t.4 - s.4).abs() < 0.1
        })
    };

    // 基线帧：渲染表格，直接以这一帧实际画出的分隔线为基准。
    // 不硬编码屏幕坐标——表格在 ScrollArea 里的位置会随文档/布局变化而浮动，
    // 这个测试真正要验证的是「悬停工具栏浮层出现后，表格自身的线不变」。
    let base = run(&mut doc, &mut state, vec![]);
    assert!(base.len() >= 3, "基线帧应渲染出表格分隔线，实际 {base:?}");
    // 取表格的水平/垂直分隔线（跨度≈整宽的横线，或贯穿表格的竖线），
    // 排除其它干扰线段。normalize 到 0.5px 容差。
    let table_lines: Vec<(f32, f32, f32, f32, f32)> = base
        .iter()
        .copied()
        .filter(|s| {
            let horizontal = (s.1 - s.3).abs() < 0.5 && (s.2 - s.0).abs() > 100.0;
            let vertical = (s.0 - s.2).abs() < 0.5 && (s.3 - s.1).abs() > 20.0;
            horizontal || vertical
        })
        .collect();
    assert!(
        table_lines.len() >= 3,
        "应识别出至少 2 横 1 竖的表格线，实际 {base:?}"
    );

    // 悬停表头单元格（表格可见区域内）两帧，悬停工具栏出现
    let hover = egui::pos2(300.0, 81.0);
    run(&mut doc, &mut state, vec![egui::Event::PointerMoved(hover)]);
    let hovering = run(&mut doc, &mut state, vec![]);

    // 悬停后：表格每条分隔线必须一条不少、坐标分毫未动
    // （允许悬停工具栏额外新增自己的线段，但不允许表格的线消失或移位）
    for s in &table_lines {
        assert!(
            has(&hovering, s),
            "悬停单元格后表格分隔线消失了：{s:?}，实际 {hovering:?}"
        );
    }
}

/// 表格里拖选：只选中拖过的单元格，复制就是这几格 —— 不再「一选就整张表」。
/// 渲染态（表格不是活动块）与编辑态（点进表格里编辑）走两条不同的代码路径，
/// 都要覆盖：用户既可能直接在表上拖，也可能先点进来再拖。
#[test]
fn drag_in_table_selects_cells_not_whole_table() {
    // (表格是否为活动块, 用例名)
    for (editing, tag) in [(false, "渲染态表格"), (true, "编辑态表格")] {
        let theme = Theme::get(crate::theme::ThemeKind::Light);
        let mut images = ImageCache::new();
        let mut actions: Vec<crate::render::Action> = Vec::new();
        // 表格放在第 2 块：active=0 时它是渲染态；active=2 时它是编辑态。
        let mut doc = Document::new(
            "前文一段\n\n| 甲列 | 乙列 |\n|:--|--:|\n| 丙 | 丁 |\n\n后文一段",
            None,
        );
        let mut state = EditorState {
            active: if editing { 2 } else { 0 },
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut run = |doc: &mut Document,
                       state: &mut EditorState,
                       events: Vec<egui::Event>|
         -> Vec<egui::epaint::ClippedShape> {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 900.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let _ = show_editor(
                        ui,
                        doc,
                        state,
                        &theme,
                        &ctx,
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
            out.shapes
        };
        let btn = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        // 单元格文字的矩形：拿它当「这一格」的命中位置。
        fn cell_of(shapes: &[egui::epaint::ClippedShape], want: &str) -> Option<egui::Rect> {
            shapes.iter().find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text().trim() == want => {
                    Some(egui::Rect::from_min_size(t.pos, t.galley.rect.size()))
                }
                _ => None,
            })
        }
        // 选区底色矩形（半透明那层，可能包在 Shape::Vec 里）。
        fn sel_rects(
            shapes: &[egui::epaint::ClippedShape],
            color: egui::Color32,
        ) -> Vec<egui::Rect> {
            fn walk(shape: &egui::Shape, color: egui::Color32, out: &mut Vec<egui::Rect>) {
                match shape {
                    egui::Shape::Rect(r) if r.fill == color => out.push(r.rect),
                    egui::Shape::Vec(v) => {
                        for s in v {
                            walk(s, color, out);
                        }
                    }
                    _ => {}
                }
            }
            let mut out = Vec::new();
            for cs in shapes {
                walk(&cs.shape, color, &mut out);
            }
            out
        }
        // 静置两帧：编辑态要先把表格草稿建起来。
        run(&mut doc, &mut state, vec![]);
        let shapes = run(&mut doc, &mut state, vec![]);
        let cell = |want: &str| -> egui::Rect {
            cell_of(&shapes, want).unwrap_or_else(|| panic!("{tag}：找不到单元格「{want}」"))
        };
        let (bing, ding, jia) = (cell("丙"), cell("丁"), cell("甲列"));

        // 从「丙」横拖到「丁」：一整行数据，正好是用户想复制的那一行。
        let a = bing.center();
        let b = ding.center();
        let step = |k: usize, from: egui::Pos2, to: egui::Pos2| {
            let t = k as f32 / 8.0;
            egui::pos2(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t)
        };
        run(
            &mut doc,
            &mut state,
            vec![egui::Event::PointerMoved(a), btn(a, true)],
        );
        for k in 1..=8 {
            run(
                &mut doc,
                &mut state,
                vec![egui::Event::PointerMoved(step(k, a, b))],
            );
        }
        run(&mut doc, &mut state, vec![btn(b, false)]);
        run(&mut doc, &mut state, vec![]);
        assert_eq!(
            state.table_sel,
            Some((2, (1, 0), (1, 1))),
            "{tag}：从丙拖到丁应只选中这两个单元格（行列含表头行，故是第 1 行）"
        );
        assert!(
            state.cross_sel.is_none(),
            "{tag}：表内拖选不该把整张表变成跨块选区"
        );
        assert_eq!(
            crate::editor::copy_selection(&doc, &state).as_deref(),
            Some("丙\t丁"),
            "{tag}：复制应只带上选中的单元格"
        );
        assert_eq!(
            crate::editor::copy_selection_markdown(&doc, &state).as_deref(),
            Some("| 丙 | 丁 |"),
            "{tag}：复制为 Markdown 应是这一行的表格源码"
        );

        // 高亮只落在选中的格子上：没选中的表头那格不该跟着发蓝。
        let sel_fill = crate::render::selection_overlay(&theme);
        let hi = sel_rects(&run(&mut doc, &mut state, vec![]), sel_fill);
        assert!(
            hi.iter().any(|r| r.contains(bing.center())),
            "{tag}：选中的单元格应有底色，实际底色 {hi:?}"
        );
        assert!(
            !hi.iter().any(|r| r.contains(jia.center())),
            "{tag}：没选中的表头单元格不该有底色，实际底色 {hi:?}"
        );

        // 拖出表格：仍按整块走跨块选区（要连着上下文一起选时靠它）。
        let far = egui::pos2(bing.center().x, bing.bottom() + 120.0);
        run(
            &mut doc,
            &mut state,
            vec![egui::Event::PointerMoved(a), btn(a, true)],
        );
        for k in 1..=8 {
            run(
                &mut doc,
                &mut state,
                vec![egui::Event::PointerMoved(step(k, a, far))],
            );
        }
        run(&mut doc, &mut state, vec![btn(far, false)]);
        run(&mut doc, &mut state, vec![]);
        let sel = state
            .cross_sel
            .unwrap_or_else(|| panic!("{tag}：拖出表格后应建立跨块选区"));
        assert_eq!(
            (sel.0.min(sel.2), if sel.0 <= sel.2 { sel.1 } else { sel.3 }),
            (2, 0),
            "{tag}：拖出表格后锚点应落在表格开头，实际选区 {sel:?}"
        );
        let copied = crate::editor::copy_selection(&doc, &state).unwrap_or_default();
        for w in ["甲列", "乙列", "丙", "丁"] {
            assert!(
                copied.contains(w),
                "{tag}：整张表都该被选走，漏了「{w}」，实选 {copied:?}"
            );
        }
        assert!(
            state.table_sel.is_none(),
            "{tag}：跨块选区与单元格选区不能同时存在"
        );
    }
}
/// 拖选整张表后点工具条的「居中」：必须整表所有列都居中，不能只在活动单元格
/// 所在的第一列生效；而且按下工具条时不能把刚拖好的表格选区提前清掉。
#[test]
fn whole_table_selection_then_center_aligns_every_column() {
    use crate::ast::Align;
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new(
        "| 甲列 | 乙列 |\n| --- | --- |\n| 丙 | 丁 |\n| 戊 | 己 |",
        None,
    );
    let mut state = EditorState::default(); // active=0 → 表格编辑态
    let ctx = egui::Context::default();
    let mut run = |doc: &mut Document,
                   state: &mut EditorState,
                   events: Vec<egui::Event>|
     -> Vec<egui::epaint::ClippedShape> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 900.0),
            )),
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
        out.shapes
    };
    let btn = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    fn cell_of(shapes: &[egui::epaint::ClippedShape], want: &str) -> Option<egui::Rect> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().trim() == want => {
                Some(egui::Rect::from_min_size(t.pos, t.galley.rect.size()))
            }
            _ => None,
        })
    }
    fn boxes(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::Rect> {
        fn walk(shape: &egui::Shape, out: &mut Vec<egui::Rect>) {
            match shape {
                egui::Shape::Rect(r)
                    if (r.rect.width() - 100.0).abs() < 0.5
                        && (r.rect.height() - 30.0).abs() < 0.5
                        && r.corner_radius.nw == 10 =>
                {
                    out.push(r.rect);
                }
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for cs in shapes {
            walk(&cs.shape, &mut out);
        }
        out.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
        out
    }

    // 静置两帧，让编辑态草稿与工具条建起来。
    run(&mut doc, &mut state, vec![]);
    let shapes = run(&mut doc, &mut state, vec![]);
    let start = cell_of(&shapes, "甲列").expect("应找到表头第一格").center();
    let end = cell_of(&shapes, "己").expect("应找到数据最后一格").center();
    let step = |k: usize| {
        let t = k as f32 / 8.0;
        egui::pos2(
            start.x + (end.x - start.x) * t,
            start.y + (end.y - start.y) * t,
        )
    };
    run(
        &mut doc,
        &mut state,
        vec![egui::Event::PointerMoved(start), btn(start, true)],
    );
    for k in 1..=8 {
        run(
            &mut doc,
            &mut state,
            vec![egui::Event::PointerMoved(step(k))],
        );
    }
    run(&mut doc, &mut state, vec![btn(end, false)]);
    run(&mut doc, &mut state, vec![]);
    assert_eq!(
        state.table_sel,
        Some((0, (0, 0), (2, 1))),
        "从表头第一格拖到最后一格应选中整张表"
    );

    // 工具条渲染一帧并记录矩形；对齐分段控件是第三个 100×30 圆角盒子。
    let shapes = run(&mut doc, &mut state, vec![]);
    let seg = *boxes(&shapes).last().expect("应画出对齐分段控件");
    let pos = seg.center();
    run(&mut doc, &mut state, vec![egui::Event::PointerMoved(pos)]);
    run(
        &mut doc,
        &mut state,
        vec![egui::Event::PointerMoved(pos), btn(pos, true)],
    );
    run(
        &mut doc,
        &mut state,
        vec![egui::Event::PointerMoved(pos), btn(pos, false)],
    );
    run(&mut doc, &mut state, vec![]);
    run(&mut doc, &mut state, vec![]);

    let draft_aligns = state
        .table_draft
        .as_ref()
        .map(|(_, _, a)| a.clone())
        .unwrap_or_default();
    assert_eq!(
        draft_aligns,
        vec![Align::Center, Align::Center],
        "整表选中后点居中应让草稿里所有列都居中"
    );
    match &doc.blocks[0] {
        Block::Table { align, .. } => assert!(
            align.iter().all(|a| *a == Align::Center),
            "写回源码后整表所有列都应居中，实际 {align:?}"
        ),
        other => panic!("应仍是表格块：{other:?}"),
    }
}

/// 编辑态表格单元格也要按对齐设置排版：之前点「居中/右对齐」只改了源码，
/// 单元格 TextEdit 永远左对齐，看起来像按钮失效。
#[test]
fn table_edit_cells_follow_alignment() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("| A | B |\n| --- | --- |\n| 1 | 2 |", None);
    let mut state = EditorState::default(); // active=0 → 表格编辑态
    let ctx = egui::Context::default();
    let mut run =
        |doc: &mut Document, state: &mut EditorState| -> Vec<egui::epaint::ClippedShape> {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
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
            out.shapes
        };
    // 单元格文字「A」的绘制 x 坐标。
    let text_x = |shapes: &[egui::epaint::ClippedShape]| -> f32 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == "A" => Some(t.pos.x),
                _ => None,
            })
            .expect("应渲染出单元格文字 A")
    };

    // 进入编辑态：第一帧建立表格草稿。
    run(&mut doc, &mut state);
    let left_x = text_x(&run(&mut doc, &mut state));
    assert!(state.table_draft.is_some(), "表格应进入编辑态");

    // 改成居中：单元格文字应明显右移。
    if let Some((_, _, aligns)) = state.table_draft.as_mut() {
        *aligns = vec![crate::ast::Align::Center; 2];
    }
    let center_x = text_x(&run(&mut doc, &mut state));
    assert!(
        center_x > left_x + 10.0,
        "居中后编辑态单元格文字应右移：{left_x:.1} -> {center_x:.1}"
    );

    // 改成右对齐：继续右移。
    if let Some((_, _, aligns)) = state.table_draft.as_mut() {
        *aligns = vec![crate::ast::Align::Right; 2];
    }
    let right_x = text_x(&run(&mut doc, &mut state));
    assert!(
        right_x > center_x + 10.0,
        "右对齐后编辑态单元格文字应更靠右：{center_x:.1} -> {right_x:.1}"
    );
}

#[test]
fn cell_wrap_toggles_markdown_and_keeps_selection() {
    let mut state = EditorState::default();
    state.active = 0;
    state.table_draft = Some((
        0,
        vec![vec!["标题".to_string()], vec!["hello world".to_string()]],
        vec![crate::ast::Align::Left],
    ));
    state.table_cell = Some((0, 1, 0, 6));
    state.table_text_sel = Some((0, 1, 0, 6, 11));
    assert!(table_cell_wrap(&mut state, "**", "**", true, None));
    let cell = &state.table_draft.as_ref().unwrap().1[1][0];
    assert_eq!(cell, "hello **world**");
    // 选中仍落在 world 上（标记外侧），再按一次应取消。
    assert_eq!(state.table_text_sel, Some((0, 1, 0, 8, 13)));
    assert!(table_cell_wrap(&mut state, "**", "**", true, None));
    let cell = &state.table_draft.as_ref().unwrap().1[1][0];
    assert_eq!(cell, "hello world");
    assert_eq!(state.table_text_sel, Some((0, 1, 0, 6, 11)));
    assert!(state.table_draft_dirty);
}

#[test]
fn cell_wrap_supports_inline_code_underline_and_link() {
    let mut state = EditorState::default();
    state.active = 0;
    state.table_draft = Some((
        0,
        vec![vec!["单元格".to_string()]],
        vec![crate::ast::Align::Left],
    ));
    state.table_cell = Some((0, 0, 0, 0));
    state.table_text_sel = Some((0, 0, 0, 0, 3));
    assert!(table_cell_wrap(&mut state, "`", "`", true, None));
    assert_eq!(state.table_draft.as_ref().unwrap().1[0][0], "`单元格`");
    assert!(table_cell_wrap(&mut state, "`", "`", true, None));
    assert_eq!(state.table_draft.as_ref().unwrap().1[0][0], "单元格");

    assert!(table_cell_insert_link(
        &mut state,
        (0, 0, 0, 0, 3),
        "官网",
        "https://example.com"
    ));
    assert_eq!(
        state.table_draft.as_ref().unwrap().1[0][0],
        "[官网](https://example.com)"
    );
}

#[test]
fn table_initial_draft_keeps_rich_inline_markers() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new(
        "| 名称 | 说明 |\n| :--- | :--- |\n| **粗体** | <em>斜体</em> <u>下划线</u> `code` [链接](https://example.com) |",
        None,
    );
    let mut state = EditorState::default();
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(900.0, 700.0),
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
                false,
                false,
                false,
                true,
                7,
                &mut actions,
            );
        });
    });
    out.textures_delta.clear();
    let grid = &state.table_draft.as_ref().expect("应建立表格草稿").1;
    assert_eq!(grid[1][0], "**粗体**");
    assert!(
        grid[1][1].contains("<em>斜体</em>"),
        "草稿应保留斜体标记：{}",
        grid[1][1]
    );
    assert!(
        grid[1][1].contains("<u>下划线</u>"),
        "草稿应保留下划线标记：{}",
        grid[1][1]
    );
    assert!(
        grid[1][1].contains("`code`"),
        "草稿应保留行内代码：{}",
        grid[1][1]
    );
    assert!(
        grid[1][1].contains("[链接](https://example.com)"),
        "草稿应保留链接：{}",
        grid[1][1]
    );
}

#[test]
fn tsv_paste_fills_table_and_extends_grid() {
    let mut state = EditorState::default();
    state.active = 0;
    state.table_draft = Some((
        0,
        vec![
            vec!["表头1".to_string(), "表头2".to_string()],
            vec!["旧".to_string(), "数据".to_string()],
        ],
        vec![crate::ast::Align::Left; 2],
    ));
    state.table_cell = Some((0, 1, 0, 0));
    let tsv = "甲\t乙\t丙\n丁\t戊\t己";
    assert!(paste_tsv_into_table(&mut state, 0, (1, 0), tsv));
    let (_, grid, aligns) = state.table_draft.as_ref().unwrap();
    assert_eq!(grid.len(), 3, "不够的行应自动扩展");
    assert_eq!(grid[1], vec!["甲", "乙", "丙"]);
    assert_eq!(grid[2], vec!["丁", "戊", "己"]);
    assert_eq!(grid[0], vec!["表头1", "表头2", ""]);
    assert_eq!(aligns.len(), 3, "新增列应补齐对齐信息");
    assert_eq!(state.table_focus, Some((1, 0)));
}

#[test]
fn tsv_to_markdown_table_builds_header_and_escapes_pipes() {
    let tsv = "姓名\t备注\n张三\tA|B\n李四\t含 \"引号\"";
    let md = tsv_to_markdown_table(tsv).expect("应识别为 TSV");
    let blocks = crate::ast::parse(&md);
    assert_eq!(blocks.len(), 1);
    match &blocks[0] {
        crate::ast::Block::Table { head, rows, .. } => {
            assert_eq!(head.len(), 2);
            assert_eq!(rows.len(), 2);
            assert_eq!(crate::ast::inline_plain(&head[0]), "姓名");
            assert_eq!(crate::ast::inline_plain(&rows[0][1]), "A|B");
        }
        other => panic!("应解析成标准表格，实际 {other:?}"),
    }
    assert!(tsv_to_markdown_table("普通一行文字").is_none());
}

#[test]
fn csv_roundtrip_handles_commas_quotes_and_newlines() {
    let rows = vec![
        vec!["姓名".to_string(), "备注".to_string()],
        vec!["张三".to_string(), "喜欢 A, B".to_string()],
        vec!["李四".to_string(), "说 \"你好\"".to_string()],
        vec!["王五".to_string(), "第一行\n第二行".to_string()],
    ];
    let csv = table_to_csv(&rows);
    assert!(csv.contains("\"喜欢 A, B\""));
    assert!(csv.contains("\"说 \"\"你好\"\"\""));
    let parsed = parse_csv(&csv);
    assert_eq!(parsed, rows, "CSV 解析必须与编码可逆");
    let md = csv_to_markdown_table(&csv).expect("CSV 应能转表格源码");
    let blocks = crate::ast::parse(&md);
    assert!(matches!(blocks[0], crate::ast::Block::Table { .. }));
    assert!(md.contains("<br>"), "单元格内换行应写成 <br>：{md}");
}

#[test]
fn append_row_and_col_extend_grid() {
    let mut state = EditorState::default();
    state.active = 0;
    state.table_draft = Some((
        0,
        vec![
            vec!["A".to_string(), "B".to_string()],
            vec!["1".to_string(), "2".to_string()],
        ],
        vec![crate::ast::Align::Left; 2],
    ));
    state.table_cell = Some((0, 1, 1, 0));
    assert!(table_append_row(&mut state, 0));
    let (_, grid, _) = state.table_draft.as_ref().unwrap();
    assert_eq!(grid.len(), 3);
    assert_eq!(grid[2], vec!["", ""]);
    assert_eq!(state.table_focus, Some((2, 1)));
    assert!(table_append_col(&mut state, 0));
    let (_, grid, aligns) = state.table_draft.as_ref().unwrap();
    assert_eq!(grid[0].len(), 3);
    assert!(grid.iter().all(|r| r.len() == 3));
    assert_eq!(aligns.len(), 3);
    assert_eq!(state.table_focus, Some((2, 2)));
}

/// 编辑态表格默认展开；折叠后保留前 10 行预览，草稿仍保留全部行；
/// 展开后隐藏行重新出现（折叠态与渲染态共用 EditorState.folded）。
#[test]
fn long_table_edit_collapses_but_keeps_full_draft() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut src = String::from("| 编号 | 名称 |\n| --- | --- |\n");
    for i in 0..14 {
        src.push_str(&format!("| {i} | 行{i} |\n"));
    }
    let mut doc = Document::new(&src, None);
    let mut state = EditorState::default(); // active=0 → 表格编辑态
    let ctx = egui::Context::default();
    let mut run = |doc: &mut Document, state: &mut EditorState| -> Vec<(String, egui::Rect)> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 900.0),
            )),
            ..Default::default()
        };
        let mut texts: Vec<(String, egui::Rect)> = Vec::new();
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
        for cs in &out.shapes {
            if let egui::Shape::Text(t) = &cs.shape {
                texts.push((t.galley.text().to_string(), t.galley.rect));
            }
        }
        out.textures_delta.clear();
        texts
    };
    let _ = run(&mut doc, &mut state);
    let texts = run(&mut doc, &mut state);
    assert!(
        texts.iter().any(|(t, _)| t == "行13"),
        "默认展开态应渲染全部数据行"
    );
    assert!(
        !texts.iter().any(|(t, _)| t.contains("已折叠")),
        "展开态不应出现折叠提示"
    );

    state.folded.insert(0);
    let texts = run(&mut doc, &mut state);
    assert!(
        state
            .table_draft
            .as_ref()
            .is_some_and(|(_, grid, _)| grid.len() == 15),
        "折叠态草稿仍要保留表头 + 14 行数据，写回不能丢数据"
    );
    assert!(
        texts.iter().any(|(t, _)| t.contains("已折叠 4 行")),
        "编辑态底部应出现折叠提示"
    );
    assert!(
        !texts.iter().any(|(t, _)| t == "行13"),
        "折叠态不应渲染第 11 行以后的数据"
    );

    state.folded.remove(&0);
    let texts = run(&mut doc, &mut state);
    assert!(
        texts.iter().any(|(t, _)| t == "行13"),
        "展开后应重新渲染隐藏行"
    );
    assert!(
        !texts.iter().any(|(t, _)| t.contains("已折叠")),
        "展开后底部不再显示折叠提示"
    );
}

/// 右键/悬浮操作统一入口：活动表格草稿要原地修改并标脏，不能只改文档源码
/// （否则下一次输入会用旧草稿盖掉）；静止态则直接改文档并把焦点交给新格。
#[test]
fn table_live_ops_update_draft_or_document_consistently() {
    use crate::ast::Align;
    let mut doc = Document::new("| A | B |\n| --- | --- |\n| x | y |\n", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.table_draft = Some((
        0,
        vec![
            vec!["A".to_string(), "B".to_string()],
            vec!["x".to_string(), "y".to_string()],
        ],
        vec![Align::Left, Align::Left],
    ));
    state.table_cell = Some((0, 1, 0, 0));

    assert!(apply_table_op_live(
        &mut state,
        &mut doc,
        0,
        TableOp::ClearCell(1, 0),
        Some((1, 0))
    ));
    assert!(state.table_draft_dirty, "草稿修改后必须标脏才能写回");
    let (_, grid, _) = state.table_draft.as_ref().unwrap();
    assert!(grid[1][0].is_empty(), "清空应只清掉目标格");
    assert_eq!(grid[1][1], "y");
    assert_eq!(state.table_focus, Some((1, 0)));
    assert!(
        doc.blocks[0].source().contains("x"),
        "活动草稿状态下暂不直接改文档，等视图层写回"
    );

    state.table_draft_dirty = false;
    assert!(apply_table_op_live(
        &mut state,
        &mut doc,
        0,
        TableOp::SetAlignCol(1, Align::Center),
        Some((1, 1))
    ));
    assert!(
        state
            .table_draft
            .as_ref()
            .is_some_and(|(_, _, aligns)| aligns[1] == Align::Center),
        "对齐操作应改到活动草稿的 align 列"
    );
    assert!(state.table_draft_dirty);

    // 静止态（无草稿）：直接写回文档，并把焦点落到插入的新行。
    let mut idle = EditorState::default();
    assert!(apply_table_op_live(
        &mut idle,
        &mut doc,
        0,
        TableOp::InsertRow(1),
        Some((1, 0))
    ));
    assert_eq!(idle.table_focus, Some((2, 0)));
    match &doc.blocks[0] {
        Block::Table { rows, .. } => assert_eq!(rows.len(), 2, "静止态应新增一个数据行"),
        other => panic!("应仍是表格块：{other:?}"),
    }
}

/// 拖拽列宽写回源码：分隔行连字符按宽度比例编码；标题、插入行等后续操作保留列宽。
#[test]
fn column_widths_round_trip_and_survive_table_ops() {
    let mut doc = Document::new("| A | B |\n| :--- | :--- |\n| 1 | 2 |", None);
    assert!(apply_table_column_widths(&mut doc, 0, &[520.0, 280.0]));
    let src = doc.source();
    assert!(
        src.contains("| :") && src.contains("-".repeat(60).as_str()),
        "应把 520px 写成更长的分隔行连字符：{src}"
    );
    let weights = crate::ast::table_width_weights(&src).expect("应能从源码还原列宽权重");
    assert!(
        weights[0] > weights[1] * 1.5,
        "第一列权重应明显大于第二列：{weights:?}"
    );
    // 相同宽度重复写回不再产生新版本（撤销栈去重）。
    assert!(!apply_table_column_widths(&mut doc, 0, &[520.0, 280.0]));

    // 插入行 / 设置标题 / 改对齐都不能把用户拖好的列宽冲掉。
    let mut idle = EditorState::default();
    assert!(apply_table_op_live(
        &mut idle,
        &mut doc,
        0,
        TableOp::InsertRow(1),
        Some((1, 0))
    ));
    assert!(crate::ast::table_width_weights(&doc.source()).is_some());
    assert!(set_table_caption(&mut doc, 0, "示例表格"));
    let src = doc.source();
    assert!(src.starts_with(": 示例表格\n\n"), "标题仍写在上方：{src}");
    let w = crate::ast::table_width_weights(&src).expect("标题操作应保留列宽");
    assert!(w[0] > w[1] * 1.5, "列宽比例应保持：{w:?}");

    // 删除一列后权重长度对不上，自动回退默认列宽而不是把旧比例错配到新列。
    assert!(apply_table_op_live(
        &mut idle,
        &mut doc,
        0,
        TableOp::DeleteCol(1),
        None
    ));
    assert_eq!(crate::ast::table_width_weights(&doc.source()), None);
}

/// 编辑态同样：某格换行撑高整行时，同行其余 TextEdit 的背景/命中矩形
/// 必须撑满整行，列分隔线也要画到行底，不能出现半行空白或断线。
/// 表格标题写回源码后关闭再打开文档，标题仍必须归属于这张表格。
/// 回归：表格紧贴上一段时，`: 标题` 行曾在重新解析时被段落吞掉。
#[test]
fn table_caption_survives_save_and_reopen_after_paragraph() {
    let mut doc = Document::new("上一段正文", None);
    doc.insert_block_after(0, "| A | B |\n| --- | --- |\n| 1 | 2 |");
    assert!(set_table_caption(&mut doc, 1, "表1-1 this is title"));
    let saved = doc.source();
    assert_eq!(
        saved,
        "上一段正文\n: 表1-1 this is title\n\n| A | B |\n| :--- | :--- |\n| 1 | 2 |"
    );

    let reopened = Document::new(&saved, None);
    assert_eq!(reopened.blocks.len(), 2, "{:#?}", reopened.blocks);
    assert!(
        matches!(&reopened.blocks[0], Block::Paragraph { .. }),
        "{:#?}",
        reopened.blocks
    );
    assert!(
        matches!(&reopened.blocks[1], Block::Table { caption, .. } if caption == "表1-1 this is title"),
        "重新打开后标题应仍归属于表格：{:#?}",
        reopened.blocks
    );
}

/// 进入单元格编辑态后，各列应铺满表格卡片的内宽：不能因为 TextEdit 的
/// 内边距吞掉列宽而在右侧留出空白，导致横线 / 竖线接不上外框。
#[test]
fn table_edit_cells_span_full_table_card_width() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new(
        "| 特性 | 说明 |\n| --- | --- |\n| **开箱即用** | 一段较长的说明文字用来把第二列撑宽 |",
        None,
    );
    let mut state = EditorState::default();
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 400.0));
    let input = egui::RawInput {
        screen_rect: Some(screen),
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
    fn collect(shape: &egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
        match shape {
            egui::Shape::Rect(r) => out.push(r.clone()),
            egui::Shape::Vec(v) => {
                for s in v {
                    collect(s, out);
                }
            }
            _ => {}
        }
    }
    let mut rects = Vec::new();
    for cs in &out.shapes {
        collect(&cs.shape, &mut rects);
    }
    // 表格最外层圆角卡片：铺色、圆角、面积最大。
    let card = rects
        .iter()
        .filter(|r| {
            r.fill.a() > 0
                && r.corner_radius.nw > 0
                && r.rect.width() > 500.0
                && r.rect.height() > 40.0
                && r.rect.top() < 100.0
        })
        .max_by(|a, b| {
            (a.rect.width() * a.rect.height())
                .partial_cmp(&(b.rect.width() * b.rect.height()))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .expect("应找到表格外层卡片");
    // 单元格背景：直角、铺色、在卡片工具栏下方；同行矩形首尾相接并铺满内宽。
    let mut cells: Vec<egui::Rect> = rects
        .iter()
        .filter(|r| {
            r.fill.a() > 0
                && r.corner_radius.nw == 0
                && r.rect.width() > 30.0
                && r.rect.height() > 10.0
                && r.rect.top() >= card.rect.top() + 30.0
                && r.rect.right() <= card.rect.right() + 0.5
                && r.rect.left() >= card.rect.left() - 0.5
        })
        .map(|r| r.rect)
        .collect();
    assert!(!cells.is_empty(), "应能找到编辑态单元格背景");
    let first_top = cells.iter().map(|r| r.top()).fold(f32::INFINITY, f32::min);
    cells.retain(|r| (r.top() - first_top).abs() < 0.6);
    cells.sort_by(|a, b| a.left().total_cmp(&b.left()));
    let row_left = cells[0].left();
    let row_right = cells.iter().map(|r| r.right()).fold(f32::MIN, f32::max);
    assert!(
        (row_left - card.rect.left()).abs() < 0.6,
        "首列应贴齐卡片左边：cell_left={row_left} card_left={}",
        card.rect.left()
    );
    assert!(
        (row_right - card.rect.right()).abs() < 0.6,
        "末列应贴齐卡片右边，不能和右侧外框之间留空白：cell_right={row_right} card_right={}",
        card.rect.right()
    );
    for pair in cells.windows(2) {
        assert!(
            (pair[0].right() - pair[1].left()).abs() < 0.6,
            "相邻单元格之间不应有横向断缝：{:?} / {:?}",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn wrapped_table_row_fills_full_height_in_edit_mode() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new(
        "| 元素 | 初始化前 | 初始化后 |\n| --- | --- | --- |\n| 数据库列表 | 无 | 出现 postgres、template1、<你的用户名> 三个库这是一段很长的文字会换行 |",
        None,
    );
    let mut state = EditorState::default(); // active=0 → 表格编辑态
    let ctx = egui::Context::default();
    // 视口放宽：字体度量（前面测试装了真实字体时）会改变列宽，窄视口下末行单元格可能被挤窄漏检。
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 500.0));
    let mut run = || -> Vec<egui::epaint::ClippedShape> {
        let input = egui::RawInput {
            screen_rect: Some(screen),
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
        out.shapes
    };
    let _ = run();
    let shapes = run();
    assert!(state.table_draft.is_some(), "应已进入表格编辑态");

    // 单元格底色与行内代码芯片底形一起包在 Shape::Vec 里：递归收集全部矩形，
    // 不能用 find_map（三格合进同一个 Vec 时只会取到第一格）。
    fn cell_rects(shape: &egui::Shape, out: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Rect(r)
                if r.rect.width() > 30.0
                    && r.rect.height() > 10.0
                    && r.rect.top() > 45.0
                    && r.fill.a() > 0 =>
            {
                out.push(r.rect);
            }
            egui::Shape::Vec(v) => {
                for s in v {
                    cell_rects(s, out);
                }
            }
            _ => {}
        }
    }
    let mut cells = Vec::new();
    for cs in &shapes {
        cell_rects(&cs.shape, &mut cells);
    }
    let last_top = cells.iter().map(|r| r.top()).fold(f32::MIN, f32::max);
    let last_row: Vec<egui::Rect> = cells
        .into_iter()
        .filter(|r| (r.top() - last_top).abs() < 0.5)
        .collect();
    // 字体度量会影响列宽与单元格矩形是否被视口/过滤条件纳入，
    // 这里只要求末行至少两格参与等高校验，不再绑定精确三格。
    assert!(
        last_row.len() >= 2,
        "编辑态应画出末行单元格 TextEdit 背景，实际 {last_row:?}"
    );
    let row_bottom = last_row.iter().map(|r| r.bottom()).fold(f32::MIN, f32::max);
    assert!(
        row_bottom - last_top > 40.0,
        "末行应被换行格撑高，实际 {row_bottom} - {last_top}"
    );
    for r in &last_row {
        assert!(
            (r.bottom() - row_bottom).abs() < 0.5,
            "编辑态同行较短单元格背景应与换行格等高：{last_row:?}"
        );
    }
    // 过滤掉单元格内的文字光标竖线（只占一行高），只看贯穿表格的列分隔线。
    let vlines: Vec<(f32, f32)> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::LineSegment { points, .. }
                if (points[0].x - points[1].x).abs() < 0.5
                    && (points[1].y - points[0].y).abs() > 60.0 =>
            {
                Some((points[0].y.min(points[1].y), points[0].y.max(points[1].y)))
            }
            _ => None,
        })
        .collect();
    assert!(vlines.len() >= 2, "编辑态应画出列分隔线，实际 {vlines:?}");
    for (_, bottom) in vlines {
        assert!(
            (bottom - row_bottom).abs() < 2.0,
            "编辑态列分隔线应止于行底 {row_bottom:.1}，实际 {bottom:.1}"
        );
    }
}
