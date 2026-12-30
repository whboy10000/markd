use super::harness::*;
use super::*;

/// 回归：拖选一行文字后连点两次加粗。
///
/// 拖选建立的是 `cross_sel`，处理完第一次点击后活动块仍在原来的块 0；
/// 旧实现不清活动块也不记住新选区，第二次点击会把**第 0 行**加粗，
/// 视口随之跳回顶部（用户看到「导航条往上跳、文字没取消加粗」）。
#[test]
fn bold_twice_after_drag_selection_toggles_off_same_line() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("第一行\n\n第二行文字\n\n第三行", None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..3 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };
    let find_bold = |shapes: &[egui::epaint::ClippedShape]| -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == "加粗"
                        && t.pos.y > TOOLBOX_AREA_TOP
                        && t.pos.y < TOP_BARS_HEIGHT =>
                {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .expect("工具条应有「加粗」按钮")
    };

    // 从可见文字左端拖到右端，建立落在本块内的 cross_sel（活动块仍是块 0）。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (start, end) = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "第二行文字" && t.pos.y > EDITOR_TOP => {
                Some((
                    t.pos + egui::vec2(2.0, t.galley.rect.height() * 0.5),
                    t.pos + egui::vec2(t.galley.rect.width() - 2.0, t.galley.rect.height() * 0.5),
                ))
            }
            _ => None,
        })
        .expect("应渲染「第二行文字」");
    drag_select(&ctx, &mut app, &mut frame, start, end);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 0, "拖选不应切换活动块");

    // 第一次：只加粗被选中的第二行。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    click_at(&ctx, &mut app, &mut frame, find_bold(&shapes));
    assert_eq!(
        app.doc.source(),
        "第一行\n\n**第二行文字**\n\n第三行",
        "第一次点击只应改选中行"
    );
    assert_eq!(app.editor.active, 2, "加粗后活动块应落到被改动的块");

    // 第二次：取消同一段的加粗，不能改到块 0（那会让视口跳回顶部）。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    click_at(&ctx, &mut app, &mut frame, find_bold(&shapes));
    assert_eq!(
        app.doc.source(),
        "第一行\n\n第二行文字\n\n第三行",
        "第二次点击应取消加粗，且不能碰第一行"
    );
    assert_eq!(app.editor.active, 2, "第二次点击不应把光标跳回顶部");
}

/// 回归：上面一段文字、下面一个列表，从文字拖到列表下方的空白处时，
/// 选区必须覆盖到最后一个列表项（以前指针离开块矩形后端点不再更新，
/// 表现为「拖到底也选不全」）。
#[test]
fn drag_paragraph_to_below_list_selects_all() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("上面这一段文字\n\n- 列表项一\n- 列表项二\n- 列表项三", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let find = |name: &str| -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
                _ => None,
            })
            .unwrap_or_else(|| panic!("未渲染：{name}"))
    };
    let start = find("上面这一段文字") + egui::vec2(2.0, 7.0);
    // 落在最后一个列表项下方：这里没有任何块的矩形，正好覆盖兜底逻辑。
    let end = find("列表项三") + egui::vec2(200.0, 40.0);
    drag_select(&ctx, &mut app, &mut frame, start, end);
    assert_eq!(
        crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel).as_deref(),
        Some("上面这一段文字\n\n列表项一\n列表项二\n列表项三"),
        "选区应覆盖整个列表，实际 {:?}",
        app.editor.cross_sel
    );
}

/// 回归：光标停在标题（活动 TextEdit）里，从标题拖到下方段落，
/// 跨块选区必须从标题里的按下字符一直覆盖到段落末端。
#[test]
fn drag_heading_to_paragraph_selects_all() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("# 标题\n\n下面是一段文字", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 活动标题的 TextEdit 只显示「标题」两个字（编辑态隐藏 `# ` 标记）；
    // 工具条/大纲/侧栏里也有同名文字，只取编辑区里（y 在工具条下方）那一个。
    let heading = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "标题" => Some(t.pos),
            _ => None,
        })
        .filter(|p| p.y > EDITOR_TOP)
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .expect("未渲染标题");
    // 从标题文字开头按下（保证锚点落在标题内），拖到段落最后一个字上。
    let start = heading + egui::vec2(2.0, 7.0);
    let (para, size) = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "下面是一段文字" && t.pos.y > EDITOR_TOP => {
                Some((t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("未渲染段落");
    let end = para + egui::vec2(size.x - 4.0, 7.0);
    drag_select(&ctx, &mut app, &mut frame, start, end);

    let text = crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel).unwrap_or_default();
    assert!(
        text.contains("下面是一段文字"),
        "从标题往下拖必须选中段落，实际选区 {:?}",
        app.editor.cross_sel
    );
    assert!(
        text.contains("标题"),
        "从标题按下时锚点必须落在标题内，实际选区 {:?}",
        app.editor.cross_sel
    );
}

/// 回归：活动段落里含 Markdown 标记（`**`）时，从可见文字处起拖，
/// 锚点必须换算到「所见文本」坐标，不能因隐藏标记而少选/漏选。
#[test]
fn drag_from_active_bold_paragraph_selects_visible_text() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("前缀**加粗**后缀\n\n下面一段文字", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let find = |pred: &dyn Fn(&str) -> bool, min_y: f32| -> (egui::Pos2, egui::Vec2) {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if pred(t.galley.text()) && t.pos.y > min_y => {
                    Some((t.pos, t.galley.size()))
                }
                _ => None,
            })
            .expect("未渲染目标文字")
    };
    // 编辑态缓冲区仍是原文（`**` 被排成透明字），文字形状里带标记。
    let (src, _) = find(&|t| t.contains("加粗") && t.contains('*'), EDITOR_TOP);
    let (para, size) = find(&|t| t.starts_with("下面一段文字"), EDITOR_TOP);
    let start = src + egui::vec2(2.0, 7.0);
    let end = para + egui::vec2(size.x - 4.0, 7.0);
    drag_select(&ctx, &mut app, &mut frame, start, end);

    let sel = app.editor.cross_sel.expect("应建立跨块选区");
    assert_eq!(
        (sel.0, sel.2),
        (0, 2),
        "锚点/终点块应为 0 和 2，实际 {sel:?}"
    );
    assert!(sel.1 <= 2, "锚点应按所见文本换算，实际 {sel:?}");
    let text = crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel).unwrap_or_default();
    assert!(text.contains("前缀"), "选区应从按下处开始，实际 {sel:?}");
    assert!(
        text.contains("下面一段文字"),
        "选区应覆盖下一段，实际 {sel:?}"
    );
}

/// 回归：反向从列表下方往上拖到段落，中间经过块间空档，也要选全。
#[test]
fn drag_list_up_to_paragraph_selects_all() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("上面这一段文字\n\n- 列表项一\n- 列表项二", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let find = |name: &str| -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
                _ => None,
            })
            .unwrap_or_else(|| panic!("未渲染：{name}"))
    };
    let start = find("列表项二") + egui::vec2(60.0, 7.0);
    let end = find("上面这一段文字") + egui::vec2(2.0, 7.0);
    drag_select(&ctx, &mut app, &mut frame, start, end);
    assert_eq!(
        crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel).as_deref(),
        Some("上面这一段文字\n\n列表项一\n列表项二"),
        "反向拖选也应覆盖全部内容，实际 {:?}",
        app.editor.cross_sel
    );
}

