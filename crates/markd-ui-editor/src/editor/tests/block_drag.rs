//! 块（Block）模型拖拽回归：悬浮手柄 / 提示气泡 / 拖动重排 / 单击复制块引用。

use super::*;

const W: f32 = 800.0;
const H: f32 = 900.0;

fn run(
    ctx: &egui::Context,
    doc: &mut Document,
    state: &mut EditorState,
    theme: &Theme,
    images: &mut ImageCache,
    actions: &mut Vec<crate::render::Action>,
    events: Vec<egui::Event>,
) -> String {
    run_at(ctx, doc, state, theme, images, actions, 0.0, events)
}

#[allow(clippy::too_many_arguments)]
fn run_at(
    ctx: &egui::Context,
    doc: &mut Document,
    state: &mut EditorState,
    theme: &Theme,
    images: &mut ImageCache,
    actions: &mut Vec<crate::render::Action>,
    x_off: f32,
    events: Vec<egui::Event>,
) -> String {
    run_inner(ctx, doc, state, theme, images, actions, x_off, None, events)
}

/// 指定时钟的帧驱动：用于验证导轨跨块滑动 / 淡入淡出的补间。
#[allow(clippy::too_many_arguments)]
fn run_t(
    ctx: &egui::Context,
    doc: &mut Document,
    state: &mut EditorState,
    theme: &Theme,
    images: &mut ImageCache,
    actions: &mut Vec<crate::render::Action>,
    time: f64,
    events: Vec<egui::Event>,
) -> String {
    run_inner(
        ctx,
        doc,
        state,
        theme,
        images,
        actions,
        0.0,
        Some(time),
        events,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_inner(
    ctx: &egui::Context,
    doc: &mut Document,
    state: &mut EditorState,
    theme: &Theme,
    images: &mut ImageCache,
    actions: &mut Vec<crate::render::Action>,
    x_off: f32,
    time: Option<f64>,
    events: Vec<egui::Event>,
) -> String {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(W, H),
        )),
        time,
        events,
        ..Default::default()
    };
    let outline = doc.outline();
    let mut out = ctx.run_ui(input, |root| {
        egui::CentralPanel::default().show(root, |ui| {
            let c = ui.ctx().clone();
            let mut show = |ui: &mut egui::Ui| {
                let _ = show_editor(
                    ui, doc, state, theme, &c, images, None, &outline, false, false, false, false,
                    1, actions,
                );
            };
            if x_off > 0.0 {
                let r = egui::Rect::from_min_max(
                    ui.max_rect().left_top() + egui::vec2(x_off, 0.0),
                    ui.max_rect().right_bottom(),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(r), &mut show);
            } else {
                show(ui);
            }
        });
    });
    out.textures_delta.clear();
    out.platform_output
        .commands
        .iter()
        .find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

fn block_rect(state: &EditorState, idx: usize) -> egui::Rect {
    let (l, t, r, b) = state
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == idx)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("缺少块 {idx} 的实测矩形: {:?}", state.last_block_rects));
    egui::Rect::from_min_max(egui::pos2(l, t), egui::pos2(r, b))
}

fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

fn notify_texts(actions: &[crate::render::Action]) -> Vec<String> {
    actions
        .iter()
        .filter_map(|a| match a {
            crate::render::Action::Notify(msg) => Some(msg.clone()),
            _ => None,
        })
        .collect()
}

