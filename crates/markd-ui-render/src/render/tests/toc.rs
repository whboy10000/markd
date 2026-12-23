use super::*;

fn sample_outline() -> Vec<OutlineItem> {
    vec![
        OutlineItem {
            level: 1,
            title: "第一章".to_string(),
            block: 1,
        },
        OutlineItem {
            level: 2,
            title: "二级小节".to_string(),
            block: 2,
        },
        OutlineItem {
            level: 3,
            title: "不该出现的三级标题".to_string(),
            block: 3,
        },
    ]
}

/// 渲染一帧目录；`events` 用于注入悬停/点击。返回动作、输出形状与卡片矩形。
fn toc_frame(
    ctx: &egui::Context,
    outline: &[OutlineItem],
    time: f64,
    events: Vec<egui::Event>,
) -> (
    Vec<Action>,
    Vec<egui::epaint::ClippedShape>,
    egui::Rect,
    bool,
) {
    let theme = Theme::get(ThemeKind::Light);
    let block = Block::Toc {
        source: "[TOC]".to_string().into(),
    };
    let mut images = ImageCache::new();
    let mut actions: Vec<Action> = Vec::new();
    let folded: HashSet<usize> = HashSet::new();
    let mut card = egui::Rect::NOTHING;
    let mut clicked = false;
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(860.0, 500.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        },
        |root| {
            egui::CentralPanel::default().show(root, |ui| {
                ui.set_width(800.0);
                let c = ui.ctx().clone();
                let mut env = RenderEnv {
                    theme: &theme,
                    ctx: &c,
                    images: &mut images,
                    base_dir: None,
                    outline,
                    actions: &mut actions,
                    max_width: 800.0,
                    cross_sel: None,
                    folded: &folded,
                    group_tab: 0,
                    code_wrap: false,
                    quote_first: true,
                    quote_last: true,
                };
                let r = render_block(ui, 0, &block, &mut env, false);
                card = r.rect;
                clicked = r.clicked();
            });
        },
    );
    out.textures_delta.clear();
    (actions, out.shapes, card, clicked)
}

fn text_shape<'a>(
    shapes: &'a [egui::epaint::ClippedShape],
    want: &str,
) -> Option<&'a egui::epaint::TextShape> {
    shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text() == want => Some(t),
        _ => None,
    })
}

/// 目录卡片必须套用参考页 `.md-toc` 样式，并且只显示一级、二级标题。
#[test]
fn toc_matches_reference_style_and_limits_to_two_levels() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let outline = sample_outline();
    let (actions, shapes, card, _) = toc_frame(&ctx, &outline, 0.0, vec![]);
    assert!(actions.is_empty(), "未点击不应产生动作: {actions:?}");

    // 全宽卡片、14px 圆角、table-head 底色、1px 边框。
    assert!(card.width() > 700.0, "目录卡片应铺满正文宽度: {card:?}");
    let panel = shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Rect(r) if r.fill == theme.table_head && r.corner_radius.nw == 16 => Some(r),
        _ => None,
    });
    let panel = panel.expect("目录应绘制圆角 16 的 table-head 卡片");
    assert_eq!(panel.fill, theme.table_head);
    assert_eq!(panel.stroke.color, theme.border);
    assert_eq!(panel.stroke.width, 1.0);

    // 标题与 1–2 级条目都在，三级标题被过滤掉。
    let title = text_shape(&shapes, "目录").expect("应绘制「目录」标题");
    assert!(
        (title.galley.size().y - 28.0).abs() <= 0.5,
        "目录标题行高应保持紧凑，实际 {}",
        title.galley.size().y
    );
    let lv1 = text_shape(&shapes, "第一章").expect("应显示一级标题");
    let lv2 = text_shape(&shapes, "二级小节").expect("应显示二级标题");
    assert!(
        text_shape(&shapes, "不该出现的三级标题").is_none(),
        "目录只显示一级、二级标题"
    );
    assert!(
        lv2.pos.x - lv1.pos.x >= 15.9 && lv2.pos.x - lv1.pos.x <= 18.1,
        "二级标题应比一级缩进约 17px，实际 {}",
        lv2.pos.x - lv1.pos.x
    );
    assert!(lv1.galley.size().y > 19.0, "一级条目行高不应过扁");
}