/// 表格里拖选：经过哪几格就选哪几格，Cmd+C 复制的正是这几格。
/// 之前一拖就把整张表变成跨块选区，想复制一行都不行（用户反馈）。
/// 想连上下文一起选走仍然可以：把指针拖出表格边界，整张表才进跨块选区。
#[test]
fn drag_inside_table_selects_cells_and_copies_them() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("| 名称 | 说明 |\n| --- | --- |\n| 甲 | 乙 |", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let find = |name: &str| -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
                _ => None,
            })
            .unwrap_or_else(|| panic!("未渲染：{name}"))
    };

    // 只在表格里拖：从「甲」到「乙」= 第二行那两格。
    let start = find("甲") + egui::vec2(3.0, 3.0);
    let end = find("乙") + egui::vec2(3.0, 3.0);
    drag_select(&ctx, &mut app, &mut frame, start, end);
    assert_eq!(
        app.editor.table_sel,
        Some((0, (1, 0), (1, 1))),
        "拖过的两个单元格应成为表格选区（行列含表头行）"
    );
    assert!(
        app.editor.cross_sel.is_none(),
        "表内拖选不该把整张表变成跨块选区：{:?}",
        app.editor.cross_sel
    );
    let (_, copied) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Copy]);
    assert_eq!(
        copied, "甲\t乙",
        "Cmd+C 应只复制选中的单元格，实际 {copied:?}"
    );
    // 剪切不该删掉表格内容，只复制。
    let (_, cut) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Cut]);
    assert_eq!(cut, "甲\t乙", "Cmd+X 应退化成复制，实际 {cut:?}");
    assert!(
        app.doc.source().contains("甲") && app.doc.source().contains("乙"),
        "表格单元格选区不该改动文档：{:?}",
        app.doc.source()
    );

    // 拖出表格边界：整张表进跨块选区（要连着上下文一起选时靠它）。
    app.editor.table_sel = None;
    let out = find("乙") + egui::vec2(3.0, 200.0);
    drag_select(&ctx, &mut app, &mut frame, start, out);
    let len = app.doc.blocks[0].plain().chars().count();
    assert_eq!(
        app.editor.cross_sel,
        Some((0, 0, 0, len)),
        "拖出表格后应把整张表交给跨块选区"
    );
    assert!(app.editor.table_sel.is_none(), "两套选区不能同时存在");
}

/// 用户反馈①：段落里有行内代码时拖不动。活动块含 `code_block`，
/// 从段首拖到段末，选中文字必须等于整段可见文本。
#[test]
fn drag_inside_active_paragraph_with_inline_code_selects_exact() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("前缀 `code_block` 后缀文字内容\n\n下面一段文字", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let (_, g) = editor_galley(&shapes, "code_block", EDITOR_TOP);
    let n = g.text().chars().count();
    let start = point_at(&shapes, "code_block", EDITOR_TOP, 0);
    let end = point_at(&shapes, "code_block", EDITOR_TOP, n);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    let sel = app
        .editor
        .cross_sel
        .expect("活动块内含行内代码应能拖选出选区");
    let got = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
    let want = app.doc.blocks[0].plain();
    assert_eq!(
        got.replace(' ', "").replace('_', ""),
        want.replace(' ', "").replace('_', ""),
        "拖到段末应选中整段可见文字，实际选区 {sel:?}（{got:?} vs {want:?}）"
    );
}

/// 用户反馈②：上面是标题、下面是含行内代码的段落，从标题拖进段落要选全。
#[test]
fn drag_heading_into_paragraph_with_inline_code_selects_exact() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(
        "# 标题文字\n\n段落里有 `inline_code` 后面的话也要一起选中\n\n第三段",
        None,
    );
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_at(&shapes, "标题文字", EDITOR_TOP, 0);
    let end = {
        let (_, g) = editor_galley(&shapes, "inline_code", EDITOR_TOP);
        point_at(&shapes, "inline_code", EDITOR_TOP, g.text().chars().count())
    };
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    let sel = app.editor.cross_sel.expect("标题→含行内代码段落应建立选区");
    let got = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
    let want = app.doc.blocks[2].plain();
    assert!(
        got.replace(' ', "").contains(&want.replace(' ', "")),
        "段落应整段选中，实际选区 {sel:?} 文本 {got:?}，应为 {want:?}"
    );
    assert!(got.contains("标题文字"), "标题文字应在选区内，实际 {got:?}");
}

/// 用户反馈③：按下点正好落在行内代码的字符上，再往下拖到下一段末尾。
#[test]
fn drag_started_on_inline_code_chip_selects_next_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(
        "第一段带 `some_code` 的文字内容\n\n第二段普通文字内容",
        None,
    );
    app.home = false;
    app.editor.active = 2;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_of_key(&shapes, "some_code", EDITOR_TOP, 3);
    let end = {
        let (_, g) = editor_galley(&shapes, "第二段普通文字", EDITOR_TOP);
        point_at(
            &shapes,
            "第二段普通文字",
            EDITOR_TOP,
            g.text().chars().count(),
        )
    };
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    let sel = app.editor.cross_sel.expect("从行内代码片上起拖应建立选区");
    let got = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
    assert!(
        got.contains("第二段普通文字内容"),
        "终点段应整段选中，实际选区 {sel:?} 文本 {got:?}"
    );
    assert!(
        got.contains("some_code") || got.contains("的文字内容"),
        "起点段代码片之后的文字应进入选区，实际 {got:?}"
    );
}

/// 反向拖选终点落在行内代码上：终点字符要按「所见文本」换算，不能偏。
#[test]
fn drag_ending_on_inline_code_maps_to_visible_index() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(
        "第一段普通文字内容\n\n第二段带 `some_code` 的文字内容",
        None,
    );
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_at(&shapes, "第一段普通文字", EDITOR_TOP, 0);
    // 终点精确落在代码片中间（渲染态 galley 无隐藏标记，字符下标即可见下标）
    let end = point_of_key(&shapes, "some_code", EDITOR_TOP, 4);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    let sel = app.editor.cross_sel.expect("拖到行内代码处应建立选区");
    assert_eq!(
        sel.0.max(sel.2),
        2,
        "终点块应是含行内代码的段落，实际 {sel:?}"
    );
    let plain2 = app.doc.blocks[2].plain();
    let ec = if sel.2 == 2 { sel.3 } else { sel.1 };
    let upto: String = plain2
        .chars()
        .take(ec.min(plain2.chars().count()))
        .collect();
    assert!(
        upto.contains("第二段带") && upto.contains("some"),
        "终点应落在代码片内部（可见文本口径），实际 ec={ec} 前缀 {upto:?}"
    );
    assert!(!upto.contains('_'), "终点不应越过代码片，实际 {upto:?}");
}