/// 悬停块 → 左侧出现手柄与导轨；把手柄悬停住 → 弹出「拖动排序 #id 单击复制块引用」气泡。
#[test]
fn hovering_block_shows_grip_rail_and_tip_not_covering_text() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("第一段文字\n\n第二段文字", None);
    let mut state = EditorState::default();
    let ctx = egui::Context::default();

    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let r0 = block_rect(&state, 0);
    let pos = r0.center();

    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerMoved(pos)],
    );
    assert_eq!(state.block_drag.hover, Some(0), "鼠标在块上应出现悬浮手柄");
    let grip = state.block_drag.hover_grip.expect("悬停块应有手柄矩形");
    assert!(
        grip.right() < r0.left(),
        "手柄应在正文字体左侧外侧，不能盖住文字: {grip:?} vs {r0:?}"
    );
    assert!(
        state.block_drag.hover_rail.is_some(),
        "悬停块应有左侧竖向导轨"
    );
    let rail = state.block_drag.hover_rail.unwrap();
    assert!(rail.right() < r0.left(), "导轨也应在正文左侧: {rail:?}");

    // 鼠标停住不动（无新事件）时手柄与导轨应保持，不能一帧就消失。
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    assert_eq!(state.block_drag.hover, Some(0), "鼠标静止时悬浮手柄应保持");
    let grip = state.block_drag.hover_grip.expect("静止帧手柄仍应在");
    assert!(state.block_drag.hover_rail.is_some(), "静止帧导轨仍应在");

    // 移到手柄上：气泡出现（空间不足时回退到手柄右侧）；静止帧气泡保持。
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerMoved(grip.center())],
    );
    assert!(state.block_drag.tip_open, "指针进入手柄应打开提示气泡");
    let tip = state.block_drag.tip_rect.expect("提示气泡应被绘制");
    // 左侧空间不足（正文左缘只有约 1.4cm 页边距）时按网页版规则回退到手柄右侧 +10，
    // 不与手柄重叠。
    assert!(
        tip.left() >= grip.right(),
        "空间不足时气泡应回退到手柄右侧: {tip:?} vs {grip:?}"
    );
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    assert!(state.block_drag.tip_open, "鼠标停在手柄上时气泡应保持");
    assert!(state.block_drag.tip_rect.is_some(), "静止帧气泡仍应被绘制");
    let id = doc.block_id(0).to_string();
    assert!(id.starts_with("blk-"));
}

/// 鼠标从正文滑到左侧行号栏（尤其是手柄与正文之间的空白带）时，
/// 手柄与导轨必须保持，不能因为指针不在块矩形内而闪一下消失。
#[test]
fn hovering_left_gutter_keeps_grip_visible() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("第一段文字\n\n第二段文字", None);
    let mut state = EditorState::default();
    let ctx = egui::Context::default();

    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.0,
        vec![],
    );
    let r0 = block_rect(&state, 0);
    let y = r0.center().y;
    // 先在正文上建立悬停。
    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.1,
        vec![egui::Event::PointerMoved(egui::pos2(r0.left() + 8.0, y))],
    );
    assert_eq!(state.block_drag.hover, Some(0), "正文内应悬停第一块");
    let grip = state.block_drag.hover_grip.expect("应有手柄");
    // 手柄与正文左缘之间的空白带（旧逻辑会在这里判成离开）。
    let gap_x = (grip.right() + r0.left()) * 0.5;
    assert!(gap_x > grip.right() && gap_x < r0.left());
    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.2,
        vec![egui::Event::PointerMoved(egui::pos2(gap_x, y))],
    );
    assert_eq!(
        state.block_drag.hover,
        Some(0),
        "滑到手柄与正文之间的空白带时悬停不应消失"
    );
    assert!(
        state.block_drag.hover_grip.is_some(),
        "空白带仍应保留手柄几何"
    );
    // 再继续向左滑到行号栏内部，并停留超过 0.12s 的丢失阈值，仍应保持。
    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.35,
        vec![egui::Event::PointerMoved(egui::pos2(r0.left() - 8.0, y))],
    );
    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        1.0,
        vec![],
    );
    assert_eq!(
        state.block_drag.hover,
        Some(0),
        "鼠标停在左侧行号栏时手柄不应消失"
    );
    assert!(state.block_drag.hover_grip.is_some());
    assert!(state.block_drag.hover_rail.is_some());
}

