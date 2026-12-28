use super::*;

/// 渲染一个独立代码块（最简 `RenderEnv`，无折叠 / 无换行），返回输出 shapes 与该帧 actions。
pub(super) fn render_simple_code_block_frame(
    ctx: &egui::Context,
    block: &Block,
    events: Vec<egui::Event>,
    actions: &mut Vec<Action>,
) -> Vec<egui::epaint::ClippedShape> {
    let theme = Theme::get(ThemeKind::Light);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0));
    let mut images = ImageCache::new();
    let outline: Vec<OutlineItem> = Vec::new();
    let folded: HashSet<usize> = HashSet::new();
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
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
                    max_width: 700.0,
                    cross_sel: None,
                    folded: &folded,
                    group_tab: 0,
                    code_wrap: false,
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

/// 渲染一个代码块（含右上角复制按钮），确认控件树可正常构建、
/// 且未点击时不会产生任何 action（避免误触发复制）。
#[test]
fn code_block_renders_with_copy_button() {
    let theme = Theme::get(ThemeKind::Light);
    let mut images = ImageCache::new();
    let outline: Vec<OutlineItem> = Vec::new();
    let block = Block::Code {
        lang: "rust".to_string(),
        code: "fn main() {}".to_string(),
        source: "```rust\nfn main() {}\n```".to_string().into(),
        quote: 0,
    };
    egui::__run_test_ui(|ui| {
        let ctx = ui.ctx().clone();
        let mut actions: Vec<Action> = Vec::new();
        let folded: HashSet<usize> = HashSet::new();
        let mut env = RenderEnv {
            theme: &theme,
            ctx: &ctx,
            images: &mut images,
            base_dir: None,
            outline: &outline,
            actions: &mut actions,
            max_width: 800.0,
            cross_sel: None,
            folded: &folded,
            group_tab: 0,
            code_wrap: false,
            quote_first: true,
            quote_last: true,
        };
        let _ = render_block(ui, 0, &block, &mut env, false);
        assert!(actions.is_empty(), "未点击时不应产生 action");
    });
}

#[test]
fn architecture_block_renders_from_fence() {
    let theme = Theme::get(ThemeKind::Light);
    let mut images = ImageCache::new();
    let outline: Vec<OutlineItem> = Vec::new();
    let code = markd_ui_architecture::ArchitectureGraph::sample().to_source();
    let block = Block::Diagram {
        kind: crate::ast::DiagramKind::Architecture,
        code: code.clone(),
        source: format!("```architecture\n{code}\n```").into(),
    };
    egui::__run_test_ui(|ui| {
        let ctx = ui.ctx().clone();
        let mut actions: Vec<Action> = Vec::new();
        let folded: HashSet<usize> = HashSet::new();
        let mut env = RenderEnv {
            theme: &theme,
            ctx: &ctx,
            images: &mut images,
            base_dir: None,
            outline: &outline,
            actions: &mut actions,
            max_width: 800.0,
            cross_sel: None,
            folded: &folded,
            group_tab: 0,
            code_wrap: false,
            quote_first: true,
            quote_last: true,
        };
        let _ = render_block(ui, 0, &block, &mut env, false);
        assert!(actions.is_empty(), "未点击时不应产生 action");
    });
}