/// 穷举扫描：各种块类型 × 各种路径形态 × 各种活动块位置，
/// 把「拖不出选区」或「只选中一部分」的组合全部列出来。
#[test]
fn drag_path_sweep_finds_no_stuck_selections() {
    let docs = [
        (
            "纯段落+标题",
            "# 标题文字在这里\n\n下面是一段普通文字，用来做拖拽的终点区域。\n\n第三段文字内容。",
        ),
        (
            "行内代码段落",
            "第一段带 `some_code` 的文字内容在这里\n\n第二段带 `other_code` 的文字内容也在这里\n\n第三段收尾",
        ),
        (
            "加粗与链接",
            "**粗体文字** 与 [链接文字](https://e.com) 的段落内容\n\n后面一段普通文字内容用来当终点",
        ),
        (
            "标题+列表",
            "# 列表之上的标题\n\n- 列表项一内容\n- 列表项二内容\n\n列表之后的段落。",
        ),
        (
            "引用与代码块",
            "> 引用文字内容在这里。\n\n```rust\nfn main() {}\n```\n\n代码块之后的段落文字。",
        ),
        (
            "行内公式",
            "前 $x^2 + y^2$ 后的段落文字内容\n\n第二段普通文字内容在这里。",
        ),
        (
            "表格与任务",
            "| 甲列 | 乙列 |\n|:--|--:|\n| 一 | 二 |\n\n- [ ] 任务项内容\n- [x] 已完成项\n\n表格之后的段落。",
        ),
    ];
    let styles = [
        PathStyle::Fine,
        PathStyle::Coarse,
        PathStyle::Fast,
        PathStyle::LShaped,
        PathStyle::LeftMargin,
        PathStyle::RightBlank,
    ];
    let mut bad: Vec<String> = Vec::new();
    for (name, src) in docs {
        for style in styles {
            for active in [0usize, 2, 4] {
                let ctx = egui::Context::default();
                let mut app = test_app();
                let mut frame = eframe::Frame::_new_kittest();
                app.doc = Document::new(src, None);
                app.home = false;
                app.editor.active = active.min(app.doc.blocks.len() - 1);
                for _ in 0..3 {
                    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
                }
                let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
                // 起点取第一个有文字的块首字，终点取最后一个有文字的块末字之后。
                let firsts = [
                    "标题文字在这里",
                    "第一段带",
                    "粗体文字",
                    "列表之上的标题",
                    "引用文字内容",
                    "前 ",
                    "甲列",
                ];
                let lasts = [
                    "第三段文字内容",
                    "第三段收尾",
                    "后面一段普通文字",
                    "列表之后的段落",
                    "代码块之后的段落",
                    "第二段普通文字",
                    "表格之后的段落",
                ];
                let key0 = firsts.iter().copied().find(|k| shapes.iter().any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text().contains(k) && t.pos.y > EDITOR_TOP)));
                let key1 = lasts.iter().copied().find(|k| shapes.iter().any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text().contains(k) && t.pos.y > EDITOR_TOP)));
                let (Some(k0), Some(k1)) = (key0, key1) else {
                    bad.push(format!(
                        "{name}｜{style:?}｜active={active}：起点/终点文字没渲染出来"
                    ));
                    continue;
                };
                let start = point_at(&shapes, k0, EDITOR_TOP, 0);
                let (_, g) = editor_galley(&shapes, k1, EDITOR_TOP);
                let end = point_at(&shapes, k1, EDITOR_TOP, g.text().chars().count());
                drag_with_style(&ctx, &mut app, &mut frame, start, end, style);
                let Some(sel) = app.editor.cross_sel else {
                    bad.push(format!("{name}｜{style:?}｜active={active}：拖不出选区"));
                    continue;
                };
                let got = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
                let want = crate::editor::cross_sel_text(
                    &app.doc,
                    Some((0, 0, app.doc.blocks.len() - 1, usize::MAX)),
                )
                .unwrap_or_default();
                let sg: String = got.chars().filter(|c| !c.is_whitespace()).collect();
                let sw: String = want.chars().filter(|c| !c.is_whitespace()).collect();
                if sg != sw {
                    // 报出第一段没进选区的内容，便于定位是哪一块漏了。
                    let mut tail = String::new();
                    for w in sw.split_inclusive(|c: char| c == '。' || c == '\n') {
                        if !sg.contains(&w[..w.len().min(6)]) {
                            tail.push_str(w);
                        }
                    }
                    bad.push(format!(
                        "{name}｜{style:?}｜active={active}：只选中一部分（选区 {sel:?}）漏：{}",
                        if tail.is_empty() {
                            "（内容顺序或末尾差异）".to_string()
                        } else {
                            tail
                        }
                    ));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "拖选扫描发现 {} 个未通过组合：\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// 长文档 + 多行内标记混排：逐行、逐块拖选都不能漏。
#[test]
fn drag_sweep_multiline_and_marked_text_is_exact() {
    let long = "这一段足够长会自然换行到第二行甚至第三行，中间还夹着 `some_code`、**粗体文字**、\
                [一个链接](https://example.com) 以及行内公式 $x_i^2 + y_i^2$，后面继续补充内容：\
                水准测量在每个测段都要做前后视距差检核，超过限值就要重测；这里再写一些文字，\
                保证排版一定会折到第二行、第三行上去，这样拖选跨行时的端点才检验得出来。";
    let src = format!(
        "# 混排标题在上方\n\n{long}\n\n{long}\n\n> 引用同样带 `代码` 与 **粗体**，也要能整段拖选出来。\n\n\
         - 列表项里带 `代码` 的长文字，用来检查列表项作为端点时选区是否落全内容。\n- 第二个列表项文字。\n\n\
         结束段。"
    );
    let styles = [
        PathStyle::Fine,
        PathStyle::Coarse,
        PathStyle::Fast,
        PathStyle::LShaped,
        PathStyle::LeftMargin,
        PathStyle::RightBlank,
    ];
    let mut bad: Vec<String> = Vec::new();
    for style in styles {
        for active in [0usize, 2, 4, 8] {
            let ctx = egui::Context::default();
            let mut app = test_app();
            let mut frame = eframe::Frame::_new_kittest();
            app.doc = Document::new(&src, None);
            app.home = false;
            app.editor.active = active.min(app.doc.blocks.len() - 1);
            for _ in 0..3 {
                run_real_frame(&ctx, &mut app, &mut frame, vec![]);
            }
            let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
            let Some((_, g)) = shapes.iter().find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text().contains("some_code") && t.pos.y > EDITOR_TOP =>
                {
                    Some((t.pos, &*t.galley))
                }
                _ => None,
            }) else {
                bad.push(format!("{style:?}｜active={active}：没渲染出混排段落"));
                continue;
            };
            let rows = g.rows.len();
            assert!(
                rows >= 2,
                "混排段落应换行，实际 {rows} 行（用例前提不成立）"
            );
            // 目标：从本段首字拖到「结束段」的最后一个字之后。
            let end_key = "结束段。";
            let (_, ge) = editor_galley(&shapes, end_key, EDITOR_TOP);
            // 起点取「混排段落第一个字」，与下面 want 从该块整块起算保持一致。
            let start = point_at(&shapes, "some_code", EDITOR_TOP, 0);
            let end = point_at(&shapes, end_key, EDITOR_TOP, ge.text().chars().count());
            drag_with_style(&ctx, &mut app, &mut frame, start, end, style);
            let got = sweep_expect(&app.doc, app.editor.cross_sel);
            let want = {
                let n = app.doc.blocks.len() - 1;
                let start_block = app
                    .doc
                    .blocks
                    .iter()
                    .position(|b| b.plain().contains("some_code"))
                    .expect("混排段落存在");
                let mut v: Vec<String> = Vec::new();
                for i in start_block..=n {
                    v.push(app.doc.blocks[i].plain());
                }
                v.join("\n\n")
            };
            let sg: String = got.chars().filter(|c| !c.is_whitespace()).collect();
            let sw: String = want.chars().filter(|c| !c.is_whitespace()).collect();
            if sg != sw {
                bad.push(format!(
                    "{style:?}｜active={active}｜起点段 {rows} 行：漏字（选区 {:?}）",
                    app.editor.cross_sel
                ));
            }
        }
    }
    assert!(bad.is_empty(), "混排长文拖选未通过：\n{}", bad.join("\n"));
}

/// 指针网格扫查：在正文的每一个 y（含块内留白、块间空档、左侧缩进、右侧空白）
/// 落点都必须 ① 建立选区，② 终点块 = 产品本帧真实矩形里该行的归属块，
/// ③ 锚点与终点之间的所有内容块必须整块进选区（不允许「只选中一部分」）。
#[test]
fn drag_endpoint_grid_covers_every_pointer_row() {
    for src in GRID_DOCS {
        grid_sweep(src);
    }
}