/// 左侧有足够留白（例如打开侧栏/宽版心）时，气泡按网页版样式落在手柄左侧。
#[test]
fn tip_sits_left_of_grip_when_margin_has_room() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("第一段文字\n\n第二段文字", None);
    let mut state = EditorState::default();
    let ctx = egui::Context::default();

    run_at(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        260.0,
        vec![],
    );
    let r0 = block_rect(&state, 0);
    run_at(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        260.0,
        vec![egui::Event::PointerMoved(r0.center())],
    );
    let grip = state.block_drag.hover_grip.expect("手柄");
    run_at(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        260.0,
        vec![egui::Event::PointerMoved(grip.center())],
    );
    let tip = state.block_drag.tip_rect.expect("提示气泡应被绘制");
    assert!(state.block_drag.tip_open);
    assert!(
        tip.right() <= grip.left() - 9.0,
        "有留白时气泡应在手柄左侧: {tip:?} vs {grip:?}"
    );
    assert!(
        tip.right() < r0.left(),
        "气泡不应压住正文: {tip:?} vs {r0:?}"
    );
}

/// 单击手柄（未拖动）复制 `[[文档标题#^blk-id]]`，且不会把编辑区光标甩到被点块。
#[test]
fn clicking_grip_copies_block_reference_without_moving_caret() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("第一段文字\n\n第二段文字", None);
    let mut state = EditorState::default();
    state.active = 2;
    let ctx = egui::Context::default();

    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    assert_eq!(state.active, 2, "warm 后 active 应保持 2");
    let r0 = block_rect(&state, 0);
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerMoved(r0.center())],
    );
    assert_eq!(state.active, 2, "悬停块 0 不应改 active");
    let grip = state.block_drag.hover_grip.expect("手柄");
    let p = grip.center();
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerMoved(p), pointer_button(p, true)],
    );
    assert_eq!(state.active, 2, "按下手柄不应改 active");
    assert!(
        state.block_drag.drag.is_some(),
        "按下手柄应进入拖拽待命状态"
    );
    actions.clear();
    let copied = run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![pointer_button(p, false)],
    );
    assert_eq!(
        copied,
        format!("[[未命名文档#^{}]]", doc.block_id(0)),
        "单击手柄应复制块引用"
    );
    assert!(
        notify_texts(&actions)
            .iter()
            .any(|m| m.starts_with("已复制块引用 #blk-")),
        "应提示已复制块引用: {actions:?}"
    );
    assert_eq!(state.active, 2, "点手柄不能把光标甩到块 0");
    assert!(state.block_drag.flash.is_some(), "复制后应闪一圈");
    assert!(state.block_drag.drag.is_none());
}

/// 拖动手柄到文末：松手移动整块、一步撤销、提示「已移动段落 · #id」，活动块下标跟着搬。
#[test]
fn dragging_block_to_end_moves_it_and_undo_restores_in_one_step() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("第一段\n\n第二段\n\n第三段", None);
    let mut state = EditorState::default();
    let ctx = egui::Context::default();
    let id0 = doc.block_id(0).to_string();
    let src_before = doc.source();

    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let r0 = block_rect(&state, 0);
    let r4 = block_rect(&state, 4);
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerMoved(r0.center())],
    );
    let grip = state.block_drag.hover_grip.expect("手柄");
    let start = grip.center();
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![
            egui::Event::PointerMoved(start),
            pointer_button(start, true),
        ],
    );
    // 超过 5px 起拖
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerMoved(start + egui::vec2(12.0, 12.0))],
    );
    let drag = state.block_drag.drag.as_ref().expect("拖拽中");
    assert!(drag.moved, "移动超过 5px 应进入拖动态");
    // 拖到文末最后一块的下半部分 → after
    let target = egui::pos2(r4.center().x, r4.bottom() - 2.0);
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerMoved(target)],
    );
    let drag = state.block_drag.drag.as_ref().expect("拖拽中");
    assert_eq!(drag.target, Some(4));
    assert!(drag.after);
    assert!(drag.target_rect.is_some(), "应有落点指示线目标矩形");

    actions.clear();
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![pointer_button(target, false)],
    );
    assert_ne!(doc.source(), src_before, "松手后块应被移动");
    assert_eq!(doc.blocks.last().unwrap().plain().trim(), "第一段");
    assert_eq!(
        doc.block_id(doc.blocks.len() - 1),
        id0,
        "块 ID 应跟着块搬走"
    );
    assert_eq!(
        state.active,
        doc.blocks.len() - 1,
        "活动块下标应映射到新位置"
    );
    assert!(state.block_drag.drag.is_none());
    assert!(
        notify_texts(&actions)
            .iter()
            .any(|m| m == &format!("已移动段落 · #{id0}")),
        "应提示已移动段落: {actions:?}"
    );
    assert!(doc.undo_bytes() > 0, "整段移动应记入待撤销栈");
    doc.undo();
    assert_eq!(doc.source(), src_before, "一次撤销应还原块顺序");
    assert_eq!(doc.undo_depth(), 0, "一次撤销就还原，不应留下多余步骤");
}