/// 折叠态的代码块不渲染代码，只留一行提示，整体高度应明显矮于展开态。
#[test]
fn folded_code_block_renders_collapsed() {
    let theme = Theme::get(ThemeKind::Light);
    let outline: Vec<OutlineItem> = Vec::new();
    let block = Block::Code {
        lang: "rust".to_string(),
        code: "fn main() {}\nfn foo() {}\nfn bar() {}\nfn baz() {}".to_string(),
        source: "```rust\nfn main() {}\nfn foo() {}\nfn bar() {}\nfn baz() {}\n```"
            .to_string()
            .into(),
        quote: 0,
    };
    // 展开/折叠各用独立 ctx：折叠动画跨帧，共享 ctx 会让「折叠态」仍处于
    // 动画起点（openness≈1），看起来像没折叠。
    let render_height = |folded: bool| -> f32 {
        let ctx = egui::Context::default();
        let mut images = ImageCache::new();
        let mut actions: Vec<Action> = Vec::new();
        let set: HashSet<usize> = if folded {
            [0].into_iter().collect()
        } else {
            HashSet::new()
        };
        let mut height = 0.0;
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
                    let c = ui.ctx().clone();
                    let mut env = RenderEnv {
                        theme: &theme,
                        ctx: &c,
                        images: &mut images,
                        base_dir: None,
                        outline: &outline,
                        actions: &mut actions,
                        max_width: 700.0,
                        cross_sel: None,
                        folded: &set,
                        group_tab: 0,
                        code_wrap: false,
                        quote_first: true,
                        quote_last: true,
                    };
                    height = render_block(ui, 0, &block, &mut env, false).rect.height();
                });
            },
        );
        out.textures_delta.clear();
        height
    };
    let expanded_h = render_height(false);
    assert!(expanded_h > 40.0, "展开态应占较大高度: {expanded_h}");
    let collapsed_h = render_height(true);
    assert!(
        collapsed_h < expanded_h,
        "折叠态应比展开态矮: expanded={expanded_h} collapsed={collapsed_h}"
    );
}

/// 独立代码块右上角悬浮操作盒默认隐藏；鼠标移入右上角热区后才浮现
/// 「复制 / 删除 / 折叠 / 设置」，真实点击「折叠」产生 FoldToggle。
#[test]
fn code_block_fold_button_clickable() {
    let ctx = egui::Context::default();
    let block = Block::Code {
        lang: "rust".to_string(),
        code: "fn main() {}".to_string(),
        source: "```rust\nfn main() {}\n```".to_string().into(),
        quote: 0,
    };
    let mut actions: Vec<Action> = Vec::new();
    let me = std::thread::current().id();
    crate::render::CODE_ACT_TRACE
        .lock()
        .unwrap()
        .retain(|e| e.2 != me);

    // 第一帧（鼠标不在热区）：操作盒隐藏，正文里不应该出现操作按钮文字。
    let shapes = render_simple_code_block_frame(&ctx, &block, vec![], &mut actions);
    let visible_labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        !visible_labels.iter().any(|t| t == "折叠"),
        "鼠标不在右上角时不应显示悬浮操作盒：{visible_labels:?}"
    );
    let act_rect = crate::render::CODE_ACT_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.2 == me)
        .map(|e| e.0)
        .expect("代码块应记录悬浮操作盒矩形");

    // 移入右上角热区并等淡入动画起来，再定位「折叠」按钮文本中心。
    let mut fold_pos = egui::Pos2::ZERO;
    let _ = render_simple_code_block_frame(
        &ctx,
        &block,
        vec![egui::Event::PointerMoved(act_rect.center())],
        &mut actions,
    );
    for _ in 0..3 {
        let shapes = render_simple_code_block_frame(&ctx, &block, vec![], &mut actions);
        for cs in &shapes {
            if let egui::Shape::Text(ts) = &cs.shape
                && ts.galley.text() == "折叠"
            {
                fold_pos = ts.pos + ts.galley.rect.center().to_vec2();
            }
        }
        if fold_pos != egui::Pos2::ZERO {
            break;
        }
    }
    assert!(
        fold_pos != egui::Pos2::ZERO,
        "悬浮操作盒应渲染出「折叠」按钮"
    );

    // 按下 + 松开：真实点击这个按钮。
    actions.clear();
    let _ = render_simple_code_block_frame(
        &ctx,
        &block,
        vec![egui::Event::PointerButton {
            pos: fold_pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        }],
        &mut actions,
    );
    let _ = render_simple_code_block_frame(
        &ctx,
        &block,
        vec![egui::Event::PointerButton {
            pos: fold_pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        }],
        &mut actions,
    );
    assert!(
        actions.iter().any(|a| matches!(a, Action::FoldToggle(0))),
        "点击「折叠」按钮应产生 FoldToggle: {actions:?}"
    );
}