/// 行内代码 / 加粗 / 链接混排的活动段落：把指针逐点放到每个字符上，
/// 松手后的终点必须与该点在最终版式下对应的可见字符一致（允许 ±1 字符）。
/// 这一条专治「有行内代码就只选中半截」：光标进入标记内部会露出 `**`/反引号，
/// 版式当场位移，端点算错就表现为漏选。
#[test]
fn drag_endpoint_char_matches_pointer_over_marked_text() {
    let src = "先看 `alpha_code` 与 **粗体文字** 再加 [一个链接](https://example.com) 后面的中文内容，\
               段落要足够长才会折行，第二行同样夹着 `beta_code` 与 **另一段粗体**，用来逐点验证终点字符。\n\n\
               收尾段落。";
    for (tag, active) in [
        ("活动块（编辑态）", 0usize),
        ("渲染态（活动块在别处）", 2usize),
    ] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let mut frame = eframe::Frame::_new_kittest();
        app.doc = Document::new(src, None);
        app.home = false;
        app.editor.active = active;
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let key = "alpha_code";
        let (_, g) = editor_galley(&shapes, key, EDITOR_TOP);
        let n = g.text().chars().count();
        let anchor = point_at(&shapes, key, EDITOR_TOP, 0);
        let plain: String = app.doc.blocks[0].plain();
        let mut bad: Vec<String> = Vec::new();
        // 逐字符取样（步长 3 个字符，兼顾覆盖与耗时）。
        let mut ch = 2usize;
        while ch < n {
            let target = point_at(&shapes, key, EDITOR_TOP, ch);
            run_real_frame(
                &ctx,
                &mut app,
                &mut frame,
                vec![egui::Event::PointerMoved(anchor)],
            );
            run_real_frame(
                &ctx,
                &mut app,
                &mut frame,
                vec![pointer_button(anchor, true)],
            );
            let warm = egui::pos2(anchor.x + 30.0, anchor.y);
            run_real_frame(
                &ctx,
                &mut app,
                &mut frame,
                vec![egui::Event::PointerMoved(warm)],
            );
            let mut cur = warm;
            let steps = (((target - warm).length() / 10.0).ceil() as usize).max(1);
            for k in 1..=steps {
                let t = k as f32 / steps as f32;
                cur = egui::pos2(
                    warm.x + (target.x - warm.x) * t,
                    warm.y + (target.y - warm.y) * t,
                );
                run_real_frame(
                    &ctx,
                    &mut app,
                    &mut frame,
                    vec![egui::Event::PointerMoved(cur)],
                );
            }
            // 期望字符按「指针被解释的那一帧的版式」换算：先抓一帧形状再松手。
            // 拖选期间标记露出是冻结的，但按下那一帧活动块可能切进编辑态、标记随之
            // 露出/藏起，同一屏幕坐标对应的字符就变了——拿松手后的版式当基准，
            // 会差好几个字（旧版本这里用「字号 ≤0.5 才算藏」的换算，恰好把那点
            // 版式差抵消掉，改用 `markup_mask` 之后就露出来了）。
            let (drag_shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
            let (o2, g2) = editor_galley(&drag_shapes, key, EDITOR_TOP);
            let expect_buf = g2
                .cursor_from_pos(cur - o2)
                .index
                .0
                .min(g2.text().chars().count());
            let expect =
                crate::render::plain_char_index(g2, &plain, expect_buf).min(plain.chars().count());
            run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(cur, false)]);
            let Some(sel) = app.editor.cross_sel else {
                bad.push(format!("{tag} 字符 {ch}：没有选区"));
                ch += 3;
                continue;
            };
            let got = if sel.2 == 0 { sel.3 } else { sel.1 };
            if got.abs_diff(expect) > 1 {
                bad.push(format!(
                    "{tag} 取样字符 {ch}（p={cur:?}）：终点字符 {got} ≠ 落点 {expect}"
                ));
            }
            app.editor.cross_sel = None;
            ch += 3;
        }
        assert!(
            bad.is_empty(),
            "{tag}：逐点拖选终点未通过 {} 处：\n{}",
            bad.len(),
            bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n")
        );
    }
}

/// 逐块起拖：文档里每一种块都当作拖选的起点按下，向下拖到最后一块，
/// 锚点必须锁在被按下的块上（专治「在表格/代码块/引用/任务项上按下拖不动」）。
#[test]
fn every_block_type_can_start_a_drag() {
    let src = "# 起点扫查标题\n\n\
               起点扫查段落带 `code_a` 文字内容。\n\n\
               > 起点扫查引用文字内容。\n\n\
               - 起点扫查列表项内容带 `code_b`\n\
               - [ ] 起点扫查任务项内容\n\n\
               1. 起点扫查有序项内容\n\n\
               ```rust\nfn grid_start() {}\n```\n\n\
               | 起点甲 | 起点乙 |\n|:--|--:|\n| 丙 | 丁 |\n\n\
               $$\nx^2+y^2=z^2\n$$\n\n\
               尾注句子[^gn]与收尾段落。\n\n[^gn]: 起点扫查脚注内容文字。";
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(src, None);
    app.home = false;
    for _ in 0..3 {
        run_real_frame_tall(&ctx, &mut app, &mut frame, vec![]);
    }
    // 工具条加高后视口里可见的块会随焦点变化：块进入编辑态后高度会变，
    // 所以每一轮都要重新量矩形和文字位置，不能用一开始缓存的那一套。
    let indices: Vec<usize> = app
        .editor
        .last_block_rects
        .iter()
        .map(|(i, _)| *i)
        .collect();
    let mut bad: Vec<String> = Vec::new();
    for i in indices {
        let (shapes, _) = run_real_frame_ext_tall(&ctx, &mut app, &mut frame, vec![]);
        let rects: Vec<(usize, egui::Rect)> = app
            .editor
            .last_block_rects
            .iter()
            .map(|(i, r)| {
                (
                    *i,
                    egui::Rect::from_min_max(egui::pos2(r.0, r.1), egui::pos2(r.2, r.3)),
                )
            })
            .collect();
        let Some((_, r)) = rects.iter().find(|(j, _)| *j == i).copied() else {
            continue;
        };
        let (last, last_rect) = *rects.last().expect("有块矩形");
        if matches!(app.doc.blocks[i], crate::ast::Block::Blank { .. }) || i == last {
            continue;
        }
        // 按下点：块内文字优先，没有文字的块用矩形中心。
        let key: String = app.doc.blocks[i]
            .plain()
            .split_whitespace()
            .max_by_key(|w| w.chars().count())
            .unwrap_or("")
            .chars()
            .take(8)
            .collect();
        let press = match (
            key.is_empty(),
            shapes.iter().find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text().contains(&key) && t.pos.y > EDITOR_TOP => {
                    Some(t.pos)
                }
                _ => None,
            }),
        ) {
            (false, Some(p)) => egui::pos2(p.x + 4.0, p.y + 7.0),
            _ => r.center(),
        };
        let end = egui::pos2(last_rect.center().x, last_rect.bottom() - 3.0);
        app.editor.cross_sel = None;
        run_real_frame_tall(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(press)],
        );
        run_real_frame_tall(
            &ctx,
            &mut app,
            &mut frame,
            vec![pointer_button(press, true)],
        );
        let mut cur = press;
        for k in 1..=8 {
            let t = k as f32 / 8.0;
            cur = egui::pos2(
                press.x + (end.x - press.x) * t,
                press.y + (end.y - press.y) * t,
            );
            run_real_frame_tall(
                &ctx,
                &mut app,
                &mut frame,
                vec![egui::Event::PointerMoved(cur)],
            );
        }
        run_real_frame_tall(&ctx, &mut app, &mut frame, vec![pointer_button(cur, false)]);
        let Some(sel) = app.editor.cross_sel else {
            bad.push(format!("块 {i} 起拖：没有建立选区（按下点 {press:?}）"));
            continue;
        };
        let anchor = sel.0.min(sel.2);
        if anchor != i {
            bad.push(format!(
                "块 {i}（{}）起拖：锚点应锁在本块，实际 {anchor}（{sel:?}，按下点 {press:?}）",
                kind_of(&app.doc.blocks[i])
            ));
            continue;
        }
        if sel.0.max(sel.2) < last {
            bad.push(format!("块 {i} 起拖：终点没到最后一块 {last}（{sel:?}）"));
        }
    }
    assert!(
        bad.is_empty(),
        "逐块起拖未通过 {} 处：\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// 回归：按下点落在代码面板之外（正文右边距）再拖进代码文字，终点要跟着
/// 指针落到字符上。此前终点只在按下点也落在代码区时才上报，锚点被兜底定成块首
/// 后就再也不更新，表现成「拖了半天一个字符也没选中」。
#[test]
fn drag_starting_outside_code_panel_follows_pointer() {
    let (ctx, mut app, mut frame) = code_doc_app();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let panel = app
        .editor
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 2)
        .map(|(_, r)| *r)
        .expect("代码块矩形");
    let start = egui::pos2(panel.2 + 6.0, code_char_pos(&shapes, "ccc", LINE3).y);
    let end = code_char_pos(&shapes, "bbb", LINE2);
    drag_path(&ctx, &mut app, &mut frame, &[start, end]);
    let (a, ac, b, bc) = app
        .editor
        .cross_sel
        .unwrap_or_else(|| panic!("代码块外起拖、拖进代码后应建立选区"));
    assert_eq!((a, b), (2, 2), "选区应只在代码块内，实际 {a}→{b}");
    let hi = ac.max(bc);
    assert!(
        (hi as isize - LINE2 as isize).abs() <= 2,
        "终点该跟到指针那一步的字符 {LINE2}，实际 ({ac}, {bc}) / 整块 0..{CODE_LEN}"
    );
}