/// 拖拽中按 Esc 取消：文档不变、不产生通知以外的修改。
#[test]
fn escape_cancels_block_drag() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("第一段\n\n第二段", None);
    let mut state = EditorState::default();
    let ctx = egui::Context::default();
    let before = doc.source();
    let rev = doc.rev;

    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let r0 = block_rect(&state, 0);
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerMoved(r0.center())],
    );
    let grip = state.block_drag.hover_grip.expect("手柄");
    let p = grip.center();
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerMoved(p), pointer_button(p, true)],
    );
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![
            egui::Event::PointerMoved(p + egui::vec2(10.0, 20.0)),
            egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            },
        ],
    );
    assert!(state.block_drag.drag.is_none(), "Esc 应取消拖拽");
    assert_eq!(doc.source(), before);
    assert_eq!(doc.rev, rev);
    assert!(
        notify_texts(&actions).iter().any(|m| m == "已取消移动"),
        "取消应有提示: {actions:?}"
    );
}
/// 回归：在下一块输入文字时，上一块的竖线不能逐字闪烁，
/// 而应稳定转移到当前正在编辑的块上（鼠标仍停在上一块也不抢走）。
#[test]
fn typing_in_next_block_moves_rail_to_active_block_without_flicker() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("上一块文字\n\n下一块文字", None);
    assert_eq!(doc.blocks.len(), 3, "两个段落之间应有一个空行块");
    let mut state = EditorState::default();
    state.active = 2;
    state.focus_req = Some(2);
    state.last_cursor = "下一块文字".chars().count();
    let ctx = egui::Context::default();

    for _ in 0..3 {
        run(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
    }
    let r0 = block_rect(&state, 0);
    // 鼠标停在上一块上：按旧逻辑悬停手柄/导轨会留在上一块。
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerMoved(r0.center())],
    );
    assert_eq!(
        state.block_drag.hover,
        Some(2),
        "正在编辑的块应优先持有手柄/导轨，而不是鼠标所在的上一块"
    );
    let rail_before = state.block_drag.hover_rail.expect("编辑中的块应有导轨");
    let shown_at = state.block_drag.hover_shown_at;
    let rev_before = doc.rev;

    // 输入一个字：文档 rev 变化，但悬停块与淡入计时不能被重置，否则导轨每字闪一次。
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::Text("字".into())],
    );
    assert_ne!(doc.rev, rev_before, "输入应确实改动了文档");
    assert_eq!(
        state.block_drag.hover,
        Some(2),
        "输入后导轨仍应属于当前编辑块"
    );
    assert_eq!(
        state.block_drag.hover_shown_at, shown_at,
        "输入改文档不能重置导轨淡入计时（否则会逐字闪烁）"
    );
    let rail_after = state.block_drag.hover_rail.expect("输入后导轨仍应在");
    assert!(
        (rail_after.top() - rail_before.top()).abs() <= 1.0
            && (rail_after.height() - rail_before.height()).abs() <= 1.0,
        "同一块内输入时导轨位置和高度应保持稳定：before={rail_before:?} after={rail_after:?}"
    );
    let r1 = block_rect(&state, 2);
    assert!(
        rail_after.top() >= r1.top() && rail_after.bottom() <= r1.bottom(),
        "导轨应贴在当前编辑块上：rail={rail_after:?} block={r1:?}"
    );

    // 静止帧继续保持，不能一帧后消失。
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    assert_eq!(state.block_drag.hover, Some(2));
    assert_eq!(state.block_drag.hover_shown_at, shown_at);
    assert!(state.block_drag.hover_rail.is_some());
}