/// 回归：点击 Mermaid 图表块的「折叠」按钮必须只折叠、不激活块。
/// 之前图表分支用整个盒子的 response 做块定位，点折叠按钮会连带着
/// `new_active` 把块切进编辑态、显示源码——表现为「点了没折叠反而显示源码」。
#[test]
fn diagram_fold_button_does_not_activate_block() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0));
    let block = Block::Diagram {
        kind: crate::ast::DiagramKind::Flow,
        code: "flowchart TD\n  A[开始] --> B[结束]".to_string(),
        source: "```mermaid\nflowchart TD\n  A[开始] --> B[结束]\n```"
            .to_string()
            .into(),
    };
    let outline: Vec<OutlineItem> = Vec::new();
    let folded: HashSet<usize> = HashSet::new();

    // 第一帧：定位「折叠」按钮。
    let mut images = ImageCache::new();
    let mut actions: Vec<Action> = Vec::new();
    let mut fold_pos = egui::Pos2::ZERO;
    {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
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
                        max_width: 700.0,
                        cross_sel: None,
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
        for cs in &out.shapes {
            if let egui::Shape::Text(ts) = &cs.shape
                && ts.galley.text() == "折叠"
            {
                fold_pos = ts.pos + ts.galley.rect.center().to_vec2();
            }
        }
        out.textures_delta.clear();
    }
    assert!(fold_pos != egui::Pos2::ZERO, "图表块应渲染出「折叠」按钮");

    // 按下 + 松开：真实点击，记录块响应是否被「误点」。
    actions.clear();
    let mut block_clicked = false;
    {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![
                    egui::Event::PointerMoved(fold_pos),
                    egui::Event::PointerButton {
                        pos: fold_pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::default(),
                    },
                ],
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
                        max_width: 700.0,
                        cross_sel: None,
                        folded: &folded,
                        group_tab: 0,
                        code_wrap: false,
                        quote_first: true,
                        quote_last: true,
                    };
                    let resp = render_block(ui, 0, &block, &mut env, false);
                    block_clicked = resp.clicked();
                });
            },
        );
        out.textures_delta.clear();
    }
    {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![egui::Event::PointerButton {
                    pos: fold_pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::default(),
                }],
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
                        max_width: 700.0,
                        cross_sel: None,
                        folded: &folded,
                        group_tab: 0,
                        code_wrap: false,
                        quote_first: true,
                        quote_last: true,
                    };
                    let resp = render_block(ui, 0, &block, &mut env, false);
                    block_clicked = resp.clicked();
                });
            },
        );
        out.textures_delta.clear();
    }
    assert!(
        actions.iter().any(|a| matches!(a, Action::FoldToggle(0))),
        "点击「折叠」应产生 FoldToggle: {actions:?}"
    );
    assert!(
        !block_clicked,
        "点击「折叠」按钮不应激活图表块（否则会进入编辑态显示源码）"
    );
}

/// 回归：点击 Mermaid 图表块的「删除」按钮必须产生 AskDeleteBlock
/// （app 层据此弹确认窗），且不误激活块。行为与代码块删除按钮一致。
#[test]
fn diagram_delete_button_requests_confirm() {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0));
    let block = Block::Diagram {
        kind: crate::ast::DiagramKind::Flow,
        code: "flowchart TD\n  A[开始] --> B[结束]".to_string(),
        source: "```mermaid\nflowchart TD\n  A[开始] --> B[结束]\n```"
            .to_string()
            .into(),
    };
    let outline: Vec<OutlineItem> = Vec::new();
    let folded: HashSet<usize> = HashSet::new();

    // 第一帧：定位「删除」按钮。
    let mut images = ImageCache::new();
    let mut actions: Vec<Action> = Vec::new();
    let mut delete_pos = egui::Pos2::ZERO;
    {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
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
                        max_width: 700.0,
                        cross_sel: None,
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
        for cs in &out.shapes {
            if let egui::Shape::Text(ts) = &cs.shape
                && ts.galley.text() == "删除"
            {
                delete_pos = ts.pos + ts.galley.rect.center().to_vec2();
            }
        }
        out.textures_delta.clear();
    }
    assert!(delete_pos != egui::Pos2::ZERO, "图表块应渲染出「删除」按钮");

    // 按下 + 松开：真实点击。
    actions.clear();
    let mut block_clicked = false;
    for pressed in [true, false] {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![egui::Event::PointerButton {
                    pos: delete_pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::default(),
                }],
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
                        max_width: 700.0,
                        cross_sel: None,
                        folded: &folded,
                        group_tab: 0,
                        code_wrap: false,
                        quote_first: true,
                        quote_last: true,
                    };
                    let resp = render_block(ui, 0, &block, &mut env, false);
                    block_clicked |= resp.clicked();
                });
            },
        );
        out.textures_delta.clear();
    }
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, Action::AskDeleteBlock(0))),
        "点击「删除」应产生 AskDeleteBlock 交给 app 层弹确认窗: {actions:?}"
    );
    assert!(!block_clicked, "点击「删除」按钮不应激活图表块");
}