/// 回归：往上拖经过代码块功能栏时，端点要停在最后落到的那个字符，
/// 不能因为指针落在「整块矩形内但没有文字」的位置就跳成块尾——
/// 那正是「往上拖，底下几行却全被选中」。
#[test]
fn drag_up_through_code_header_does_not_jump_to_block_end() {
    let (ctx, mut app, mut frame) = code_doc_app();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let panel = app
        .editor
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 2)
        .map(|(_, r)| *r)
        .expect("代码块矩形");
    let start = code_char_pos(&shapes, "ccc", LINE3);
    // 功能栏正中：在面板里、代码文字上方。
    let header = egui::pos2(
        start.x,
        (panel.1 + code_char_pos(&shapes, "aaa", 0).y) * 0.5,
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start)],
    );
    let mk = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    run_real_frame(&ctx, &mut app, &mut frame, vec![mk(start, true)]);
    for t in 1..=6 {
        let f = t as f32 / 6.0;
        let p = egui::pos2(
            start.x + (header.x - start.x) * f,
            start.y + (header.y - start.y) * f,
        );
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(p)],
        );
    }
    run_real_frame(&ctx, &mut app, &mut frame, vec![mk(header, false)]);
    let (a, ac, b, bc) = app
        .editor
        .cross_sel
        .unwrap_or_else(|| panic!("代码块内往上拖应建立选区"));
    assert_eq!((a, b), (2, 2), "选区应只在代码块内");
    let (lo, hi) = (ac.min(bc), ac.max(bc));
    assert!(
        hi < CODE_LEN,
        "终点跳到块尾了（往上拖却选中下面所有行）：实际 ({lo}, {hi}) / {CODE_LEN}"
    );
}

/// 回归：锚点在代码块里，往下拖出该块（经过块间空白落到下一段文字）时，
/// 选区必须一直延伸到指针处。「锚点在本块就跳过整块端点」只该在指针仍
/// 留在该块矩形内时生效，不能把跨块延伸一起削掉。
#[test]
fn drag_from_code_block_down_across_blocks_selects_through() {
    let (ctx, mut app, mut frame) = code_doc_app();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = code_char_pos(&shapes, "ccc", LINE3);
    let end = code_char_pos(&shapes, "para below", 5);
    drag_path(&ctx, &mut app, &mut frame, &[start, end]);
    let (a, ac, b, bc) = app.editor.cross_sel.expect("跨块拖选应建立选区");
    assert_eq!(
        (a, b),
        (2, 4),
        "选区应从代码块延伸到后面的段落，实际 {a}→{b}"
    );
    assert!(ac > 0, "锚点该落在按下处的字符上，实际 {ac}");
    assert_eq!(bc, 5, "终点应落在后面段落里指针那一步的字符，实际 {bc}");
    let copied = crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel).unwrap_or_default();
    for key in ["ccc", "ddd", "para"] {
        assert!(
            copied.contains(key),
            "拖过的内容漏了「{key}」，实际 {copied:?}"
        );
    }
    assert!(
        !copied.contains("aaa"),
        "没拖到的第一行不该进来，实际 {copied:?}"
    );
}

/// 回归：拖选一段文字后点工具条的行内样式按钮，滚动条不能跳。
///
/// 拖选会留下 `cross_sel`，而工具条在编辑区上方；旧逻辑只要看到 `cross_sel`
/// 且鼠标按着，就按指针位置执行「拖选越界自动滚动」，于是点一下按钮正文
/// 就被向上拽一截（用户看到的「加粗 / 下划线后滚动条跳转」）。
#[test]
fn inline_style_after_drag_selection_keeps_scroll() {
    for (label, open, close) in [
        ("加粗", "**", "**"),
        // 下划线命令按默认设置色（黑 #111827）写出带 style 的标签。
        (
            "下划线",
            "<u style=\"text-decoration-color:#111827\">",
            "</u>",
        ),
        ("斜体", "<em>", "</em>"),
        ("删除线", "~~", "~~"),
    ] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let src = (1..=60)
            .map(|i| format!("第{i}段文字内容"))
            .collect::<Vec<_>>()
            .join("\n\n");
        app.doc = Document::new(&src, None);
        app.home = false;
        let mut frame = eframe::Frame::_new_kittest();
        for _ in 0..4 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        // 往下翻到中后段，并把滚动位置停在最大值（最容易暴露「越界自动滚动」）。
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -2800.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Default::default(),
        };
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(egui::pos2(400.0, 400.0)), wheel],
        );
        for _ in 0..30 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }

        // 取一条完整可见的段落，从文字左端拖到右端建立选区。
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let (para, rect) = (1..=60)
            .find_map(|i| {
                let n = format!("第{i}段文字内容");
                shapes.iter().find_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) if t.galley.text() == n && t.pos.y > EDITOR_TOP => {
                        Some((i, egui::Rect::from_min_size(t.pos, t.galley.rect.size())))
                    }
                    _ => None,
                })
            })
            .expect("滚动后应能看到至少一段文字");
        let start = rect.left_center() + egui::vec2(2.0, 0.0);
        let end = rect.right_center() - egui::vec2(2.0, 0.0);
        drag_select(&ctx, &mut app, &mut frame, start, end);
        for _ in 0..3 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        assert!(app.editor.cross_sel.is_some(), "{label}：拖选应建立选区");

        // 点工具条按钮：只改文字，画面不能动。先记录拖选稳定后的目标行与
        // 真实滚动偏移，不能用文字 y 坐标当滚动判据（段落高度/编辑态排版
        // 差几像素会打成假阳性，见 AGENTS.md「拖选选区」回归口径）。
        let needle = format!("第{para}段文字内容");
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let y_before = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == needle && t.pos.y > EDITOR_TOP => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{label}：拖选后应仍能看到目标段落"))
            .y;
        let scroll_before = app.editor.scroll_offset;
        let button = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == label
                        && t.pos.y > TOOLBOX_AREA_TOP
                        && t.pos.y < TOP_BARS_HEIGHT =>
                {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("工具条应有「{label}」按钮"));
        for ev in [
            vec![egui::Event::PointerMoved(button)],
            vec![pointer_button(button, true)],
            vec![pointer_button(button, false)],
        ] {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
        }
        for _ in 0..5 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let y_after = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text().contains(&needle) && t.pos.y > EDITOR_TOP =>
                {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{label}：应用后应仍能看到目标段落"));
        let scroll_after = app.editor.scroll_offset;
        assert!(
            (scroll_after - scroll_before).abs() < 0.5,
            "{label}：点工具条按钮不应改变滚动偏移：{scroll_before} → {scroll_after}"
        );
        // 编辑态比渲染态可能差 1~2pt 的排版高度，这不算滚；旧 bug 是整屏
        // 往上拽一块（实测 30pt 以上）。
        assert!(
            (y_after.y - y_before).abs() < 2.0,
            "{label}：滚动条不应跳动，目标行 y {y_before} → {}",
            y_after.y
        );
        assert_eq!(
            app.doc.blocks[(para - 1) * 2].source(),
            format!("{open}{needle}{close}"),
            "{label} 应只包裹选中的文字"
        );
    }
}