/// 回归：逐行点击正文时，左侧紫色导轨应在上、下两行之间平滑滑动，
/// 不能先熄灭再淡入（那会看起来「闪一下」）。
#[test]
fn clicking_previous_and_next_line_slides_rail_without_flash() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("hahahaha\n\nhhhh", None);
    assert_eq!(doc.blocks.len(), 3, "两段文字之间应有一个空行块");
    let mut state = EditorState::default();
    let ctx = egui::Context::default();

    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.0,
        vec![],
    );
    let r0 = block_rect(&state, 0);
    let r2 = block_rect(&state, 2);

    // 点击第一行：按下 → 松开，等首次淡入与稳定完成。
    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.05,
        vec![
            egui::Event::PointerMoved(r0.center()),
            pointer_button(r0.center(), true),
        ],
    );
    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.08,
        vec![pointer_button(r0.center(), false)],
    );
    for t in [0.14, 0.22, 0.34, 0.5, 0.62] {
        run_t(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            t,
            vec![],
        );
    }
    assert_eq!(state.block_drag.hover, Some(0), "第一次点击后应悬停第一行");
    let old_rail = state
        .block_drag
        .rail_anim
        .rect
        .expect("第一行应显示左侧导轨");
    assert!(
        state.block_drag.rail_anim.alpha > 0.98,
        "首行导轨应已完全显现"
    );
    assert!(
        old_rail.top() >= r0.top() - 1.0 && old_rail.bottom() <= r0.bottom() + 1.0,
        "导轨应对齐第一行：rail={old_rail:?} block={r0:?}"
    );

    // 点击下一行：按下帧目标立刻切到新块，但视觉仍停在旧矩形且不熄灭。
    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.70,
        vec![
            egui::Event::PointerMoved(r2.center()),
            pointer_button(r2.center(), true),
        ],
    );
    assert_eq!(
        state.block_drag.hover,
        Some(2),
        "按下下一行后悬停目标应切到新块"
    );
    assert!(
        state.block_drag.rail_anim.rect.is_some(),
        "点击切换时导轨不能消失"
    );
    assert!(
        state.block_drag.rail_anim.alpha > 0.98,
        "点击切换不能把导轨透明度清零（会闪一下）"
    );
    let after_press = state.block_drag.rail_anim.rect.unwrap();
    assert!(
        (after_press.top() - old_rail.top()).abs() <= 1.0,
        "按下当帧应从旧位置起步：before={old_rail:?} after_press={after_press:?}"
    );

    // 按住一帧：目标几何切到新块，滑动动画开始。
    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.73,
        vec![],
    );
    assert_eq!(
        state.block_drag.hover,
        Some(2),
        "按住期间导轨归属不应被清掉"
    );
    let target = state.block_drag.hover_rail.expect("新块应有目标导轨");
    assert!(
        target.top() > old_rail.top() + 4.0,
        "目标导轨应位于下一行：old={old_rail:?} target={target:?}"
    );

    // 滑动中段：位置应严格位于旧位置与新位置之间，且透明度保持全亮。
    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.80,
        vec![],
    );
    let mid = state.block_drag.rail_anim.rect.expect("滑动中导轨仍应可见");
    assert!(
        mid.top() > old_rail.top() + 0.5 && mid.top() < target.top() - 0.5,
        "导轨应正在从上往下滑：old={old_rail:?} mid={mid:?} target={target:?}"
    );
    assert!(
        state.block_drag.rail_anim.alpha > 0.98,
        "滑动过程中透明度不应衰减"
    );

    // 松开后继续滑动并落位：最终对齐新块，全程不出现「熄灭再亮起」。
    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.84,
        vec![pointer_button(r2.center(), false)],
    );
    for t in [0.86, 0.92, 1.0, 1.08, 1.18, 1.3] {
        run_t(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            t,
            vec![],
        );
        assert!(
            state.block_drag.rail_anim.alpha > 0.98,
            "t={t} 时导轨不应淡出闪烁：alpha={}",
            state.block_drag.rail_anim.alpha
        );
    }
    let settled = state.block_drag.rail_anim.rect.expect("落位后导轨应仍在");
    let final_target = state.block_drag.hover_rail.expect("最终目标导轨");
    assert!(
        (settled.top() - final_target.top()).abs() <= 0.5
            && (settled.bottom() - final_target.bottom()).abs() <= 0.5,
        "滑动结束应精确贴合新行：settled={settled:?} target={final_target:?}"
    );
    assert!(
        final_target.top() >= r2.top() - 1.0 && final_target.bottom() <= r2.bottom() + 1.0,
        "最终导轨应贴在下一行：rail={final_target:?} block={r2:?}"
    );
}