/// 渲染一帧代码面板，回传该帧所有文字、文字中心位置与该 galley 的着色分段数。
/// `pointer` 喂鼠标位置；`click` 喂按下 / 松开（Some(true) / Some(false)）。
fn panel_frame(
    ctx: &egui::Context,
    block: &Block,
    images: &mut ImageCache,
    actions: &mut Vec<Action>,
    pointer: Option<egui::Pos2>,
    click: Option<bool>,
) -> Vec<(String, egui::Pos2, usize)> {
    let theme = Theme::get(ThemeKind::Light);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0));
    let outline: Vec<OutlineItem> = Vec::new();
    let folded: HashSet<usize> = HashSet::new();
    let mut events = Vec::new();
    if let Some(p) = pointer {
        events.push(egui::Event::PointerMoved(p));
    }
    if let (Some(pressed), Some(p)) = (click, pointer) {
        events.push(egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        },
        |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let mut env = RenderEnv {
                    theme: &theme,
                    ctx,
                    images,
                    base_dir: None,
                    outline: &outline,
                    actions,
                    max_width: 700.0,
                    cross_sel: None,
                    folded: &folded,
                    group_tab: 0,
                    code_wrap: false,
                    quote_first: true,
                    quote_last: true,
                };
                let _ = render_block(ui, 0, block, &mut env, false);
            });
        },
    );
    out.textures_delta.clear();
    out.shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(ts) => Some((
                ts.galley.text().to_string(),
                ts.pos + ts.galley.rect.center().to_vec2(),
                ts.galley.job.sections.len(),
            )),
            _ => None,
        })
        .collect()
}

fn names(items: &[(String, egui::Pos2, usize)]) -> Vec<&str> {
    items.iter().map(|(t, _, _)| t.as_str()).collect()
}

/// 脚注定义块应是主题色卡片 + 圆角序号徽标，不再把 `[^1]` 源码当文字画出来。
#[test]
fn footnote_renders_theme_card_with_badge_not_raw_markup() {
    let blocks = crate::ast::parse("[^1]: 脚注内容");
    let block = blocks
        .iter()
        .find(|b| matches!(b, Block::Footnote { .. }))
        .expect("应解析出脚注块");
    let (texts, rects) = render_texts_and_rects(block);
    assert!(
        !texts.iter().any(|t| t.contains("[^")),
        "脚注不应再显示 Markdown 源码标记：{texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.trim() == "1"),
        "应显示序号徽标 1：{texts:?}"
    );
    assert!(
        texts.iter().any(|t| t == "脚注内容"),
        "应显示脚注正文：{texts:?}"
    );
    let theme = Theme::get(ThemeKind::Light);
    let accent = theme.accent;
    let tinted =
        |a: u8| egui::Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), a);
    assert!(
        rects.iter().any(|(c, _)| *c == tinted(12)),
        "应画出很淡的 accent 底色卡片：{rects:?}"
    );
    assert!(
        rects
            .iter()
            .any(|(c, r)| *c == tinted(28) && (r.width() - 24.0).abs() < 0.5),
        "应有 24px 的圆角序号徽标：{rects:?}"
    );
    assert!(
        rects
            .iter()
            .any(|(c, r)| *c == tinted(12) && r.width() > 600.0),
        "脚注卡片应占满可用宽度：{rects:?}"
    );
}

