use super::*;

// 临时探针：定位渲染态/编辑态盒子顶差 5px 的来源
#[test]
fn probe_code_block_gap() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("前言\n\n```rust\nfn main() {}\n```", None);
    let mut state = EditorState::default();
    let ctx = egui::Context::default();

    let mut run =
        |doc: &mut Document, state: &mut EditorState, events: Vec<egui::Event>, tag: &str| {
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
                        true,
                        1,
                        &mut actions,
                    );
                });
            });
            out.textures_delta.clear();
            println!("--- [{tag}] ---");
            for cs in &out.shapes {
                match &cs.shape {
                    egui::Shape::Rect(r) if r.fill == theme.code_bg_top && r.rect.width() > 200.0 => {
                        println!(
                            "  code_bg 盒子顶 {:.1} 底 {:.1}",
                            r.rect.top(),
                            r.rect.bottom()
                        );
                    }
                    egui::Shape::Text(t) => {
                        let s = t.galley.text();
                        if s.contains("前言") || s.contains("main") {
                            println!(
                                "  文本 {:?} 顶 {:.1} 底 {:.1}",
                                s.chars().take(6).collect::<String>(),
                                t.pos.y + t.galley.rect.top(),
                                t.pos.y + t.galley.rect.bottom(),
                            );
                        }
                    }
                    _ => {}
                }
            }
        };

    run(&mut doc, &mut state, vec![], "渲染态");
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
        "点击按下",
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
        "点击抬起",
    );
    run(&mut doc, &mut state, vec![], "编辑态");
}

// 临时探针：三段文档的文本块坐标
#[test]
fn probe_para_positions() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("第一段\n\n第二段\n\n第三段", None);
    let mut state = EditorState::default();
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 900.0),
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
                1,
                &mut actions,
            );
        });
    });
    out.textures_delta.clear();
    for cs in &out.shapes {
        if let egui::Shape::Text(t) = &cs.shape {
            let s: String = t.galley.text().chars().take(6).collect();
            if !s.trim().is_empty() {
                println!(
                    "文本 {:?} 锚({:.1},{:.1}) rect={:?}",
                    s, t.pos.x, t.pos.y, t.galley.rect
                );
            }
        }
    }
}

/// 回归：两个段落之间的净距离应等于「设置→段落」的段落间距，
/// 中间的空行只是分隔符、不额外撑大间距；点击上一块再点下一块时
/// 所有块顶位置保持稳定，不出现「空出很大空间 / 文字上下跳」。
#[test]
fn paragraph_gap_equals_setting_and_click_does_not_shift_blocks() {
    fn rect(state: &EditorState, i: usize) -> egui::Rect {
        let (l, t, r, b) = state
            .last_block_rects
            .iter()
            .find(|(k, _)| *k == i)
            .map(|(_, r)| *r)
            .expect("块矩形");
        egui::Rect::from_min_max(egui::pos2(l, t), egui::pos2(r, b))
    }
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions = Vec::new();
    let mut doc = Document::new("第一段文字内容。\n\n第二段文字内容。", None);
    assert_eq!(doc.blocks.len(), 3, "段-空行-段");
    let mut state = EditorState::default();
    let ctx = egui::Context::default();
    for _ in 0..4 {
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
    }

    let gap = rect(&state, 2).top() - rect(&state, 0).bottom();
    // 空行只是分隔符：净距离不应超过「段距 + 一个空行高 + 基础块距」，
    // 即不能把段距和空行高度重复叠加成两倍大间距。
    let max_gap = theme.paragraph.spacing + crate::render::BLANK_ROW_HEIGHT + 5.0;
    assert!(
        gap <= max_gap,
        "段间距被空行重复撑大: gap={gap} max={max_gap}"
    );

    let tops_before: Vec<f32> = (0..3).map(|i| rect(&state, i).top()).collect();
    // 点上一块
    let p0 = rect(&state, 0).center();
    click_blank(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        p0,
    );
    // 点下一块
    let p2 = rect(&state, 2).center();
    click_blank(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        p2,
    );
    for _ in 0..3 {
        run_editor_frame(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
    }
    let tops_after: Vec<f32> = (0..3).map(|i| rect(&state, i).top()).collect();
    for (i, (a, b)) in tops_before.iter().zip(tops_after.iter()).enumerate() {
        assert!(
            (a - b).abs() <= 0.5,
            "点击切换后块{i}顶位置不应跳动: before={a} after={b}"
        );
    }
    let gap_after = rect(&state, 2).top() - rect(&state, 0).bottom();
    assert!(
        (gap_after - gap).abs() <= 0.5,
        "点击切换后段间距不应变化: {gap} -> {gap_after}"
    );
}
