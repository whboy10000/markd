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

/// 代码块功能栏要有自动换行按钮：未激活时点它发 `ToggleCodeWrap`，激活态带强调色底。
#[test]
fn code_block_wrap_button_toggles_and_shows_active_state() {
    let block = long_code_block();
    let empty = HashSet::new();

    // 1) 未激活：按钮存在、trace 记录 active = false；空闲时没有高亮底。
    clear_wrap_trace();
    let ctx = egui::Context::default();
    let mut actions = Vec::new();
    let shapes = render_frame(&ctx, &block, false, &empty, vec![], &mut actions);
    let trace = take_wrap_trace();
    assert_eq!(trace.len(), 1, "代码块功能栏应画出一个换行按钮");
    let (rect, active, clicked) = trace[0];
    assert!(!active, "配置关闭时按钮应为未激活态");
    assert!(!clicked);
    assert!(
        rect.width() > 10.0 && rect.height() > 10.0,
        "按钮应有可点面积"
    );
    assert!(actions.is_empty(), "未点击换行按钮时不应产生 action");
    let has_highlight = |shapes: &[egui::epaint::ClippedShape]| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Rect(r) => {
                (r.rect.center() - rect.center()).length() < 1.5
                    && (r.rect.width() - rect.width()).abs() < 1.5
                    && (r.fill != Color32::TRANSPARENT || r.stroke.width > 0.0)
            }
            _ => false,
        })
    };
    assert!(
        !has_highlight(&shapes),
        "未激活且未悬停的换行按钮不应有高亮底"
    );

    // 2) 真实点击（按下 + 松开）产生 ToggleCodeWrap。
    let p = rect.center();
    render_frame(
        &ctx,
        &block,
        false,
        &empty,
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
    render_frame(
        &ctx,
        &block,
        false,
        &empty,
        vec![egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        }],
        &mut actions,
    );
    let _ = take_wrap_trace();
    // 再次落一帧让 hover 状态退出，避免影响后续断言。
    let _ = render_frame(&ctx, &block, false, &empty, vec![], &mut actions);
    assert!(
        actions.iter().any(|a| matches!(a, Action::ToggleCodeWrap)),
        "点击换行按钮应发出 ToggleCodeWrap：{actions:?}"
    );

    // 3) 激活态：trace active = true，且有描边/浅底高亮。
    clear_wrap_trace();
    let ctx_on = egui::Context::default();
    let mut actions_on = Vec::new();
    let shapes_on = render_frame(&ctx_on, &block, true, &empty, vec![], &mut actions_on);
    let trace_on = take_wrap_trace();
    assert_eq!(trace_on.len(), 1);
    let (rect_on, active_on, _) = trace_on[0];
    assert!(active_on, "配置开启时按钮应为激活态");
    assert!(has_highlight(&shapes_on), "激活态应有可见的底色/描边");
    assert!(
        (rect_on.width() - rect.width()).abs() < 0.01,
        "切换激活态不应改变按钮尺寸"
    );
}

/// 折叠态只剩「展开」按钮，删除 / 复制 / 自动换行都应收起。
#[test]
fn folded_code_block_hides_wrap_button() {
    let block = long_code_block();
    let folded: HashSet<usize> = [0].into_iter().collect();
    clear_wrap_trace();
    let ctx = egui::Context::default();
    let mut actions = Vec::new();
    let _ = render_frame(&ctx, &block, false, &folded, vec![], &mut actions);
    let trace = take_wrap_trace();
    assert!(trace.is_empty(), "折叠态不应画出自动换行按钮：{trace:?}");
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
    }
}

/// 代码组同样带换行按钮（与语言下拉并存），点击发出 `ToggleCodeWrap`；
/// 开关同时决定长代码的折行 / 单行。
#[test]
fn code_group_wrap_button_and_layout_follow_preference() {
    let block = long_code_group();
    let empty = HashSet::new();
    let mut actions = Vec::new();
    clear_wrap_trace();
    let ctx = egui::Context::default();
    let shapes = render_frame(&ctx, &block, false, &empty, vec![], &mut actions);
    let trace = take_wrap_trace();
    assert_eq!(trace.len(), 1, "代码组功能栏应画出一个换行按钮");
    let (rect, active, _) = trace[0];
    assert!(!active);
    // 语言下拉（组合框）仍与换行按钮并存。
    let has_lang = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Text(t) => t.galley.text() == "java",
        _ => false,
    });
    assert!(has_lang, "代码组应仍显示当前标签的语言");
    let plain = code_galley(&shapes, "LONG_GROUP_MARKER");
    assert_eq!(
        text_rows(&plain),
        1,
        "关闭换行时组内长行保持单行（实际 {} 个文字行）",
        text_rows(&plain)
    );
    assert!(plain.rect.width() > 320.0);

    // 点击发出 ToggleCodeWrap。
    let p = rect.center();
    render_frame(
        &ctx,
        &block,
        false,
        &empty,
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
    render_frame(
        &ctx,
        &block,
        false,
        &empty,
        vec![egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        }],
        &mut actions,
    );
    let _ = take_wrap_trace();
    assert!(
        actions.iter().any(|a| matches!(a, Action::ToggleCodeWrap)),
        "代码组换行按钮应发出 ToggleCodeWrap：{actions:?}"
    );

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