/// 渲染一帧，回传所有文字与所有有底色的矩形（含矩形填充色与屏幕矩形）。
/// 用来验证 Front Matter 面板占满整行、内层输入槽确实画了出来。
fn render_texts_and_rects(block: &Block) -> (Vec<String>, Vec<(egui::Color32, egui::Rect)>) {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let mut images = ImageCache::new();
    let mut actions: Vec<Action> = Vec::new();
    let outline: Vec<OutlineItem> = Vec::new();
    let folded: HashSet<usize> = HashSet::new();
    let out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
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
                    max_width: 700.0,
                    cross_sel: None,
                    folded: &folded,
                    group_tab: 0,
                    code_wrap: false,
                    quote_first: true,
                    quote_last: true,
                };
                let _ = render_block(ui, 0, block, &mut env, false);
            });
        },
    );
    let mut out = out;
    out.textures_delta.clear();
    let texts = out
        .shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(ts) => Some(ts.galley.text().to_string()),
            _ => None,
        })
        .collect();
    let rects = out
        .shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r) if r.fill != egui::Color32::TRANSPARENT => Some((r.fill, r.rect)),
            _ => None,
        })
        .collect();
    (texts, rects)
}

/// 浅色主题的盒子背景：功能区 #F2F2F4（code_header）、编辑区 #FBFCFF（code_bg）。
/// 代码块与 Front Matter 共用这两个字段，改色必须在这里同步断言，不能各写各的。
/// 代码块 / 代码组的盒子统一使用 #F6F7FF（深色 #0D1427），外壳与内卡同色。
#[test]
fn light_code_box_colors_match_the_specified_hex() {
    let theme = Theme::get(ThemeKind::Light);
    assert_eq!(
        theme.code_header,
        egui::Color32::from_rgb(242, 242, 244),
        "功能区应为 #F2F2F4"
    );
    assert_eq!(
        theme.code_bg,
        egui::Color32::from_rgb(251, 252, 255),
        "编辑区应为 #FBFCFF"
    );
    // 代码块 / 代码组盒子统一为浅色 #F6F7FF，外壳与内卡同色、不再做竖向渐变。
    assert_eq!(
        theme.code_bg_top,
        egui::Color32::from_rgb(246, 247, 255),
        "浅色代码块统一底色应为 #F6F7FF"
    );
    assert_eq!(
        theme.code_bg_bottom,
        egui::Color32::from_rgb(246, 247, 255),
        "浅色代码块下端应与上端同为 #F6F7FF"
    );
    let dark = Theme::get(ThemeKind::Dark);
    assert_eq!(dark.code_bg_top, egui::Color32::from_rgb(13, 20, 39));
    assert_eq!(dark.code_bg_bottom, egui::Color32::from_rgb(13, 20, 39));
    // 外壳用统一底色 code_bg_top 铺底并托住圆角抗锯齿；默认不再叠渐变网格。
    let run_shell = |theme: &Theme, scale: f32| -> egui::FullOutput {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(360.0, 240.0),
                )),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    crate::render::frames::code_panel_shell(
                        ui,
                        theme,
                        ui.make_persistent_id("t_code_shell"),
                        scale,
                        |ui| {
                            ui.label("code");
                        },
                    );
                });
            },
        );
        out.textures_delta.clear();
        out
    };
    let has_rect_fill = |out: &egui::FullOutput, fill: egui::Color32| {
        out.shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Rect(r) if r.fill == fill))
    };
    let has_gradient = |out: &egui::FullOutput| {
        out.shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Mesh(_)))
    };
    let has_shadow = |out: &egui::FullOutput| {
        out.shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Rect(r) if r.blur_width > 0.0))
    };
    let out = run_shell(&theme, 1.0);
    assert!(
        has_rect_fill(&out, theme.code_bg_top),
        "外壳应使用 #F6F7FF 统一底色"
    );
    assert!(!has_gradient(&out), "默认统一底色下不应再绘制渐变网格");
    assert!(has_shadow(&out), "默认阴影倍率 1.0 下应绘制底部阴影");
    // 自定义纯色：两端点=所选纯色，渐变网格退化为纯色底。
    let over = markd_core::theme::ColorOverrides {
        code_bg: Some([245, 243, 255]),
        ..Default::default()
    };
    let custom = Theme::get_with_overrides(ThemeKind::Light, &over);
    assert_eq!(custom.code_bg_top, egui::Color32::from_rgb(245, 243, 255));
    assert_eq!(
        custom.code_bg_bottom,
        egui::Color32::from_rgb(245, 243, 255)
    );
    let out2 = run_shell(&custom, 1.0);
    assert!(!has_gradient(&out2), "覆盖纯色后不再叠渐变网格");
    assert!(
        has_rect_fill(&out2, egui::Color32::from_rgb(245, 243, 255)),
        "覆盖后外壳底色同步为用户所选颜色"
    );
    // 阴影大小 0% 时完全不画阴影。
    let out3 = run_shell(&theme, 0.0);
    assert!(!has_shadow(&out3), "阴影倍率 0 时不应绘制任何阴影");
    assert!(!has_gradient(&out3), "关闭阴影不影响统一底色");
    assert!(
        has_rect_fill(&out3, theme.code_bg_top),
        "关闭阴影后仍应保留统一背景底色"
    );
}