/// 回归（用户实际路径）：在一个比视口高的段落里拖选一段文字，再点行内格式按钮，
/// 画面不能动、标记要落在拖中的那一段上。
///
/// 两个坑叠加：①工具条在编辑区上方，遗留的 `cross_sel` 会让「拖选越界自动滚动」
/// 按指针位置滚一帧；②重复内容按第一次出现定位，光标被带到块首（块比视口高，
/// 块首在视口外），TextEdit 的光标跟随又把画面拽回去。
#[test]
fn inline_style_after_drag_selection_in_tall_block_keeps_view() {
    for (label, open, close) in [("斜体", "<em>", "</em>"), ("删除线", "~~", "~~")] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let unit = "很长的段落内容";
        let body = unit.repeat(1400);
        let mut parts: Vec<String> = (1..=30).map(|i| format!("第{i}段文字内容")).collect();
        parts.push(body.clone());
        parts.push("后记".to_string());
        app.doc = Document::new(&parts.join("\n\n"), None);
        app.home = false;
        let mut frame = eframe::Frame::_new_kittest();
        for _ in 0..4 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let long_idx = app
            .doc
            .blocks
            .iter()
            .position(|b| b.plain().starts_with(unit))
            .expect("长段落应在文档里");
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -1500.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Default::default(),
        };
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(egui::pos2(400.0, 400.0)), wheel],
        );
        for _ in 0..40 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }

        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        // 长段落是一个超高的单 galley，起点已经被滚到视口上方，所以不能按 y 过滤，
        // 只要它的矩形与编辑区有交集就算「在视口里」。
        let view = egui::Rect::from_min_max(egui::pos2(0.0, EDITOR_TOP), egui::pos2(1280.0, 760.0));
        let block = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == body => {
                    let r = egui::Rect::from_min_size(t.pos, t.galley.rect.size());
                    (r.intersects(view)).then_some(r)
                }
                _ => None,
            })
            .expect("长段落应有可见部分");
        // 在视口中间那一行拖选一小段。
        let y = (EDITOR_TOP + 300.0).clamp(block.top() + 12.0, block.bottom() - 12.0);
        let start = egui::pos2(block.left() + 12.0, y);
        let end = egui::pos2(block.left() + 200.0, y);
        let offset_before = app.editor.scroll_offset;
        drag_select(&ctx, &mut app, &mut frame, start, end);
        for _ in 0..3 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        assert!(
            app.editor.cross_sel.is_some(),
            "拖选应建立选区（不然这条回归不成立）"
        );

        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let button = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == label
                        && t.pos.y > TOOLBOX_AREA_TOP
                        && t.pos.y < TOP_BARS_HEIGHT =>
                {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("工具条应有「{label}」按钮"));
        let offset_before_click = app.editor.scroll_offset;
        for ev in [
            vec![egui::Event::PointerMoved(button)],
            vec![pointer_button(button, true)],
            vec![pointer_button(button, false)],
        ] {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
        }
        for _ in 0..8 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let offset_after = app.editor.scroll_offset;
        assert!(
            (offset_after - offset_before_click).abs() < 1.0,
            "{label}：点按钮不应让视口滚走，offset {offset_before_click} → {offset_after}"
        );
        assert!(
            offset_before > 0.0,
            "应确实滚动过（否则这条回归不成立），offset={offset_before}"
        );

        let src = app.doc.blocks[long_idx].source();
        let wrap_at = src.find(open).unwrap_or_else(|| {
            panic!(
                "{label}：应给拖中的文字加标记，实际 {:?}",
                &src[..40.min(src.len())]
            )
        });
        // 拖选点在块中间（块首早已滚到视口上方），包裹位置也必须在中间。
        assert!(
            wrap_at > 100,
            "{label}：包裹位置应是拖中的那一段，而不是块首附近：{wrap_at}"
        );
        assert_eq!(app.editor.active, long_idx, "活动块应停在被改的那一段");
        assert!(
            app.editor.last_cursor > 100,
            "{label}：光标应跟着选中片段走，而不是被拉回块首，cursor={}",
            app.editor.last_cursor
        );
        assert_eq!(
            app.doc.blocks[long_idx].source().matches(open).count(),
            // 只包一段：开闭对称的标记（`~~`）出现两次，成对标记（`<em>`/`</em>`）各一次。
            if open == close { 2 } else { 1 },
            "{label}：只应包住拖中的那一段"
        );
    }
}

/// 用户反馈：从前往后拖一行文字，第一个字没被选中。
///
/// 按下点落在第一个字的右半边时，`cursor_from_pos` 给出的插入点在该字之后，
/// 锚点直接用它就把这个字漏在选区外。锚点必须按拖动方向取字符格左界。
#[test]
fn drag_forward_from_inside_first_char_keeps_it_selected() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字内容\n\n第二段文字", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let (_, g) = editor_galley(&shapes, "第一段文字内容", EDITOR_TOP);
    let n = g.text().chars().count();
    let start = point_in_char(&shapes, "第一段文字内容", EDITOR_TOP, 0, 0.8);
    let end = point_at(&shapes, "第一段文字内容", EDITOR_TOP, n);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    let sel = app.editor.cross_sel.expect("活动段落内拖选应建立选区");
    let got = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
    assert_eq!(
        got, "第一段文字内容",
        "按下点落在首字右半边时，第一个字也必须在选区里；实际选区 {sel:?} 文本 {got:?}"
    );
}

/// 用户反馈：从后往前拖一行文字，最后一个字没被选中。
///
/// 按下点落在最后一个字的左半边时插入点在该字之前，锚点用它同样会漏掉这个字；
/// 往回拖时锚点要取字符格右界。
#[test]
fn drag_backward_from_inside_last_char_keeps_it_selected() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字内容\n\n第二段文字", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let (_, g) = editor_galley(&shapes, "第一段文字内容", EDITOR_TOP);
    let n = g.text().chars().count();
    let start = point_in_char(&shapes, "第一段文字内容", EDITOR_TOP, n - 1, 0.2);
    let end = point_at(&shapes, "第一段文字内容", EDITOR_TOP, 0);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    let sel = app.editor.cross_sel.expect("反向拖选应建立选区");
    let got = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
    assert_eq!(
        got, "第一段文字内容",
        "按下点落在末字左半边时，往回拖也要选中这个字；实际选区 {sel:?} 文本 {got:?}"
    );
}