/// 左缘左侧「+」按钮：点击发出块加号菜单动作，不进入拖拽，也不复制块引用。
#[test]
fn clicking_plus_opens_block_plus_menu_without_starting_drag() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("第一段文字\n\n第二段文字", None);
    let mut state = EditorState::default();
    state.active = 2;
    let ctx = egui::Context::default();

    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let r0 = block_rect(&state, 0);
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerMoved(r0.center())],
    );
    let grip = state.block_drag.hover_grip.expect("悬停块应有左缘控件区");
    let plus = egui::pos2(grip.left() + 5.0, grip.center().y);
    actions.clear();
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerMoved(plus), pointer_button(plus, true)],
    );
    assert!(state.block_drag.drag.is_none(), "点加号不应进入块拖拽");
    let found = actions.iter().any(|a| match a {
        crate::render::Action::OpenBlockPlusMenu { block, anchor } => {
            *block == 0 && anchor.contains(plus)
        }
        _ => false,
    });
    assert!(found, "点加号应发出 OpenBlockPlusMenu: {actions:?}");
    assert!(state.block_drag.swallow_pointer, "加号点击应吞掉空白点击");
    actions.clear();
    let copied = run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![pointer_button(plus, false)],
    );
    assert!(copied.is_empty(), "松开加号不应复制块引用：{copied}");
    assert_eq!(state.active, 2, "点加号不应把光标甩到块 0");
    assert!(
        state.block_drag.plus_guard.is_none(),
        "松手后应释放加号保护"
    );
}

/// 回归：鼠标在同一块内上下移动时左侧「+ / 六点」保持不动（固定在块垂直中心）；
/// 移到下一块时不是瞬间跳过去，而是从旧块中心平滑滑到新块中心。
#[test]
fn plus_and_grip_stay_fixed_and_slide_smoothly_between_block_centers() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("第一段\n\n第二段\n\n第三段", None);
    let mut state = EditorState::default();
    state.active = 4;
    let ctx = egui::Context::default();
    // 预热一帧，拿到稳定块矩形。
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    let r0 = block_rect(&state, 0);
    let r4 = block_rect(&state, 4);

    // 鼠标在块 0 内先靠上、再靠下：手柄目标与视觉矩形都必须始终锁在块中心。
    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.10,
        vec![egui::Event::PointerMoved(egui::pos2(
            r0.center().x,
            r0.top() + 2.0,
        ))],
    );
    let first = state
        .block_drag
        .grip_anim
        .rect
        .expect("悬停后应有手柄视觉矩形");
    assert!(state.block_drag.hover_grip.is_some());
    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.20,
        vec![egui::Event::PointerMoved(egui::pos2(
            r0.center().x,
            r0.bottom() - 2.0,
        ))],
    );
    let second = state.block_drag.grip_anim.rect.expect("仍在块 0 内");
    assert!(
        (second.center().y - first.center().y).abs() < 0.5,
        "块内移动鼠标手柄不应上下跳：first={first:?}, second={second:?}"
    );

    // 切到下一块：位移补间应处在旧块中心与新块中心之间，而不是瞬间跳位。
    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.30,
        vec![egui::Event::PointerMoved(r4.center())],
    );
    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.41,
        vec![],
    );
    let mid = state
        .block_drag
        .grip_anim
        .rect
        .expect("过渡中应仍有视觉矩形");
    let from_y = r0.center().y;
    let to_y = r4.center().y;
    assert!(
        mid.center().y > from_y + 0.5 && mid.center().y < to_y - 0.5,
        "跨块切换应平滑过渡：from={from_y}, mid={}, to={to_y}",
        mid.center().y
    );
    // 过渡结束后落在新块中心。
    run_t(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        0.70,
        vec![],
    );
    let done = state
        .block_drag
        .grip_anim
        .rect
        .expect("过渡结束仍应有视觉矩形");
    assert!(
        (done.center().y - to_y).abs() < 1.0,
        "过渡结束应停在新块中心：done={}, to={to_y}",
        done.center().y
    );
}