/// YAML Front Matter 现在和普通代码块一样：功能栏（固定 yaml 标签 + 折叠 / 删除 /
/// 复制）+ 分隔线 + 代码区。空 yaml 不再画输入框占位文字（与空代码块一致）。
#[test]
fn front_matter_renders_like_a_code_block() {
    let fm = Block::FrontMatter {
        yaml: String::new(),
        source: "---\n---".to_string().into(),
    };
    let (texts, _) = render_texts_and_rects(&fm);
    assert!(
        texts.iter().any(|t| t == "文档元数据"),
        "Front Matter 应渲染为元数据卡片：{texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t == "YAML FRONT MATTER"),
        "卡片只显示中文，不再露出英文副标：{texts:?}"
    );
    assert!(!texts.iter().any(|t| t == "yaml"), "不再画旧代码块功能栏");
    assert!(!texts.iter().any(|t| t == "input YAML Front Matter."));
}

fn has(items: &[(String, egui::Pos2, usize)], text: &str) -> bool {
    items.iter().any(|(t, _, _)| t == text)
}

/// 元数据卡片右上角四个工具按钮（编辑 / 复制 / 折叠 / 移除）都应是无文字的
/// 纯图标按钮，并各自占一个 26×26 的等大圆角盒子。
#[test]
fn front_matter_header_tools_are_four_equal_icon_boxes() {
    let fm = Block::FrontMatter {
        yaml: "title: 标题".to_string(),
        source: "---\ntitle: 标题\n---".to_string().into(),
    };
    let (texts, rects) = render_texts_and_rects(&fm);
    assert!(
        !texts.iter().any(|t| t == "编辑"),
        "右上角编辑按钮只保留图标，不应再有「编辑」文字：{texts:?}"
    );
    let btn = crate::render::YFM_TOOL_BTN;
    let boxes: Vec<_> = rects
        .iter()
        .filter(|(_, r)| (r.width() - btn).abs() < 0.1 && (r.height() - btn).abs() < 0.1)
        .collect();
    assert_eq!(boxes.len(), 4, "应有四个等大工具盒子：{boxes:?}");
    let first = boxes[0].0;
    assert!(
        boxes.iter().all(|(fill, _)| *fill == first),
        "四个工具盒子的静止态样式应一致：{boxes:?}"
    );
}

/// YAML Front Matter 的面板与普通代码块一样：静止态就有完整的 yaml 功能栏
/// （标签 + 折叠 / 删除 / 复制），不再用 hover 悬浮条；点功能栏只触发对应 action，
/// 不会顺手把光标/选区按字符锚进 yaml。
/// 元数据弹窗右侧预览卡：窄栏里的长标题必须换行，且各行按正常行距排开，
/// 不能像以前那样把行高压成 1.38pt 导致所有行叠在同一位置。
#[test]
fn front_matter_preview_wraps_long_title_without_overlapping_rows() {
    let theme = Theme::get(ThemeKind::Light);
    let st = crate::yfm::parse_yaml(
        "title: \"Postgres.app 在 macOS 上的下载、安装与配置完整指南 5\"\ndraft: false",
    );
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(360.0, 500.0),
            )),
            ..Default::default()
        },
        |root| {
            egui::CentralPanel::default().show(root, |ui| {
                ui.set_width(300.0);
                yfm_preview_card(ui, &theme, &st);
            });
        },
    );
    out.textures_delta.clear();
    let title = out
        .shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with("Postgres.app") => Some(t),
            _ => None,
        })
        .expect("预览卡应绘制完整标题");
    assert!(
        title.galley.rows.len() >= 2,
        "窄预览卡里的长标题应自动换行，实际 {} 行",
        title.galley.rows.len()
    );
    for pair in title.galley.rows.windows(2) {
        let dy = pair[1].pos.y - pair[0].pos.y;
        assert!(
            dy >= 18.0,
            "14.5pt 标题在 1.38 倍行距下每行应至少相隔 18pt，实际 {dy}"
        );
    }
}