/// 渲染态块（非活动块）起拖同样按字符格算锚点：按下点在首字右半边时，
/// 首字也必须进选区。这条走的是另一条上报路径（`Action::PressCell`）。
#[test]
fn drag_from_rendered_block_keeps_pressed_first_char() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字内容\n\n第二段文字内容", None);
    app.home = false;
    // 活动块放到末尾，第一段就以渲染态呈现。
    app.editor.active = 2;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let (_, g) = editor_galley(&shapes, "第二段文字内容", EDITOR_TOP);
    let n2 = g.text().chars().count();
    let start = point_in_char(&shapes, "第一段文字内容", EDITOR_TOP, 0, 0.8);
    let end = point_at(&shapes, "第二段文字内容", EDITOR_TOP, n2);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    let sel = app.editor.cross_sel.expect("从渲染态块起拖应建立选区");
    let got = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
    assert!(
        got.starts_with("第一段文字内容"),
        "按下点在首字右半边时，首字也必须在选区里；实际选区 {sel:?} 文本 {got:?}"
    );
    assert!(
        got.ends_with("第二段文字内容"),
        "终点段应整段选中，实际选区 {sel:?} 文本 {got:?}"
    );
}

/// 用户反馈：拖选一段文字后按 Ctrl+X 剪切，光标往后跑到被删文字的末尾。
///
/// 剪切（跨块选区路径）以前只写 `last_cursor`、不设 `caret_req`，活动块的 TextEdit
/// 还留着自己那份光标状态（拖选时停在「拖到的那一头」）。缓冲区被删短后 TextEdit
/// 把旧下标钳到新长度——看上去就是光标一下子窜到被删文字的末尾。剪切后光标必须
/// 停在切走的那段文字**原来所在的位置**（选区起点）。
#[test]
fn cut_after_drag_selection_keeps_caret_at_cut_point() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("一二三四五六七八\n\n尾段", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 真实拖选「三四五六」（所见字符 2..6）。
    let start = point_in_char(&shapes, "一二三四五六七八", EDITOR_TOP, 2, 0.2);
    let end = point_at(&shapes, "一二三四五六七八", EDITOR_TOP, 6);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    assert_eq!(
        app.editor.cross_sel,
        Some((0, 2, 0, 6)),
        "拖选应覆盖 2..6，实际 {:?}",
        app.editor.cross_sel
    );

    // Ctrl+X（egui-winit 发的是 Event::Cut）。这里必须用单帧：stable 变体会把同一个
    // Cut 事件在后续几帧重复投递，第二帧选区已经没了，会再走一遍单块剪切。
    run_real_frame_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Cut]);
    for _ in 0..2 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.blocks[0].source(),
        "一二七八",
        "剪切应删掉选中的四个字，实际 {:?}",
        app.doc.blocks[0].source()
    );
    assert_eq!(
        app.editor.last_cursor, 2,
        "剪切后光标应停在切走的文字原先的位置（字符 2），实际 {}",
        app.editor.last_cursor
    );
}

/// 用户反馈：选中一行文字删掉后按 Ctrl+Z，有时候「什么也不动」。
///
/// 拖选 → 退格删除 → Cmd+Z 必须把原文一个字不差地恢复回来。
#[test]
fn undo_after_deleting_drag_selection_restores_text() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("一二三四五六七八\n\n尾段", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_in_char(&shapes, "一二三四五六七八", EDITOR_TOP, 2, 0.2);
    let end = point_at(&shapes, "一二三四五六七八", EDITOR_TOP, 6);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    assert_eq!(
        app.editor.cross_sel,
        Some((0, 2, 0, 6)),
        "拖选应覆盖 2..6，实际 {:?}",
        app.editor.cross_sel
    );

    // 退格删除选中的四个字
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    for _ in 0..2 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.blocks[0].source(),
        "一二七八",
        "退格应删掉选中的四个字，实际 {:?}",
        app.doc.blocks[0].source()
    );

    // Cmd+Z 撤销
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers {
                command: true,
                mac_cmd: true,
                ..Default::default()
            }),
            egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers {
                    command: true,
                    ..Default::default()
                },
            },
        ],
    );
    for _ in 0..2 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.blocks[0].source(),
        "一二三四五六七八",
        "Cmd+Z 应恢复被删掉的四个字，实际 {:?}",
        app.doc.blocks[0].source()
    );
}

/// 用户反馈「有时候」撤销没反应：真正的触发条件是**按键时机**。
///
/// 活动块的 `TextEdit` 自带一份 egui 的 `Undoer`，它只在文字「稳定 1 秒」之后
/// 才落一个撤销点。删完立刻按 Ctrl+Z，两份历史碰巧一致，看不出问题；删完停顿
/// 一下再按，`Undoer` 里已经存下了「删除后」的快照，于是文档级撤销刚恢复原文，
/// 它紧跟着又按过期快照撤一次并写回文档——看上去就是「什么也没动」。
/// 这里用 90 帧空转（约 1.5s）把那个 1 秒的稳定窗口跨过去。
#[test]
fn undo_after_pause_restores_deleted_drag_selection() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("一二三四五六七八\n\n尾段", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_in_char(&shapes, "一二三四五六七八", EDITOR_TOP, 2, 0.2);
    let end = point_at(&shapes, "一二三四五六七八", EDITOR_TOP, 6);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    // 停顿：跨过 TextEdit 内部 Undoer 的 stable_time（1s）
    for _ in 0..90 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers {
                command: true,
                mac_cmd: true,
                ..Default::default()
            }),
            egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers {
                    command: true,
                    ..Default::default()
                },
            },
        ],
    );
    for _ in 0..2 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        "一二三四五六七八\n\n尾段",
        "停顿后按 Cmd+Z 也必须恢复原文，实际 {:?}",
        app.doc.source()
    );

    // 重做：Cmd+Shift+Z 应再删一次（撤销/重做用同一份历史，别把重做键吞掉）
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers {
                command: true,
                mac_cmd: true,
                shift: true,
                ..Default::default()
            }),
            egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers {
                    command: true,
                    shift: true,
                    ..Default::default()
                },
            },
        ],
    );
    for _ in 0..2 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        "一二七八\n\n尾段",
        "Cmd+Shift+Z 应重做删除，实际 {:?}",
        app.doc.source()
    );
}

/// 用户反馈：选中一段文字按 Ctrl+X，剪掉的内容比选中的多出四五个字
/// （选区后面没被选中的字也一起没了）。
///
/// 触发条件是段落里有「渲染时没藏起来」的标记：`<u>`、`[[双链]]`、`$公式$`、
/// `[^脚注]`、`![]()` 以前压根没有隐藏分支。它们占着 galley 的字位、字号又是
/// 正文大小，只按字号判断「不可见」就会把它们算成可见字符，换算出来的所见
/// 下标整体后移——用户看到选区是「乙下划线」，剪切却按「乙下划线丙丁」去删。
///
/// 注意：可见的 HTML `<span …>` 标签源码不在此列——它必须能被精确选中/删除，
/// 拖到它时改走 TextEdit 原生缓冲区选区（见 `quote_visible_span_tag_can_be_selected_and_deleted`）。
///
/// 落点用**缓冲区下标**给（按下第 1 个字符、拖到第 12 个），期望值用「所见文本
/// 前缀」独立算出来（把源码逐字符和 plain 对表），不依赖被测的那套换算。
#[test]
fn cut_after_drag_keeps_unselected_tail_in_visible_markup_blocks() {
    let docs = [
        "甲乙<u>下划线</u>丙丁戊己庚辛壬癸",
        "甲乙[[双链目标]]丙丁戊己庚辛壬癸",
        "甲乙[^注释]丙丁戊己庚辛壬癸",
        "甲乙**加粗**丙丁`代码`戊己庚辛壬癸",
        "甲乙普通段落丙丁戊己庚辛壬癸",
    ];
    for src in docs {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let mut frame = eframe::Frame::_new_kittest();
        app.doc = Document::new(&format!("{src}\n\n尾段文字"), None);
        app.home = false;
        app.editor.active = 0;
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let before = app.doc.blocks[0].plain();
        let plain_chars: Vec<char> = before.chars().collect();
        let key: String = plain_chars[0].to_string();
        let (_, g) = editor_galley(&shapes, &key, EDITOR_TOP);
        let n = g.text().chars().count();
        let start = point_at(&shapes, &key, EDITOR_TOP, 1);
        let end = point_at(&shapes, &key, EDITOR_TOP, 12.min(n));
        // 期望的所见区间：源码前 1 / 12 个字符里能对上的正文个数。
        let want_from = plain_prefix_len(src, 1);
        let want_to = plain_prefix_len(src, 12);
        let want: String = plain_chars[want_from..want_to].iter().collect();

        drag_select_fine(&ctx, &mut app, &mut frame, start, end);
        let sel = app.editor.cross_sel.expect("拖选应建立选区");
        let picked = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
        assert_eq!(
            picked, want,
            "{src:?}：选区必须和看到的选中文字一致（选区={sel:?}）"
        );

        let head: String = plain_chars[..want_from].iter().collect();
        let tail: String = plain_chars[want_to..].iter().collect();
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Cut]);
        for _ in 0..2 {
            run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let after = app.doc.blocks[0].plain();
        assert!(
            after.ends_with(&tail),
            "{src:?}：选区后面的字被多删了。\n  选中={picked:?}\n  应保留尾部={tail:?}\n  实际={after:?}"
        );
        assert!(
            after.starts_with(&head),
            "{src:?}：选区前面的字被多删了。\n  应保留开头={head:?}\n  实际={after:?}"
        );
    }
}