/// 点击整条目录行（包括文字右侧留白）都跳到对应标题；悬停颜色平滑过渡到主题色。
#[test]
fn toc_rows_click_jump_and_hover_animates_to_accent() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let outline = sample_outline();

    let (_, shapes, card, _) = toc_frame(&ctx, &outline, 0.0, vec![]);
    let lv2 = text_shape(&shapes, "二级小节").expect("二级标题应存在");
    let row_y = lv2.pos.y + lv2.galley.size().y * 0.5 + 3.0;
    // 取行最右侧空白：验证 `.md-toc a{display:block}` 的整行命中。
    let far_right = egui::pos2(card.right() - 90.0, row_y);

    let press = |pos: egui::Pos2, down: bool| -> Vec<egui::Event> {
        let mut events = Vec::new();
        if down {
            events.push(egui::Event::PointerMoved(pos));
        }
        events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: down,
            modifiers: egui::Modifiers::default(),
        });
        events
    };

    // 先悬停并跨过 0.15s 过渡，条目颜色应变成主题 accent。
    toc_frame(
        &ctx,
        &outline,
        1.0,
        vec![egui::Event::PointerMoved(far_right)],
    );
    let (_, hovered_shapes, _, _) = toc_frame(&ctx, &outline, 1.2, vec![]);
    let hovered = text_shape(&hovered_shapes, "二级小节").expect("悬停帧应保留二级标题");
    let base = theme.quote;
    let color = hovered.override_text_color.unwrap_or(base);
    assert_ne!(color, base, "悬停 0.2s 后目录条目颜色应发生变化");
    assert_eq!(color, theme.accent, "悬停过渡结束应到达主题 accent");

    // 按下 + 松开触发 Jump(对应块)。
    toc_frame(&ctx, &outline, 1.3, press(far_right, true));
    let (actions, _, _, clicked) = toc_frame(&ctx, &outline, 1.4, press(far_right, false));
    assert!(
        actions.iter().any(|a| matches!(a, Action::Jump(2))),
        "点击二级标题行应跳到 block=2: {actions:?}"
    );
    assert!(
        !clicked,
        "目录是 contenteditable=false：点击条目只跳转，不应激活目录块进入源码编辑"
    );
}

/// 三级标题默认折叠；点击父级右侧箭头后展开，且展开点击不触发跳转。
#[test]
fn toc_third_level_is_collapsible_from_parent_chevron() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let outline = sample_outline();
    let (_, shapes, card, _) = toc_frame(&ctx, &outline, 0.0, vec![]);
    assert!(
        text_shape(&shapes, "不该出现的三级标题").is_none(),
        "三级标题默认应折叠"
    );
    let lv2 = text_shape(&shapes, "二级小节").expect("二级标题应存在");
    let row_y = lv2.pos.y + lv2.galley.size().y * 0.5 + 3.0;
    // 父级行最右侧是折叠箭头。
    let chevron = egui::pos2(card.right() - 39.0, row_y);
    let press = |pos: egui::Pos2, down: bool| -> Vec<egui::Event> {
        let mut events = vec![egui::Event::PointerMoved(pos)];
        events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: down,
            modifiers: egui::Modifiers::default(),
        });
        events
    };
    toc_frame(&ctx, &outline, 0.2, press(chevron, true));
    let (actions, _, _, _) = toc_frame(&ctx, &outline, 0.3, press(chevron, false));
    assert!(actions.is_empty(), "点击折叠箭头不应跳转: {actions:?}");
    // 跨过展开动画时长后，三级标题应出现。
    let (_, expanded, _, _) = toc_frame(&ctx, &outline, 0.7, vec![]);
    assert!(
        text_shape(&expanded, "不该出现的三级标题").is_some(),
        "展开后应显示三级标题"
    );
    // 再次点击箭头收起。
    let row_y2 = {
        let lv2b = text_shape(&expanded, "二级小节").expect("二级标题仍存在");
        lv2b.pos.y + lv2b.galley.size().y * 0.5 + 3.0
    };
    let chevron2 = egui::pos2(card.right() - 39.0, row_y2);
    toc_frame(&ctx, &outline, 0.8, press(chevron2, true));
    toc_frame(&ctx, &outline, 0.9, press(chevron2, false));
    let (_, collapsed, _, _) = toc_frame(&ctx, &outline, 1.3, vec![]);
    assert!(
        text_shape(&collapsed, "不该出现的三级标题").is_none(),
        "再次点击应折叠三级标题"
    );
}