#[test]
fn front_matter_has_constant_header_like_code_block() {
    let ctx = egui::Context::default();
    let fm = Block::FrontMatter {
        yaml: "title: 标题\ntags: [a, b]".to_string(),
        source: "---\ntitle: 标题\ntags: [a, b]\n---".to_string().into(),
    };
    let mut images = ImageCache::new();
    let mut actions: Vec<Action> = Vec::new();
    let rest = panel_frame(&ctx, &fm, &mut images, &mut actions, None, None);
    for want in ["文档元数据", "标题", "# a", "# b"] {
        assert!(
            has(&rest, want),
            "元数据卡片缺 `{want}`：{:?}",
            names(&rest)
        );
    }
    assert!(
        !has(&rest, "编辑"),
        "右上角编辑按钮只保留图标，不再显示「编辑」文字：{:?}",
        names(&rest)
    );
    assert!(
        actions.is_empty(),
        "没点任何东西时不该产生 action：{actions:?}"
    );
    // 点「编辑」应发出 OpenYfmModal，而不是旧代码区的光标/选区动作。
    // 编辑按钮现在只有铅笔图标，按卡片头部右侧的等大按钮盒子几何定位：
    // CentralPanel 默认内边距 8 → 900 宽屏幕下卡片右缘 892，
    // 四个 26px 按钮 + 4px 间距，编辑是右起第 4 个（索引 3）。
    let title_y = rest
        .iter()
        .find(|(t, _, _)| t == "文档元数据")
        .map(|(_, p, _)| p.y)
        .expect("没有元数据标题");
    let edit = egui::pos2(892.0 - 12.0 - (26.0 + 4.0) * 3.0 - 13.0, title_y);
    actions.clear();
    for pressed in [true, false] {
        let _ = panel_frame(
            &ctx,
            &fm,
            &mut images,
            &mut actions,
            Some(edit),
            Some(pressed),
        );
    }
    assert!(
        actions.iter().any(|a| matches!(a, Action::OpenYfmModal)),
        "点编辑应打开元数据弹窗：{actions:?}"
    );
}

/// 段落 / 标题套用用户样式时不能覆盖行内代码的等宽字族：
/// 否则 `is_inline_code_section` 判定失败，圆角代码片底色消失，只剩洋红文字。
#[test]
fn inline_code_keeps_chip_background_in_paragraph_and_heading() {
    let ctx = egui::Context::default();
    let theme = Theme::get(ThemeKind::Light);
    for src in [
        "Pandoc 的基本命令语法非常直观：`pandoc 输入文件 -o 输出文件`",
        "## 用法 `pandoc -o out.pdf` 示例",
    ] {
        let blocks = crate::ast::parse(src);
        let mut actions = Vec::new();
        let shapes = render_simple_code_block_frame(&ctx, &blocks[0], vec![], &mut actions);
        fn flatten(shapes: &[egui::Shape], out: &mut Vec<egui::Shape>) {
            for s in shapes {
                match s {
                    egui::Shape::Vec(v) => flatten(v, out),
                    other => out.push(other.clone()),
                }
            }
        }
        let flat: Vec<egui::Shape> = shapes
            .iter()
            .flat_map(|cs| vec![cs.shape.clone()])
            .collect();
        let mut all = Vec::new();
        flatten(&flat, &mut all);
        let chip = all.iter().find_map(|s| match s {
            egui::Shape::Rect(r) if r.fill == theme.inline_code_bg() => Some(r.rect),
            _ => None,
        });
        assert!(
            chip.is_some_and(|r| r.width() > 20.0 && r.height() > 8.0),
            "「{src}」应画出圆角行内代码底色：{all:?}"
        );
    }
}