/// 用户反馈：引用开头的灯泡表情（`💡` + `U+FE0F`）选不中、也删不掉。
///
/// `💡\u{FE0F}` 是由两个码点组成的字素簇，epaint 的光标/退格按单个字符计：
/// 点表情右半边光标会落在簇内部，按删除只删掉不可见的变体选择符；双击只选中
/// 变体选择符；拖选只覆盖半个簇。修复后这些路径都必须把整个表情当作一个整体，
/// 删掉后引用前缀 `> ` 与后续文字保持完整。
#[test]
fn quote_emoji_vs16_click_delete_removes_whole_emoji_and_keeps_quote() {
    let src = "开头段落\n\n> \u{1F4A1}\u{FE0F} 这一步只能在 GUI 里点。";
    let want = "开头段落\n\n> 这一步只能在 GUI 里点。";
    for (label, key, half) in [
        ("left+Delete", egui::Key::Delete, 0.2f32),
        ("right+Backspace", egui::Key::Backspace, 0.8f32),
    ] {
        let ctx = egui::Context::default();
        markd_core_font::fonts::install(&ctx);
        let mut app = test_app();
        let mut frame = eframe::Frame::_new_kittest();
        app.doc = Document::new(src, None);
        app.home = false;
        app.editor.active = 0;
        for _ in 0..3 {
            let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let p = point_in_char(&shapes, "这一步", EDITOR_TOP, 0, half);
        click_at(&ctx, &mut app, &mut frame, p);
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        assert_eq!(app.editor.active, 2, "{label}: 点击后应激活引用块");
        assert_ne!(
            app.editor.last_cursor, 1,
            "{label}: 光标不能停在 emoji 与变体选择符之间"
        );
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        for _ in 0..2 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        assert_eq!(
            app.doc.source(),
            want,
            "{label}: 应整簇删掉表情且保留引用标记"
        );
    }
}

#[test]
fn quote_emoji_vs16_drag_selection_and_double_click_treat_emoji_as_one() {
    let src = "开头段落\n\n> \u{1F4A1}\u{FE0F} 这一步只能在 GUI 里点。";
    let want = "开头段落\n\n> 这一步只能在 GUI 里点。";
    // 1) 渲染态拖选：只画过表情一簇，选区必须覆盖整个表情，退格整簇删除。
    {
        let ctx = egui::Context::default();
        markd_core_font::fonts::install(&ctx);
        let mut app = test_app();
        let mut frame = eframe::Frame::_new_kittest();
        app.doc = Document::new(src, None);
        app.home = false;
        app.editor.active = 0;
        for _ in 0..3 {
            let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let start = point_in_char(&shapes, "这一步", EDITOR_TOP, 0, 0.2);
        let end = point_in_char(&shapes, "这一步", EDITOR_TOP, 0, 0.85);
        drag_select_fine(&ctx, &mut app, &mut frame, start, end);
        let picked =
            crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel).unwrap_or_default();
        assert_eq!(picked, "\u{1F4A1}\u{FE0F}", "拖选应覆盖整个表情字素簇");
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        for _ in 0..2 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        assert_eq!(app.doc.source(), want, "退格应整簇删除且不弄坏引用");
    }
    // 2) 活动引用内双击：原生选词按字符算会只选中变体选择符，必须整簇选中。
    {
        let ctx = egui::Context::default();
        markd_core_font::fonts::install(&ctx);
        let mut app = test_app();
        let mut frame = eframe::Frame::_new_kittest();
        app.doc = Document::new(src, None);
        app.home = false;
        app.editor.active = 2;
        app.editor.focus_req = Some(2);
        for _ in 0..3 {
            let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let p = point_in_char(&shapes, "这一步", EDITOR_TOP, 0, 0.8);
        for _ in 0..2 {
            run_real_frame_stable_ext(
                &ctx,
                &mut app,
                &mut frame,
                vec![egui::Event::PointerMoved(p), pointer_button(p, true)],
            );
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(p, false)]);
        }
        for _ in 0..2 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let sel = app.editor.sel.expect("双击应选中整个表情");
        assert_eq!(sel, (0, 2), "双击只应选中整个表情字素簇，实际 {sel:?}");
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        for _ in 0..2 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        assert_eq!(app.doc.source(), want, "双击后退格应整簇删除且保留引用前缀");
    }
}

/// 回归：非首块删除首字符时，TextEdit 会把光标从 1 变成 0；这时不能把
/// 「删掉首字符」误判成「在空行首按退格」，否则块会被错误并进上一块。
#[test]
fn backspace_deleting_first_char_in_second_paragraph_does_not_merge_blocks() {
    let ctx = egui::Context::default();
    markd_core_font::fonts::install(&ctx);
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段\n\n第二段", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = point_at(&shapes, "第二段", EDITOR_TOP, 1);
    click_at(&ctx, &mut app, &mut frame, p);
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.editor.active, 2);
    assert_eq!(app.editor.last_cursor, 1, "点击第一个字后应把光标放在 1");
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        "第一段\n\n二段",
        "应只删掉首字符，不能并块"
    );
    assert_eq!(app.doc.blocks.len(), 3, "段落块数不应变化（含中间空行）");
}

/// 回归：渲染态内容提示框的文字要按字符拖选，不能把整个提示框当成原子块全选。
#[test]
fn drag_select_rendered_callout_text_selects_chars_not_whole_box() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("> [!NOTE]\n> **标题**\n> 提示正文内容\n\n尾部段落", None);
    app.home = false;
    app.editor.active = app.doc.blocks.len() - 1;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    // 正文内拖选：只选中「提示正文」，而不是整块提示框。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_at(&shapes, "提示正文内容", EDITOR_TOP, 0);
    let end = point_at(&shapes, "提示正文内容", EDITOR_TOP, 4);
    drag_select(&ctx, &mut app, &mut frame, start, end);
    assert_eq!(
        crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel).as_deref(),
        Some("提示正文"),
        "内容提示正文应能按字符选中，实际 {:?}",
        crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel)
    );

    // 从自定义标题拖到正文：标题与正文的字符偏移必须连续对得上。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_at(&shapes, "标题", EDITOR_TOP, 0);
    let end = point_at(&shapes, "提示正文内容", EDITOR_TOP, 2);
    drag_select(&ctx, &mut app, &mut frame, start, end);
    assert_eq!(
        crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel).as_deref(),
        Some("标题 提示"),
        "跨标题与正文拖选应连续选中，实际 {:?}",
        crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel)
    );
}