/// 回归：新建文档后回车出两行、再点回第一行时，左侧悬停导轨（紫色标记线）
/// 必须和该行自定义光标上下齐平，不能因空段落块高偏小而短一截。
#[test]
fn active_first_line_hover_rail_matches_caret_height_after_two_enters() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        run(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
    }
    let enter = || {
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }]
    };
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        enter(),
    );
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        enter(),
    );
    for _ in 0..2 {
        run(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
    }
    assert!(doc.blocks.len() >= 2, "连续两次回车后应至少有两行");
    // 点回第一行，让活动块与光标回到首行。
    let r0 = block_rect(&state, 0);
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![pointer_button(r0.center(), true)],
    );
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![pointer_button(r0.center(), false)],
    );
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerMoved(r0.center())],
    );
    assert_eq!(state.active, 0, "点击后活动块应回到第一行");
    assert_eq!(
        state.block_drag.hover,
        Some(0),
        "第一行应显示悬浮手柄与导轨"
    );
    let rail = state.block_drag.hover_rail.expect("首行活动块应有悬停导轨");
    let caret = state.caret_anchor.expect("活动块应记录自定义光标矩形");
    assert!(
        (rail.top() - caret.top()).abs() <= 0.5 && (rail.bottom() - caret.bottom()).abs() <= 0.5,
        "活动行导轨应与光标上下齐平：rail={rail:?}, caret={caret:?}"
    );
}

/// 回归：活动中的文档末尾紧凑空行（块矩形 9px、光标按落字后的整行居中）
/// 悬停时，加号与六点手柄的中心必须对齐自定义光标中心，而不是贴着块矩形中心偏高。
#[test]
fn active_trailing_compact_blank_aligns_grip_with_caret_center() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("第一段文字\n\n", None);
    let blank = doc.blocks.len() - 1;
    assert!(
        matches!(doc.blocks.get(blank), Some(Block::Blank { .. })),
        "文档末尾应解析出空行块: {:?}",
        doc.blocks
    );
    let mut state = EditorState::default();
    state.active = blank;
    state.focus_req = Some(blank);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        run(
            &ctx,
            &mut doc,
            &mut state,
            &theme,
            &mut images,
            &mut actions,
            vec![],
        );
    }
    let r = block_rect(&state, blank);
    run(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::PointerMoved(egui::pos2(
            r.left() + 20.0,
            r.center().y,
        ))],
    );
    assert_eq!(
        state.block_drag.hover,
        Some(blank),
        "末尾空行应显示悬停手柄"
    );
    let caret = state.caret_anchor.expect("活动空行应记录自定义光标矩形");
    let grip = state.block_drag.hover_grip.expect("应记录悬停手柄矩形");
    assert!(
        (grip.center().y - caret.center().y).abs() <= 1.0,
        "加号与六点手柄中心应对齐光标中心：grip={:?}, caret={:?}",
        grip,
        caret
    );
}
